//! Listens to the sound this app plays, only while the equalizer is open.
//! Nothing is stored, and other apps are never heard.
use std::{
    f32::consts::PI,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{Sender, channel},
    },
    time::Duration,
};

use anyhow::{Context as _, Result};
use windows::{
    Win32::{
        Media::Audio::{
            AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK,
            AUDIOCLIENT_ACTIVATION_PARAMS, AUDIOCLIENT_ACTIVATION_PARAMS_0,
            AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK, AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS,
            ActivateAudioInterfaceAsync, IActivateAudioInterfaceAsyncOperation,
            IActivateAudioInterfaceCompletionHandler,
            IActivateAudioInterfaceCompletionHandler_Impl, IAudioCaptureClient, IAudioClient,
            PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, WAVEFORMATEX,
        },
        System::{
            Com::StructuredStorage::{
                PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0,
            },
            Com::{BLOB, COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize},
            Threading::GetCurrentProcessId,
            Variant::VT_BLOB,
        },
    },
    core::{HRESULT, IUnknown, Interface, implement},
};

pub(super) const BARS: usize = 44;
const RATE: u32 = 48_000;
const WINDOW: usize = 4096;
/// Quieter than this counts as silence.
const FLOOR: f32 = -62.;
const PAUSE: Duration = Duration::from_millis(12);
/// WAVE_FORMAT_IEEE_FLOAT
const FLOAT: u16 = 3;

pub(super) type Levels = [f32; BARS];

pub(super) struct Meter {
    levels: Arc<Mutex<Levels>>,
    stop: Arc<AtomicBool>,
}

impl Drop for Meter {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

impl Meter {
    pub(super) fn start() -> Result<Self> {
        let meter = Self {
            levels: Arc::new(Mutex::new([0.; BARS])),
            stop: Arc::default(),
        };
        let (levels, stop) = (meter.levels.clone(), meter.stop.clone());
        std::thread::Builder::new()
            .name("sound meter".into())
            .spawn(move || {
                if let Err(error) = listen(&levels, &stop) {
                    // The equalizer works without the moving bars.
                    eprintln!("Sassy Player sound meter: {error:#}");
                }
            })?;
        Ok(meter)
    }

    pub(super) fn levels(&self) -> Levels {
        self.levels
            .lock()
            .map(|levels| *levels)
            .unwrap_or([0.; BARS])
    }
}

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Ready(Sender<()>);

impl IActivateAudioInterfaceCompletionHandler_Impl for Ready_Impl {
    fn ActivateCompleted(
        &self,
        _: windows::core::Ref<'_, IActivateAudioInterfaceAsyncOperation>,
    ) -> windows::core::Result<()> {
        let _ = self.0.send(());
        Ok(())
    }
}

/// Balances every successful `CoInitializeEx` on this thread.
struct Apartment;

impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

fn own_sound() -> Result<IAudioClient> {
    let mut params = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: unsafe { GetCurrentProcessId() },
                ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
            },
        },
    };
    // The blob points at `params`. It must not be freed like an owned one.
    let request = std::mem::ManuallyDrop::new(PROPVARIANT {
        Anonymous: PROPVARIANT_0 {
            Anonymous: std::mem::ManuallyDrop::new(PROPVARIANT_0_0 {
                vt: VT_BLOB,
                wReserved1: 0,
                wReserved2: 0,
                wReserved3: 0,
                Anonymous: PROPVARIANT_0_0_0 {
                    blob: BLOB {
                        cbSize: size_of_val(&params) as u32,
                        pBlobData: std::ptr::from_mut(&mut params).cast(),
                    },
                },
            }),
        },
    });
    let (sender, ready) = channel();
    let handler: IActivateAudioInterfaceCompletionHandler = Ready(sender).into();
    unsafe {
        let operation = ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IAudioClient::IID,
            Some(std::ptr::from_ref(&*request)),
            &handler,
        )?;
        ready
            .recv_timeout(Duration::from_secs(3))
            .context("Windows did not answer")?;
        let mut status = HRESULT(0);
        let mut client: Option<IUnknown> = None;
        operation.GetActivateResult(&mut status, &mut client)?;
        status.ok()?;
        Ok(client.context("no sound client")?.cast()?)
    }
}

fn listen(levels: &Mutex<Levels>, stop: &AtomicBool) -> Result<()> {
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
    let _apartment = Apartment;
    let client = own_sound()?;
    let format = WAVEFORMATEX {
        wFormatTag: FLOAT,
        nChannels: 2,
        nSamplesPerSec: RATE,
        nAvgBytesPerSec: RATE * 8,
        nBlockAlign: 8,
        wBitsPerSample: 32,
        cbSize: 0,
    };
    let capture: IAudioCaptureClient = unsafe {
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_LOOPBACK,
            2_000_000,
            0,
            &format,
            None,
        )?;
        client.GetService()?
    };
    unsafe { client.Start()? };
    let mut analyzer = Analyzer::new();
    let mut silent = 0;
    while !stop.load(Ordering::Acquire) {
        let mut heard = false;
        while unsafe { capture.GetNextPacketSize()? } > 0 {
            let mut data = std::ptr::null_mut();
            let mut frames = 0;
            let mut flags = 0;
            unsafe {
                capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                let quiet = data.is_null() || flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
                if quiet {
                    analyzer.push(std::iter::repeat_n(0., frames as usize));
                } else {
                    let samples =
                        std::slice::from_raw_parts(data.cast::<f32>(), frames as usize * 2);
                    analyzer.push(
                        samples
                            .as_chunks::<2>()
                            .0
                            .iter()
                            .map(|[left, right]| (left + right) / 2.),
                    );
                }
                capture.ReleaseBuffer(frames)?;
            }
            heard = true;
        }
        // Windows sends nothing at all while the app is silent.
        silent = if heard { 0 } else { silent + 1 };
        let next = if silent > 8 {
            [0.; BARS]
        } else {
            analyzer.levels()
        };
        if let Ok(mut shared) = levels.lock() {
            *shared = next;
        }
        std::thread::sleep(PAUSE);
    }
    unsafe { client.Stop()? };
    Ok(())
}

struct Analyzer {
    recent: Vec<f32>,
    at: usize,
    shape: Vec<f32>,
    /// The loudest recent bar in decibels. Quiet volume still fills the graph.
    loudest: f32,
}

impl Analyzer {
    fn new() -> Self {
        Self {
            recent: vec![0.; WINDOW],
            at: 0,
            shape: (0..WINDOW)
                .map(|n| 0.5 - 0.5 * (2. * PI * n as f32 / WINDOW as f32).cos())
                .collect(),
            loudest: FLOOR,
        }
    }

    fn push(&mut self, samples: impl Iterator<Item = f32>) {
        for sample in samples {
            self.recent[self.at] = if sample.is_finite() { sample } else { 0. };
            self.at = (self.at + 1) % WINDOW;
        }
    }

    fn levels(&mut self) -> Levels {
        let mut real: Vec<f32> = (0..WINDOW)
            .map(|n| self.recent[(self.at + n) % WINDOW] * self.shape[n])
            .collect();
        let mut imaginary = vec![0.; WINDOW];
        transform(&mut real, &mut imaginary);
        let edge = |bar: usize| 26. * (19_200_f32 / 26.).powf(bar as f32 / BARS as f32);
        let decibels: Levels = std::array::from_fn(|bar| {
            let bin = |hz: f32| hz * WINDOW as f32 / RATE as f32;
            let first = bin(edge(bar)).round().max(1.) as usize;
            let last = (bin(edge(bar + 1)).round() as usize).max(first + 1);
            let peak = (first..last.min(WINDOW / 2))
                .map(|n| real[n].hypot(imaginary[n]))
                .fold(0_f32, f32::max)
                * 4.
                / WINDOW as f32;
            // Music gets quieter towards the top. The tilt evens that out.
            let tilt = 3. * (edge(bar) / 1000.).log2();
            20. * peak.max(1e-6).log10() + tilt
        });
        let peak = decibels.into_iter().fold(FLOOR, f32::max);
        self.loudest = (self.loudest - 0.03).max(peak);
        decibels.map(|level| ((level - self.loudest) / 48. + 0.85).clamp(0., 1.))
    }
}

/// A plain radix-2 Fourier transform. The length must be a power of two.
fn transform(real: &mut [f32], imaginary: &mut [f32]) {
    let count = real.len();
    let bits = count.trailing_zeros();
    for n in 0..count {
        let other = n.reverse_bits() >> (usize::BITS - bits);
        if other > n {
            real.swap(n, other);
            imaginary.swap(n, other);
        }
    }
    let mut size = 2;
    while size <= count {
        let half = size / 2;
        for k in 0..half {
            let (sin, cos) = (-2. * PI * k as f32 / size as f32).sin_cos();
            for start in (0..count).step_by(size) {
                let (a, b) = (start + k, start + k + half);
                let re = real[b] * cos - imaginary[b] * sin;
                let im = real[b] * sin + imaginary[b] * cos;
                (real[b], imaginary[b]) = (real[a] - re, imaginary[a] - im);
                real[a] += re;
                imaginary[a] += im;
            }
        }
        size *= 2;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tone_lights_up_its_own_bar_and_silence_none() {
        let mut analyzer = Analyzer::new();
        assert!(analyzer.levels().iter().all(|level| *level < 0.05));
        let loudest = |analyzer: &mut Analyzer, hz: f32| {
            analyzer.push((0..WINDOW).map(|n| 0.5 * (2. * PI * hz * n as f32 / RATE as f32).sin()));
            let levels = analyzer.levels();
            (0..BARS)
                .max_by(|a, b| levels[*a].total_cmp(&levels[*b]))
                .unwrap()
        };
        let low = loudest(&mut analyzer, 60.);
        let middle = loudest(&mut analyzer, 1000.);
        let high = loudest(&mut analyzer, 9000.);
        assert!(low < 10, "{low}");
        assert!((22..=26).contains(&middle), "{middle}");
        assert!(high > 36, "{high}");
    }

    #[test]
    fn windows_lets_the_app_hear_itself() {
        let stop = Arc::new(AtomicBool::new(false));
        let levels = Arc::new(Mutex::new([0.; BARS]));
        let thread = {
            let (stop, levels) = (stop.clone(), levels.clone());
            std::thread::spawn(move || listen(&levels, &stop))
        };
        std::thread::sleep(Duration::from_millis(300));
        stop.store(true, Ordering::Release);
        // A build computer may have no sound service at all.
        if let Err(error) = thread.join().unwrap() {
            eprintln!("no sound service: {error:#}");
        }
    }
}
