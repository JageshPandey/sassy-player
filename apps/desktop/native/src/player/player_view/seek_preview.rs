//! The picture above the seek bar. It has the shape of the video, follows the
//! pointer and always shows the closest frame that is ready.
use std::{path::Path, sync::Arc};

use gpui::{
    Bounds, Context, Div, Pixels, Point, RenderImage, Window, div, img, prelude::*, px, rgb, rgba,
};
use gpui_ce_motion::{Motion, MotionState, Target};
use image::Frame;

use super::{
    PlayerView,
    quick_open::previews::supports_preview,
    scrub::{Scrubber, Spec, decode},
    timeline::time_label,
};

/// Distance from the pointer's rail to the picture.
const GAP: f32 = 20.;
const MARGIN: f32 = 8.;
/// Leaving the seek bar by a few pixels does not close the preview.
const SLACK: f32 = 5.;

#[derive(Default)]
pub(super) struct SeekPreview {
    scrub: Option<Scrub>,
    hover: Option<Hover>,
    /// Where the picture was, while it fades away.
    leaving: Option<Hover>,
    motion: MotionState,
    present: bool,
    moving: bool,
    viewport: gpui::Size<Pixels>,
    scale: f32,
}

struct Scrub {
    source: String,
    scrubber: Scrubber,
    shown: Option<(u64, Arc<RenderImage>)>,
    _updates: gpui::Task<()>,
}

#[derive(Clone)]
struct Hover {
    track: Bounds<Pixels>,
    x: Pixels,
}

/// Fit the picture to the video, not the video to a fixed frame. Wide, square
/// and upright videos all cover a similar area.
fn picture_size(aspect: f64, viewport: gpui::Size<Pixels>, factor: f32) -> [f32; 2] {
    let aspect = (aspect as f32).clamp(0.3, 4.);
    let room = f32::from(viewport.width);
    let grow = (room / 1280.).clamp(1., 1.35) * factor;
    let width = (320. * grow).min(room - 2. * MARGIN).max(120.);
    let height = (250. * grow).min(f32::from(viewport.height) * 0.5).max(90.);
    let width = width.min(height * aspect);
    [width.round(), (width / aspect).round()]
}

impl PlayerView {
    pub(super) fn seek_preview_moves(&self) -> bool {
        let view = &self.timeline_preview;
        view.moving || view.present != view.hover.is_some()
    }

    pub(super) fn seek_preview_open(&self) -> bool {
        self.timeline_preview.hover.is_some()
    }

    /// Open the decoder while the pointer is still on its way to the bar.
    pub(super) fn warm_seek_preview(&mut self, cx: &mut Context<Self>) {
        if self.timeline_preview.scrub.is_none() {
            self.prepare_scrubber(self.ui.position, cx);
        }
    }

    fn prepare_scrubber(&mut self, position: f64, cx: &mut Context<Self>) -> bool {
        let duration = self.ui.duration;
        if !self.ui.timeline_preview || !duration.is_finite() || duration < 0.5 {
            return false;
        }
        let Some(source) = self.controller.local_video_source() else {
            return false;
        };
        let aspect = self.ui.video_aspect_ratio.unwrap_or(16. / 9.);
        let turn = self.ui.geometry.degrees();
        let view = &self.timeline_preview;
        let scale = view.scale.clamp(1., 1.75) * 1.1;
        let size = picture_size(
            aspect,
            view.viewport,
            self.ui.timeline_preview_size.factor(),
        )
        .map(|side| ((side * scale / 2.).round() as usize * 2).clamp(32, 960));
        if let Some(scrub) = &self.timeline_preview.scrub {
            let spec = scrub.scrubber.spec();
            let shape = spec.size[0] as f64 / spec.size[1] as f64;
            if scrub.source == source
                && spec.turn == turn
                && (spec.duration - duration).abs() <= 0.1
                // A much larger window needs sharper pictures.
                && size[0] as f64 <= spec.size[0] as f64 * 1.3
                && (shape / aspect.clamp(0.3, 4.) - 1.).abs() < 0.04
            {
                return true;
            }
        }
        if !supports_preview(Path::new(source)) {
            return false;
        }
        let source = source.to_owned();
        self.close_seek_preview(cx);
        let (scrubber, mut changes) = Scrubber::new(
            Spec {
                path: Path::new(&source).to_owned(),
                duration,
                size,
                turn,
            },
            (position.max(0.) * 1000.) as u64,
        );
        let updates = cx.spawn(async move |view, cx| {
            while changes.changed().await.is_ok() {
                if view
                    .update(cx, |view, cx| {
                        if view.seek_preview_open() && view.refresh_picture(cx) {
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        });
        self.timeline_preview.scrub = Some(Scrub {
            source,
            scrubber,
            shown: None,
            _updates: updates,
        });
        true
    }

    /// Follow the pointer, or the knob while it is being dragged.
    pub(in crate::player) fn preview_timeline(
        &mut self,
        track: Bounds<Pixels>,
        x: Pixels,
        cx: &mut Context<Self>,
    ) {
        if track.size.width <= px(0.) {
            return;
        }
        let x = x.clamp(track.left(), track.right());
        if self
            .timeline_preview
            .hover
            .as_ref()
            .is_some_and(|hover| hover.x == x && hover.track == track)
        {
            return;
        }
        let fraction = f64::from((x - track.left()) / track.size.width);
        let duration = self.ui.duration;
        if !self.prepare_scrubber(fraction * duration, cx) {
            return;
        }
        self.timeline_preview.hover = Some(Hover { track, x });
        self.timeline_preview.leaving = None;
        let scale = f64::from(self.timeline_preview.scale.max(1.));
        if let Some(scrub) = &self.timeline_preview.scrub {
            let pixel = duration * 1000. / f64::from(f32::from(track.size.width));
            scrub.scrubber.point(
                (fraction * duration * 1000.) as u64,
                (pixel * 0.6) as u64,
                pixel / scale,
            );
        }
        self.refresh_picture(cx);
        cx.notify();
    }

    /// The time under the pointer, for the seek bar itself.
    pub(in crate::player) fn hovered_time(&self) -> Option<f64> {
        self.target().map(|ms| ms as f64 / 1000.)
    }

    fn target(&self) -> Option<u64> {
        self.time_at(self.timeline_preview.hover.as_ref()?)
    }

    fn time_at(&self, hover: &Hover) -> Option<u64> {
        let fraction = f64::from((hover.x - hover.track.left()) / hover.track.size.width);
        Some((fraction * self.ui.duration * 1000.) as u64)
    }

    fn refresh_picture(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(target) = self.target() else {
            return false;
        };
        let Some(scrub) = &mut self.timeline_preview.scrub else {
            return false;
        };
        let Some((at, data)) = scrub.scrubber.picture(target) else {
            return false;
        };
        if scrub.shown.as_ref().is_some_and(|(shown, _)| *shown == at) {
            return false;
        }
        let Some(pixels) = decode(&data) else {
            return false;
        };
        let image = Arc::new(RenderImage::new([Frame::new(pixels)]));
        if let Some((_, old)) = scrub.shown.replace((at, image)) {
            release(old, cx);
        }
        true
    }

    pub(super) fn track_seek_preview(&mut self, pointer: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(hover) = &self.timeline_preview.hover else {
            return;
        };
        if self.slider_drag.is_none() && !hover.track.dilate(px(SLACK)).contains(&pointer) {
            self.dismiss_seek_preview();
            cx.notify();
        }
    }

    /// Hide the picture and keep its frames for the next hover.
    pub(super) fn dismiss_seek_preview(&mut self) {
        if let Some(hover) = self.timeline_preview.hover.take() {
            self.timeline_preview.leaving = Some(hover);
        }
        if let Some(scrub) = &self.timeline_preview.scrub {
            scrub.scrubber.rest();
        }
    }

    pub(super) fn close_seek_preview(&mut self, cx: &mut Context<Self>) {
        self.timeline_preview.hover = None;
        self.timeline_preview.leaving = None;
        if let Some(scrub) = self.timeline_preview.scrub.take()
            && let Some((_, image)) = scrub.shown
        {
            release(image, cx);
        }
    }

    pub(super) fn render_seek_preview(
        &mut self,
        allowed: bool,
        reduced: bool,
        window: &mut Window,
    ) -> Option<Div> {
        let viewport = window.viewport_size();
        self.timeline_preview.viewport = viewport;
        self.timeline_preview.scale = window.scale_factor();
        let now = self.clock.elapsed();
        let view = &mut self.timeline_preview;
        let present = view.hover.is_some();
        let hidden = Target::default().y(8.).opacity(0.);
        let frame = view.motion.sample(
            Motion::new(Target::default().y(0.).opacity(1.))
                .initial(hidden)
                .exit(hidden)
                .present(present)
                .transition(if present {
                    crate::player::motion::arrive(170)
                } else {
                    crate::player::motion::leave(120)
                }),
            now,
            reduced,
        );
        view.present = present;
        view.moving = frame.is_animating();
        crate::player::motion::request_frame(frame, window);
        if !frame.is_mounted() {
            view.leaving = None;
            return None;
        }
        let hover = view.hover.as_ref().or(view.leaving.as_ref())?.clone();
        let target = self.time_at(&hover)?;
        let scrub = self.timeline_preview.scrub.as_ref()?;
        if !allowed
            || self.controller.local_video_source() != Some(scrub.source.as_str())
            || hover.track.right() > viewport.width
            || hover.track.bottom() > viewport.height
        {
            self.dismiss_seek_preview();
            self.timeline_preview.leaving = None;
            return None;
        }
        let [width, height] = scrub.scrubber.spec().size;
        let aspect = width as f64 / height as f64;
        let [mut width, mut height] =
            picture_size(aspect, viewport, self.ui.timeline_preview_size.factor());
        let room = (f32::from(hover.track.top()) - GAP - MARGIN).max(1.);
        if height > room {
            width *= room / height;
            height = room;
        }
        let left = (f32::from(hover.x) - width / 2.)
            .min(f32::from(viewport.width) - width - MARGIN)
            .max(MARGIN);
        let p = self.palette;
        let stamp = time_label(target as f64 / 1000., &self.ui);
        Some(
            div()
                .absolute()
                .left(px(left))
                .top(hover.track.top() - px(GAP + height - frame.target().y_px()))
                .opacity(frame.target().alpha())
                .w(px(width))
                .h(px(height))
                .rounded(px(12.))
                .overflow_hidden()
                .bg(p.strong)
                .shadow_lg()
                .children(scrub.shown.as_ref().map(|(_, image)| {
                    img(image.clone())
                        .size_full()
                        .object_fit(gpui::ObjectFit::Fill)
                        .rounded(px(12.))
                }))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(px(12.))
                        .border_1()
                        .border_color(rgba(0xffffff3d))
                        .flex()
                        .items_end()
                        .justify_center()
                        .pb(px(6.))
                        .child(
                            div()
                                .bg(rgba(0x07090bd9))
                                .rounded_full()
                                .px(px(9.))
                                .text_color(rgb(0xffffff))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_size(px(12.5))
                                .line_height(px(20.))
                                .child(stamp),
                        ),
                ),
        )
    }
}

fn release(image: Arc<RenderImage>, cx: &mut Context<PlayerView>) {
    cx.defer(move |cx| cx.drop_image(image, None));
}

#[cfg(all(test, windows))]
pub(super) mod probe;

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::size;

    #[test]
    fn the_picture_takes_the_shape_of_the_video() {
        let window = size(px(1280.), px(720.));
        assert_eq!(picture_size(16. / 9., window, 1.), [320., 180.]);
        assert_eq!(picture_size(16. / 9., window, 0.85), [272., 153.]);
        assert_eq!(picture_size(9. / 16., window, 1.), [141., 250.]);
        let [width, height] = picture_size(2.39, window, 1.);
        assert_eq!((width, height), (320., 134.));
        // A narrow window still leaves its margins, and a wide one grows it.
        assert!(picture_size(16. / 9., size(px(300.), px(500.)), 1.)[0] <= 284.);
        assert!(picture_size(16. / 9., size(px(1920.), px(1080.)), 1.)[0] > 420.);
    }
}
