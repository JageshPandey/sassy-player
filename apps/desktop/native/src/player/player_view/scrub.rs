//! Frames for the seek preview. A few paused decoders stay open while the
//! pointer is near the timeline, so a position costs one seek instead of a new
//! player. Finished frames are kept as small JPEGs until the media changes.
//! Nothing here touches the playback core or the disk cache.
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::CString,
    path::PathBuf,
    sync::{
        Arc, Condvar, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use image::{ImageDecoder, codecs::jpeg};
use tokio::sync::watch;

use super::quick_open::previews::interactive_threads;
use crate::player::frame_read::Decoder;

/// Decoders are released after the pointer has been away for this long.
const LINGER: Duration = Duration::from_secs(8);
const MAX_BYTES: usize = 48 * 1024 * 1024;
/// Evenly spaced keyframes collected for long videos while the pointer rests.
const GRID: u32 = 256;
/// Keyframes collected before the pointer has reached the bar.
const EARLY_GRID: u32 = 48;
/// Positions decoded on either side of a resting pointer.
const NEIGHBOURS: i64 = 8;
/// One frame for every position the pointer can point at on a wide window.
const DENSE_FRAMES: f64 = 900.;
/// Decode a whole video ahead only when that takes a few seconds: about
/// ninety seconds of 1080p at 30 frames per second.
const DENSE_PIXELS: f64 = 1920. * 1080. * 30. * 90.;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Spec {
    pub path: PathBuf,
    pub duration: f64,
    pub size: [usize; 2],
    /// Clockwise turn chosen by the user, on top of the file's own rotation.
    pub turn: i64,
}

impl Spec {
    /// Leave room for the last decodable frame instead of seeking to EOF.
    fn end(&self) -> u64 {
        ((self.duration * 1000.) as u64).saturating_sub(100)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
enum Role {
    Keyframes,
    Exact,
    Ahead,
    Dense,
}

#[derive(Default)]
struct State {
    target: u64,
    /// How far from the target a picture may be before it counts as another
    /// position on the timeline.
    reach: u64,
    /// Milliseconds between two pointer positions, negative while the pointer
    /// moves back.
    step: f64,
    active: bool,
    frames: BTreeMap<u64, Arc<[u8]>>,
    bytes: usize,
    /// Positions that were tried and have no frame of their own.
    missing: BTreeSet<u64>,
    /// What the two exact decoders are working on, `Exact` first.
    exact: [Option<u64>; 2],
    /// Keyframe time to the latest position known to resolve to it.
    spans: BTreeMap<u64, u64>,
    grid: u32,
    /// Duration of one frame, once a decoder has opened the video.
    frame: Option<f64>,
    /// The whole video is, or is about to be, decoded once.
    dense: bool,
    dense_started: bool,
    running: [bool; 4],
}

impl State {
    fn nearest(&self, ms: u64) -> Option<(u64, &Arc<[u8]>)> {
        let before = self.frames.range(..=ms).next_back();
        let after = self.frames.range(ms..).next();
        before
            .into_iter()
            .chain(after)
            .min_by_key(|(at, _)| at.abs_diff(ms))
            .map(|(at, data)| (*at, data))
    }

    fn has(&self, ms: u64, reach: u64) -> bool {
        self.nearest(ms)
            .is_some_and(|(at, _)| at.abs_diff(ms) <= reach)
    }

    /// Seeking again would only repeat a keyframe we already have.
    fn known_keyframe(&self, ms: u64) -> bool {
        self.spans
            .range(..=ms)
            .next_back()
            .is_some_and(|(_, last)| ms <= *last)
    }

    fn insert(&mut self, ms: u64, data: Arc<[u8]>) {
        self.bytes += data.len();
        if let Some(old) = self.frames.insert(ms, data) {
            self.bytes -= old.len();
        }
        while self.bytes > MAX_BYTES {
            // Keep the neighbourhood of the pointer.
            let first = self.frames.first_key_value().map(|(k, _)| *k);
            let last = self.frames.last_key_value().map(|(k, _)| *k);
            let far = first
                .into_iter()
                .chain(last)
                .max_by_key(|k| k.abs_diff(self.target));
            let Some(old) = far.and_then(|k| self.frames.remove(&k)) else {
                break;
            };
            self.bytes -= old.len();
        }
    }

    fn next_keyframe(&mut self, end: u64) -> Option<u64> {
        let target = self.target;
        if self.active && !self.has(target, self.reach) && !self.known_keyframe(target) {
            return Some(target);
        }
        let grid = if self.active { GRID } else { EARLY_GRID };
        while !self.dense && self.grid < grid {
            // Halve the largest gap each time, so the whole timeline is
            // roughly covered at once and then refined.
            let fraction = f64::from(self.grid.reverse_bits()) / 2f64.powi(32);
            self.grid += 1;
            let ms = (fraction * end as f64) as u64;
            if !self.known_keyframe(ms) && !self.has(ms, end / u64::from(GRID) / 2) {
                return Some(ms);
            }
        }
        None
    }

    /// The picture under the pointer, for the first exact decoder that is free.
    /// A decoder cannot stop halfway, so after a jump the other one takes over.
    fn wanted(&self, frame: u64) -> Option<u64> {
        (self.active && !self.exact.contains(&Some(self.target)) && !self.has(self.target, frame))
            .then_some(self.target)
    }

    /// The next position the pointer is likely to reach, nearest first and
    /// the current direction before the other one.
    fn neighbour(&self, end: u64, frame: u64) -> Option<u64> {
        if !self.active || self.dense || self.step == 0. || !self.has(self.target, frame) {
            return None;
        }
        (1..=NEIGHBOURS)
            .flat_map(|distance| [distance, -distance])
            // Look further ahead than back.
            .filter(|offset| *offset > -NEIGHBOURS / 2)
            .map(|offset| self.target as f64 + offset as f64 * self.step)
            .filter(|ms| (0. ..=end as f64).contains(ms))
            .map(|ms| ms as u64)
            .find(|ms| !self.has(*ms, frame) && !self.missing.contains(ms))
    }
}

struct Shared {
    spec: Spec,
    state: Mutex<State>,
    wake: Condvar,
    closed: AtomicBool,
    changed: watch::Sender<()>,
}

/// Dropping the handle stops its decoders.
pub(super) struct Scrubber(Arc<Shared>);

impl Drop for Scrubber {
    fn drop(&mut self) {
        self.0.closed.store(true, Ordering::Relaxed);
        self.0.wake.notify_all();
    }
}

impl Scrubber {
    /// Open the video ahead of the first hover. `target` is a guess.
    pub(super) fn new(spec: Spec, target: u64) -> (Self, watch::Receiver<()>) {
        let (changed, changes) = watch::channel(());
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                target: target.min(spec.end()),
                ..State::default()
            }),
            spec,
            wake: Condvar::new(),
            closed: AtomicBool::new(false),
            changed,
        });
        shared.start(Role::Keyframes);
        (Self(shared), changes)
    }

    pub(super) fn spec(&self) -> &Spec {
        &self.0.spec
    }

    pub(super) fn point(&self, ms: u64, reach: u64, step: f64) {
        {
            let mut state = self.0.lock();
            let ms = ms.min(self.0.spec.end());
            let back = ms < state.target || (ms == state.target && state.step < 0.);
            state.step = if back { -step } else { step };
            state.target = ms;
            state.reach = reach;
            state.active = true;
        }
        self.0.start(Role::Keyframes);
        self.0.start(Role::Exact);
        self.0.start(Role::Ahead);
        self.0.wake.notify_all();
    }

    pub(super) fn rest(&self) {
        self.0.lock().active = false;
    }

    /// The closest finished picture and its time.
    pub(super) fn picture(&self, ms: u64) -> Option<(u64, Arc<[u8]>)> {
        self.0
            .lock()
            .nearest(ms.min(self.0.spec.end()))
            .map(|(at, data)| (at, data.clone()))
    }
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn closed(&self) -> bool {
        self.closed.load(Ordering::Relaxed)
    }

    fn start(self: &Arc<Self>, role: Role) {
        if std::mem::replace(&mut self.lock().running[role as usize], true) {
            return;
        }
        let shared = self.clone();
        // A worker that cannot open the video keeps its slot, so it is not
        // restarted on every mouse move.
        let started = thread::Builder::new()
            .name("Sassy Player seek preview".into())
            .spawn(move || match role {
                Role::Keyframes => shared.keyframes(),
                Role::Exact => shared.exact(),
                Role::Ahead => shared.ahead(),
                Role::Dense => shared.dense(),
            });
        if started.is_err() {
            self.lock().running[role as usize] = false;
        }
    }

    /// Wait for work. None retires the worker and its decoder.
    fn next(&self, role: Role, mut pick: impl FnMut(&mut State) -> Option<u64>) -> Option<u64> {
        let mut state = self.lock();
        loop {
            if self.closed() {
                return None;
            }
            if let Some(ms) = pick(&mut state) {
                return Some(ms);
            }
            let (guard, wait) = self
                .wake
                .wait_timeout(state, LINGER)
                .unwrap_or_else(|e| e.into_inner());
            state = guard;
            if wait.timed_out() && !state.active {
                state.running[role as usize] = false;
                return None;
            }
        }
    }

    fn store(&self, ms: u64, data: Arc<[u8]>) {
        self.lock().insert(ms, data);
        self.changed.send_replace(());
        // The neighbours follow the picture under the pointer.
        self.wake.notify_all();
    }

    fn keyframes(self: &Arc<Self>) {
        let target = self.lock().target;
        let Some(mut reader) = Reader::open(self, target, false, 4) else {
            return;
        };
        let planned = self.plan(&reader);
        if planned {
            self.lock().dense = true;
        }
        let end = self.spec.end();
        while let Some(ms) = self.next(Role::Keyframes, |state| {
            // Decode ahead only once the timeline is really in use.
            if planned && state.active && !state.dense_started {
                return Some(state.target);
            }
            state.next_keyframe(end)
        }) {
            if planned && !std::mem::replace(&mut self.lock().dense_started, true) {
                self.start(Role::Dense);
            }
            let found = reader.seek(self, ms, false);
            if self.closed() {
                return;
            }
            let mut state = self.lock();
            let key = found.unwrap_or(ms).min(ms);
            let last = state.spans.entry(key).or_insert(ms);
            *last = (*last).max(ms);
        }
    }

    fn plan(&self, reader: &Reader) -> bool {
        let (pixels, rate) = reader.source();
        self.lock().frame = Some(1000. / rate);
        pixels > 0. && pixels * rate * self.spec.duration <= DENSE_PIXELS
    }

    fn exact(self: &Arc<Self>) {
        let mut done = None;
        let mut reader: Option<Reader> = None;
        while let Some(ms) = self.next(Role::Exact, |state| {
            let frame = state.frame.map_or(20, |ms| (ms * 0.6) as u64);
            state.exact[0] = state.wanted(frame).filter(|ms| done != Some(*ms));
            state.exact[0]
        }) {
            match &mut reader {
                Some(reader) => {
                    reader.seek(self, ms, true);
                }
                None => {
                    reader = Reader::open(self, ms, true, interactive_threads());
                    if reader.is_none() && !self.closed() {
                        // Damaged ranges and unsupported codecs keep the
                        // keyframe picture until the pointer moves.
                        thread::sleep(Duration::from_millis(100));
                    }
                }
            }
            done = Some(ms);
            self.lock().exact[0] = None;
        }
    }

    /// Prepare the exact pictures around the pointer, so small movements find
    /// them ready.
    fn ahead(self: &Arc<Self>) {
        let end = self.spec.end();
        let mut reader: Option<Reader> = None;
        while let Some(ms) = self.next(Role::Ahead, |state| {
            let frame = state.frame.map_or(20, |ms| (ms * 0.6) as u64);
            let busy = state.exact[0].is_some();
            state.exact[1] = state
                .wanted(frame)
                .filter(|ms| busy && !state.missing.contains(ms))
                .or_else(|| state.neighbour(end, frame));
            state.exact[1]
        }) {
            match &mut reader {
                Some(reader) => {
                    reader.seek(self, ms, true);
                }
                None => reader = Reader::open(self, ms, true, 4),
            }
            let mut state = self.lock();
            if state.missing.len() > 4096 {
                state.missing.clear();
            }
            state.missing.insert(ms);
            state.exact[1] = None;
            drop(state);
            self.wake.notify_all();
        }
    }

    /// Decode a short video once, starting at the pointer.
    fn dense(self: &Arc<Self>) {
        let (start, frame) = {
            let state = self.lock();
            (state.target, state.frame.unwrap_or(1000. / 30.))
        };
        let rate = (1000. / frame).min(DENSE_FRAMES / self.spec.duration);
        let first = (start as f64 / 1000. * rate).floor() as u64;
        let total = (self.spec.duration * rate).ceil() as u64;
        self.sweep(rate, first, total);
        if first > 0 {
            self.sweep(rate, 0, first);
        }
    }

    fn sweep(&self, rate: f64, from: u64, to: u64) {
        let Some((mut decoder, path)) = self.decoder() else {
            return;
        };
        // One picture for every step, whatever the source frame rate is.
        let origin = if from == 0 { ":start_time=0" } else { "" };
        if !decoder.set_preview_filter(&format!("lavfi=[fps={rate:.6}{origin}]")) {
            return;
        }
        let start = from as f64 / rate;
        let Ok(options) = CString::new(format!(
            "start={start:.6},pause=no,hr-seek=yes,untimed=yes,framedrop=no,vd-lavc-threads={}",
            interactive_threads()
        )) else {
            return;
        };
        if !decoder.begin(&path, &options) {
            return;
        }
        let cancelled = || self.closed();
        for index in from..to {
            let now = Instant::now();
            let Ok((pixels, ..)) =
                decoder.next_frame(now, now + Duration::from_secs(3), &cancelled)
            else {
                return;
            };
            if let Some(data) = encode(pixels, self.spec.size) {
                self.store((index as f64 * 1000. / rate).round() as u64, data);
            }
        }
    }

    fn decoder(&self) -> Option<(Decoder, CString)> {
        let [width, height] = self.spec.size;
        let mut decoder = Decoder::new(width, height)?;
        decoder.scrub_mode(self.spec.turn);
        Some((decoder, CString::new(self.spec.path.to_str()?).ok()?))
    }
}

struct Reader {
    decoder: Decoder,
    path: CString,
    threads: usize,
}

impl Reader {
    fn open(shared: &Shared, ms: u64, exact: bool, threads: usize) -> Option<Self> {
        let (decoder, path) = shared.decoder()?;
        let mut reader = Self {
            decoder,
            path,
            threads,
        };
        reader.load(shared, ms, exact)?;
        Some(reader)
    }

    fn load(&mut self, shared: &Shared, ms: u64, exact: bool) -> Option<u64> {
        let options = CString::new(format!(
            "start={}.{:03},pause=yes,hr-seek={},vd-lavc-threads={}",
            ms / 1000,
            ms % 1000,
            if exact { "yes" } else { "no" },
            self.threads
        ))
        .ok()?;
        if !self.decoder.begin(&self.path, &options) {
            return None;
        }
        self.collect(shared, ms)
    }

    fn seek(&mut self, shared: &Shared, ms: u64, exact: bool) -> Option<u64> {
        if self.decoder.seek(ms, exact)
            && let Some(at) = self.collect(shared, ms)
        {
            return Some(at);
        }
        if shared.closed() {
            return None;
        }
        // A seek past a damaged tail can end the file. Open it again.
        self.load(shared, ms, exact)
    }

    /// Wait for the seek in flight. It is never abandoned halfway, so a
    /// picture cannot be filed under the time of a later request.
    fn collect(&mut self, shared: &Shared, ms: u64) -> Option<u64> {
        let now = Instant::now();
        let (pixels, mpv, _) = self
            .decoder
            .next_frame(now, now + Duration::from_millis(2500), &|| shared.closed())
            .ok()?;
        let at = mpv
            .get_property::<f64>("time-pos")
            .ok()
            .filter(|t| t.is_finite() && *t >= 0.)
            .map_or(ms, |t| (t * 1000.).round() as u64);
        shared.store(at, encode(pixels, shared.spec.size)?);
        Some(at)
    }

    /// Coded pixels per frame and frames per second.
    fn source(&self) -> (f64, f64) {
        let mpv = self.decoder.mpv();
        let read = |name| mpv.get_property::<f64>(name).unwrap_or_default();
        let rate = Some(read("container-fps"))
            .filter(|r| r.is_finite() && (1. ..=240.).contains(r))
            .unwrap_or(30.);
        (read("width") * read("height"), rate)
    }
}

fn encode(pixels: &[u8], [width, height]: [usize; 2]) -> Option<Arc<[u8]>> {
    let stride = (width * 4).next_multiple_of(64);
    let mut rgb = Vec::with_capacity(width * height * 3);
    for row in pixels.chunks_exact(stride).take(height) {
        for &[b, g, r, _] in row[..width * 4].as_chunks::<4>().0 {
            rgb.extend([r, g, b]);
        }
    }
    let mut data = Vec::with_capacity(24 * 1024);
    jpeg::JpegEncoder::new_with_quality(&mut data, 82)
        .encode(
            &rgb,
            width as u32,
            height as u32,
            image::ExtendedColorType::Rgb8,
        )
        .ok()?;
    Some(data.into())
}

/// BGRA pixels ready for GPUI.
pub(super) fn decode(data: &[u8]) -> Option<image::RgbaImage> {
    let decoder = jpeg::JpegDecoder::new(std::io::Cursor::new(data)).ok()?;
    let (width, height) = decoder.dimensions();
    let mut rgb = vec![0; usize::try_from(decoder.total_bytes()).ok()?];
    decoder.read_image(&mut rgb).ok()?;
    let mut pixels = Vec::with_capacity(rgb.len() / 3 * 4);
    for &[r, g, b] in rgb.as_chunks::<3>().0 {
        pixels.extend([b, g, r, 255]);
    }
    image::RgbaImage::from_raw(width, height, pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: [usize; 2] = [128, 96];

    /// Every frame has its own grey level: 24 + 2 * index.
    fn video(dir: &tempfile::TempDir, frames: usize) -> Spec {
        let path = dir.path().join("levels.y4m");
        let mut data = b"YUV4MPEG2 W64 H48 F12:1 Ip A1:1 C420jpeg\n".to_vec();
        for i in 0..frames {
            data.extend_from_slice(b"FRAME\n");
            data.extend(std::iter::repeat_n(24 + 2 * i as u8, 64 * 48));
            data.extend(std::iter::repeat_n(128, 64 * 48 / 2));
        }
        std::fs::write(&path, data).unwrap();
        Spec {
            path,
            duration: frames as f64 / 12.,
            size: SIZE,
            turn: 0,
        }
    }

    fn wait(limit: u64, mut ready: impl FnMut() -> bool) {
        let start = Instant::now();
        while !ready() {
            assert!(start.elapsed() < Duration::from_secs(limit), "timed out");
            thread::sleep(Duration::from_millis(3));
        }
    }

    fn level(data: &[u8]) -> i32 {
        i32::from(decode(data).unwrap().get_pixel(64, 48).0[1])
    }

    // Neighbouring frames are 2.3 levels apart after the limited range
    // conversion. The fast scaler rounds down by about as much.
    fn assert_frame(data: &[u8], ms: u64) {
        let index = (ms as f64 / 1000. * 12.).round();
        let expected = (8. + 2. * index) * 255. / 219. - 2.3;
        let found = f64::from(level(data));
        assert!(
            (found - expected).abs() < 1.1,
            "{ms} ms: {found}, expected {expected}"
        );
    }

    #[test]
    fn every_position_of_a_short_video_gets_its_own_frame() {
        let dir = tempfile::tempdir().unwrap();
        let (scrub, _changes) = Scrubber::new(video(&dir, 96), 0);
        scrub.point(4000, 4, 10.);
        // The exact decoder serves the last frames, which a sweep can miss.
        wait(20, || scrub.0.lock().frames.len() >= 93);
        for index in 0..93u64 {
            let ms = index * 1000 / 12;
            let (at, data) = scrub.picture(ms).unwrap();
            assert!(at.abs_diff(ms) <= 42, "{ms}: {at}");
            assert_frame(&data, at);
        }
    }

    #[test]
    fn exact_seeks_stay_labelled_with_the_frame_they_show() {
        let dir = tempfile::tempdir().unwrap();
        let spec = video(&dir, 96);
        let shared = Scrubber::new(spec, 0).0;
        let mut reader = Reader::open(&shared.0, 0, true, 2).unwrap();
        for ms in [5000, 1000, 1083, 7800, 250, 7000] {
            let at = reader.seek(&shared.0, ms, true).unwrap();
            assert!(at.abs_diff(ms) <= 84, "{ms}: {at}");
            let data = shared.0.lock().frames[&at].clone();
            assert_frame(&data, at);
        }
    }

    #[test]
    fn known_keyframes_are_not_decoded_twice_and_the_grid_halves_gaps() {
        let mut state = State {
            active: true,
            target: 5000,
            reach: 100,
            ..State::default()
        };
        assert_eq!(state.next_keyframe(10_000), Some(5000));
        state.insert(2000, Arc::from([0u8]));
        state.spans.insert(2000, 5000);
        // The pointer is served by the keyframe at 2 s. Fill the rest.
        assert_eq!(state.next_keyframe(10_000), Some(0));
        assert_eq!(state.next_keyframe(10_000), Some(7500));
        state.target = 6000;
        assert_eq!(state.next_keyframe(10_000), Some(6000));
        state.active = false;
        // Away from the bar only a coarse overview is prepared.
        state.grid = EARLY_GRID;
        assert_eq!(state.next_keyframe(10_000), None);
    }

    #[test]
    fn neighbours_are_prepared_in_the_direction_of_the_pointer() {
        let mut state = State {
            active: true,
            target: 5000,
            step: -100.,
            ..State::default()
        };
        // The picture under the pointer always comes first.
        assert_eq!(state.neighbour(10_000, 20), None);
        state.insert(5000, Arc::from([0u8]));
        assert_eq!(state.neighbour(10_000, 20), Some(4900));
        state.missing.insert(4900);
        assert_eq!(state.neighbour(10_000, 20), Some(5100));
        state.insert(5100, Arc::from([0u8]));
        assert_eq!(state.neighbour(10_000, 20), Some(4800));
        state.active = false;
        assert_eq!(state.neighbour(10_000, 20), None);
    }

    #[test]
    fn the_cache_forgets_the_frames_farthest_from_the_pointer() {
        let mut state = State {
            target: 9000,
            ..State::default()
        };
        let block: Arc<[u8]> = vec![0; MAX_BYTES / 4].into();
        for ms in [0, 3000, 6000, 9000, 9500] {
            state.insert(ms, block.clone());
        }
        assert_eq!(
            state.frames.keys().copied().collect::<Vec<_>>(),
            [3000, 6000, 9000, 9500]
        );
        assert!(state.bytes <= MAX_BYTES);
        assert_eq!(state.nearest(7000).unwrap().0, 6000);
    }

    #[test]
    #[ignore = "speed check, needs SASSY_PLAYER_BENCH_MEDIA and SASSY_PLAYER_BENCH_SECONDS"]
    fn measure_pointer_response() {
        let duration: f64 = std::env::var("SASSY_PLAYER_BENCH_SECONDS")
            .unwrap()
            .parse()
            .unwrap();
        let spec = Spec {
            path: std::env::var_os("SASSY_PLAYER_BENCH_MEDIA").unwrap().into(),
            duration,
            size: [400, 225],
            turn: 0,
        };
        // A bar 1000 pixels wide, as in the seek preview.
        let pixel = duration;
        let reach = (pixel * 0.6) as u64;
        let (scrubber, _changes) = Scrubber::new(spec, 0);
        thread::sleep(Duration::from_millis(1500));
        let respond = |x: u64, limit: u64| {
            let ms = (x as f64 * pixel) as u64;
            let start = Instant::now();
            scrubber.point(ms, reach, pixel);
            while start.elapsed() < Duration::from_millis(limit) {
                if scrubber
                    .picture(ms)
                    .is_some_and(|(at, _)| at.abs_diff(ms) <= reach)
                {
                    return start.elapsed().as_millis() as u64;
                }
                thread::sleep(Duration::from_millis(1));
            }
            limit
        };
        let report = |name: &str, mut times: Vec<u64>| {
            times.sort_unstable();
            let ready = times.iter().filter(|ms| **ms <= 16).count();
            eprintln!(
                "{name}: median {} ms, p90 {} ms, instant {ready}/{}",
                times[times.len() / 2],
                times[times.len() * 9 / 10],
                times.len()
            );
        };
        let jumps = (0..30)
            .map(|i| {
                let ms = respond(50 + (i * 379) % 900, 1500);
                thread::sleep(Duration::from_millis(150));
                ms
            })
            .collect();
        report("jump", jumps);
        let slow = (0..80)
            .map(|i| {
                let start = Instant::now();
                let ms = respond(303 + i, 60);
                thread::sleep(Duration::from_millis(60).saturating_sub(start.elapsed()));
                ms
            })
            .collect();
        report("slow move", slow);
    }
}
