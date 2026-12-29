//! Short confirmations on top of the video. Settings appear at the top, jumps
//! appear on the side they move to, so the eye never has to search.
use std::time::{Duration, Instant};

use gpui::{
    Context, Div, FontWeight, MouseButton, SharedString, Stateful, Window, div, prelude::*, px,
    relative,
};
use gpui_ce_motion::{Frame, Motion, MotionState, Target};
use sassy_core::PlaybackCommand;
use serde_json::Value;

use super::PlayerView;
use crate::player::{
    motion::{arrive, leave},
    theme::icon,
    widgets::command,
};

/// Presses this close together are shown as one longer jump.
const SAME_JUMP: Duration = Duration::from_millis(900);

/// Play, pause and jumps grow a little while they appear and while they go.
const START_SIZE: f32 = 0.78;
const END_SIZE: f32 = 1.12;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Top,
    Left,
    Right,
    Centre,
}

impl Place {
    fn of(glyph: &str) -> Self {
        match glyph {
            "skipBack" => Self::Left,
            "skipAhead" => Self::Right,
            "play" | "pause" => Self::Centre,
            _ => Self::Top,
        }
    }

    /// Long enough to read. Play and pause only need a glance.
    fn time(self) -> Duration {
        Duration::from_millis(if self == Self::Centre { 320 } else { 1100 })
    }

    /// Sections also say which key comes next.
    fn reading_time(glyph: &str) -> Duration {
        match glyph {
            "repeat" => Duration::from_millis(2400),
            _ => Self::of(glyph).time(),
        }
    }
}

/// The confirmation on screen. It stays here until it has faded out.
#[derive(Default)]
pub(super) struct Indicator {
    shown: Option<(&'static str, SharedString)>,
    present: bool,
    motion: MotionState,
    frame: Option<Frame>,
}

impl Indicator {
    fn show(&mut self, glyph: &'static str, value: SharedString) {
        let place = Place::of(glyph);
        // Another number in the same place continues. Anything else, and
        // every press of play or pause, starts from the beginning.
        if place == Place::Centre || self.shown.as_ref().map(|(g, _)| Place::of(g)) != Some(place) {
            self.motion = MotionState::default();
        }
        self.shown = Some((glyph, value));
        self.present = true;
    }

    pub(super) fn shows(&self, glyph: &str) -> bool {
        self.present
            && self
                .shown
                .as_ref()
                .is_some_and(|(shown, _)| *shown == glyph)
    }

    /// Returns whether another frame is needed.
    pub(super) fn sample(&mut self, now: Duration, reduced: bool) -> bool {
        let Some((glyph, _)) = &self.shown else {
            return false;
        };
        // At the top `y` is a distance, for the other places a size.
        let [before, after] = match Place::of(glyph) {
            Place::Top => [-14., -8.],
            Place::Centre => [START_SIZE - 1., END_SIZE - 1.],
            _ => [START_SIZE - 1., 0.],
        };
        let motion = Motion::new(Target::default().y(0.).opacity(1.))
            .initial(Target::default().y(before).opacity(0.))
            .exit(Target::default().y(after).opacity(0.))
            .present(self.present)
            .transition(if self.present {
                arrive(200)
            } else {
                leave(240)
            });
        let frame = self.motion.sample(motion, now, reduced);
        if !frame.is_mounted() {
            *self = Self::default();
            return false;
        }
        self.frame = Some(frame);
        frame.is_animating()
    }
}

/// Thin black glass: the picture stays visible and white reads on any scene.
const GLASS: u32 = 0x00000057;
const INK: u32 = 0xffffffff;

impl PlayerView {
    pub(super) fn show_indicator(
        &mut self,
        glyph: &'static str,
        value: SharedString,
        cx: &mut Context<Self>,
    ) {
        self.indicator.show(glyph, value);
        let timer = cx.background_executor().timer(Place::reading_time(glyph));
        self.feedback_task = Some(cx.spawn(async move |view, cx| {
            timer.await;
            let _ = view.update(cx, |view, cx| {
                view.feedback_task = None;
                view.hide_indicator(cx);
            });
        }));
        cx.notify();
    }

    pub(super) fn hide_indicator(&mut self, cx: &mut Context<Self>) {
        self.indicator.present = false;
        cx.notify();
    }

    /// Play or pause and show which one it was in the middle of the picture.
    pub(super) fn toggle_playback(&mut self, cx: &mut Context<Self>) {
        if self.ui.loaded && !self.ui.audio_only {
            let glyph = if self.ui.playing { "pause" } else { "play" };
            self.show_indicator(glyph, SharedString::default(), cx);
        }
        self.send("togglePlayback", Value::Null, cx);
    }

    /// Jump and show how far, adding up quick repeats like 10, 20, 30.
    pub(in crate::player) fn skip(&mut self, seconds: f64, show: bool, cx: &mut Context<Self>) {
        if !self.ui.loaded {
            return;
        }
        self.playback(PlaybackCommand::SeekBy(seconds), cx);
        if !show {
            return;
        }
        let now = Instant::now();
        let total = self
            .skipped
            .filter(|(total, at)| {
                total.signum() == seconds.signum() && now.duration_since(*at) < SAME_JUMP
            })
            .map_or(seconds, |(total, _)| total + seconds);
        self.skipped = Some((total, now));
        let glyph = if seconds < 0. {
            "skipBack"
        } else {
            "skipAhead"
        };
        self.show_indicator(glyph, format!("{:.0} s", total.abs()).into(), cx);
    }

    pub(super) fn feedback(&self, window: &Window) -> Option<Div> {
        let (glyph, value) = self.indicator.shown.as_ref()?;
        let target = self.indicator.frame?.target();
        let opacity = target.alpha().clamp(0., 1.);
        let place = Place::of(glyph);
        let viewport = window.viewport_size();
        let small = self.floating.is_some();
        let ink = gpui::rgba(INK);
        if place != Place::Top {
            let full = px(if small { 58. } else { 86. });
            let size = full * (1. + target.y_px());
            let badge = div()
                .size(size)
                .rounded_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(2.))
                .bg(gpui::rgba(GLASS))
                .text_color(ink)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(if small { 12. } else { 14. }))
                .child(icon(
                    *glyph,
                    ink,
                    match (place, small) {
                        (Place::Centre, false) => 36.,
                        (Place::Centre, true) => 26.,
                        (_, false) => 26.,
                        (_, true) => 20.,
                    },
                ))
                .when(!value.is_empty(), |el| el.child(value.clone()));
            let side = match place {
                Place::Centre => (viewport.width - size) / 2.,
                _ => (viewport.width * 0.18 - full / 2.).max(px(10.)) + (full - size) / 2.,
            };
            return Some(
                div()
                    .absolute()
                    .top((viewport.height - size) / 2.)
                    .opacity(opacity)
                    .map(|el| {
                        if place == Place::Right {
                            el.right(side)
                        } else {
                            el.left(side)
                        }
                    })
                    .child(badge),
            );
        }
        let level = glyph
            .starts_with("volume")
            .then(|| self.effective_volume().clamp(0., 1.) as f32);
        let pill = div()
            .max_w((viewport.width - px(24.)).max(px(100.)))
            .h(px(if small { 32. } else { 40. }))
            .px(px(if small { 12. } else { 18. }))
            .flex()
            .items_center()
            .gap(px(12.))
            .rounded_full()
            .bg(gpui::rgba(GLASS))
            .text_color(ink)
            .text_size(px(if small { 13. } else { 15. }))
            .font_weight(FontWeight::SEMIBOLD)
            .child(icon(*glyph, ink, if small { 16. } else { 20. }))
            .when_some(level.filter(|_| !small), |el, level| {
                el.child(
                    div()
                        .w(px(128.))
                        .h(px(5.))
                        .rounded_full()
                        .bg(gpui::Rgba { a: 0.3, ..ink })
                        .child(
                            div()
                                .h_full()
                                .w(relative(level))
                                .rounded_full()
                                .bg(self.palette.accent),
                        ),
                )
            })
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    // The pill must not change its width while the number does.
                    .when(level.is_some(), |el| el.w(px(28.)).text_right())
                    .child(value.clone()),
            );
        Some(
            div()
                .absolute()
                .top(px(if small { 42. } else { 56. } + target.y_px()))
                .opacity(opacity)
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(pill),
        )
    }

    /// The main action of an empty player.
    pub(super) fn open_button(&self, cx: &Context<Self>) -> Stateful<Div> {
        let p = self.palette;
        let button = div()
            .id("open-video")
            .mt_4()
            .h(px(44.))
            .px_6()
            .flex()
            .items_center()
            .gap_2()
            .rounded_full()
            .bg(p.accent)
            .text_color(p.on_accent)
            .text_size(px(15.))
            .font_weight(FontWeight::SEMIBOLD)
            .hover(|style| style.opacity(0.9))
            .active(|style| style.opacity(0.75))
            // A second click must not count as a double click on the stage.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(icon("openMedia", p.on_accent, 20.))
            .child(self.ui.label("media.openVideo"));
        command(button, "openMedia", Value::Null, !self.picker_open, cx)
    }
}
