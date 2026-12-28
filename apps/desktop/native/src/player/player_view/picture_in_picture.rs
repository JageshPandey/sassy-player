//! A small window that stays above other programs with only the controls that
//! fit it.
use std::time::Duration;

use gpui::{BoxShadow, Context, Div, FontWeight, Rgba, Stateful, Window, div, prelude::*, px};
use serde_json::{Value, json};

use super::{PlayerView, VolumeRoom, mix, soft_fade};
use crate::player::{
    theme::{Palette, scaled_icon},
    toolbar::NativePlaybackControl,
    widgets::{command, seek_slider, tooltip},
    window_layout::floating::{self, Floating},
};

/// Room for the controls along the lower edge, so subtitles stay above them.
pub(super) fn covered(height: f32) -> f32 {
    if height >= LOWER_ROW { 62. } else { 26. }
}

/// Width for the volume line beside the speaker.
const FLOATING_VOLUME: f32 = 92.;
/// Lower windows show the timeline without the row below it.
const LOWER_ROW: f32 = 176.;
const EDGE: f32 = 8.;
const SMALL: f32 = 28.;
const WHITE: Rgba = Rgba {
    r: 1.,
    g: 1.,
    b: 1.,
    a: 1.,
};
/// Grey enough to carry a white symbol on a bright scene.
const DISC: Rgba = Rgba {
    r: 0.24,
    g: 0.24,
    b: 0.26,
    a: 0.5,
};
const GLASS: Rgba = Rgba {
    r: 0.05,
    g: 0.05,
    b: 0.07,
    a: 1.,
};

pub(super) struct FloatingPlayer {
    window: Floating,
    playlist: bool,
    manually_resized: bool,
    aspect: f64,
}

impl PlayerView {
    pub(super) fn toggle_picture_in_picture(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.floating.is_some() {
            self.leave_picture_in_picture(cx);
            return;
        }
        if !self.ui.loaded || self.ui.audio_only || self.ui.video_aspect_ratio.is_none() {
            return;
        }
        let fullscreen = window.is_fullscreen();
        if fullscreen {
            window.toggle_fullscreen();
        }
        let handle = self.playback_window();
        cx.spawn(async move |_, cx| {
            if fullscreen {
                // Windows restores the frame in a later message.
                cx.background_executor()
                    .timer(Duration::from_millis(180))
                    .await;
            }
            let ready = handle.update(cx, |view, window, cx| view.prepare_floating(window, cx));
            let Ok(Some((floating, aspect))) = ready else {
                return;
            };
            #[cfg(windows)]
            floating.enter(aspect);
            #[cfg(unix)]
            let _ = handle.update(cx, |_, window, _| floating.enter(aspect, window));
        })
        .detach();
    }

    fn prepare_floating(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<(Floating, f64)> {
        if window.is_fullscreen() || self.floating.is_some() || !self.ui.loaded {
            return None;
        }
        let aspect = self.ui.video_aspect_ratio?;
        let floating = Floating::new(window, self.topmost)?;
        self.floating = Some(FloatingPlayer {
            window: floating,
            playlist: self.ui.playlist,
            manually_resized: self.manually_resized.get(),
            aspect,
        });
        self.topmost = true;
        self.controller.cover_window(floating::holds(aspect));
        self.close_playback_control_popup();
        self.focus.focus(window, cx);
        self.send("closePanels", Value::Null, cx);
        Some((floating, aspect))
    }

    pub(super) fn leave_picture_in_picture(&mut self, cx: &mut Context<Self>) {
        let Some(floating) = self.floating.take() else {
            return;
        };
        self.topmost = floating.window.topmost();
        self.controller.cover_window(false);
        if floating.playlist && !self.ui.playlist {
            self.send("togglePlaylist", Value::Null, cx);
        }
        #[cfg(unix)]
        let handle = self.playback_window();
        cx.spawn(async move |view, cx| {
            #[cfg(windows)]
            floating.window.leave();
            #[cfg(unix)]
            let _ = handle.update(cx, |_, window, _| floating.window.leave(window));
            let _ = view.update(cx, |view, cx| {
                view.manually_resized.set(floating.manually_resized);
                // Another video may have started in the small window.
                if view.ui.video_aspect_ratio != Some(floating.aspect) {
                    view.fit_pending = view.ui.video_aspect_ratio.is_some();
                    view.schedule_window_fit(cx);
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// Another video or a rotation changed the shape of the picture.
    pub(super) fn reshape_floating(&mut self, cx: &Context<Self>) {
        let (Some(floating), Some(aspect)) = (&self.floating, self.ui.video_aspect_ratio) else {
            return;
        };
        let window = floating.window;
        self.controller.cover_window(floating::holds(aspect));
        #[cfg(unix)]
        let handle = self.playback_window();
        cx.spawn(async move |_, _cx| {
            #[cfg(windows)]
            window.reshape(aspect);
            #[cfg(unix)]
            let _ = handle.update(_cx, |_, native, _| window.reshape(aspect, native));
        })
        .detach();
    }

    /// Sits on the picture without a panel. Only the lower edge gets a little
    /// darker, so the white line and the time stay readable on a bright scene.
    pub(super) fn floating_controls(&self, window: &Window, cx: &Context<Self>) -> Div {
        let ui = &self.ui;
        let viewport = window.viewport_size();
        let (width, height) = (f32::from(viewport.width), f32::from(viewport.height));
        let fit = Fit::new(width, height);
        let p = Palette {
            text: WHITE,
            ..self.palette
        };
        let explained = |button, label: &str| tooltip(button, ui.label(label), self.palette);
        let small = |id, glyph, label: &str, active| {
            explained(self.glass(id, glyph, SMALL, 16., active, cx), label)
        };
        let corner = div()
            .occlude()
            .flex()
            .flex_none()
            .gap(px(4.))
            .child(command(
                small(
                    "leave-picture-in-picture",
                    "leavePictureInPicture",
                    "controls.exitPictureInPicture",
                    false,
                ),
                "contextItem",
                json!("pictureInPicture"),
                true,
                cx,
            ))
            .when(fit.minimize, |el| {
                el.child(
                    small(
                        "minimize-floating",
                        "minimize|windowMinimize",
                        "controls.minimize",
                        false,
                    )
                    .cursor_pointer()
                    .on_click(|_, window, _| window.minimize_window()),
                )
            })
            .child(command(
                small(
                    "close-floating",
                    "close|windowClose",
                    "controls.close",
                    false,
                ),
                "contextItem",
                json!("closeWindow"),
                true,
                cx,
            ));
        let top = div()
            .absolute()
            .top(px(EDGE))
            .left(px(EDGE + 2.))
            .right(px(EDGE))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(
                div().flex_1().min_w_0().flex().children(
                    self.title(p, 12.5)
                        .filter(|_| fit.title)
                        .map(|title| halo(title.max_w_full())),
                ),
            )
            .child(corner);

        let step = |control: NativePlaybackControl, size: f32, glyph: f32| {
            command(
                explained(
                    self.glass(control.action(), control.glyph(), size, glyph, false, cx)
                        .occlude(),
                    control.label(),
                ),
                control.action(),
                Value::Null,
                control.enabled(ui, false),
                cx,
            )
        };
        let queued = fit.queue && (ui.queued_previous || ui.queued_next);
        let (glyph, label) = if ui.playing {
            ("pause", "controls.pause")
        } else {
            ("play", "controls.play")
        };
        let side = fit.play * 0.7;
        let centre = div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(fit.play * 0.26))
            .when(queued, |el| {
                el.child(step(NativePlaybackControl::Previous, SMALL, 15.))
            })
            .when(fit.skip, |el| {
                el.child(step(NativePlaybackControl::SeekBack, side, side * 0.64))
            })
            .child(command(
                explained(
                    self.play_disc("floating-play", glyph, fit.play, DISC, WHITE, cx),
                    label,
                )
                .occlude(),
                "togglePlayback",
                Value::Null,
                true,
                cx,
            ))
            .when(fit.skip, |el| {
                el.child(step(NativePlaybackControl::SeekForward, side, side * 0.64))
            })
            .when(queued, |el| {
                el.child(step(NativePlaybackControl::Next, SMALL, 15.))
            });

        let (position, current, total) = self.timeline();
        let captions = ui.tracks.iter().filter(|track| track.kind == "sub");
        let shown = captions.clone().any(|track| track.selected);
        let has_captions = captions.count() > 0;
        let lower = self
            .volume_neighbours(cx)
            .occlude()
            .h(px(SMALL))
            .gap(px(4.))
            .child(
                halo(div())
                    .flex_none()
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(WHITE)
                    .child(if fit.total {
                        format!("{current} / {total}")
                    } else {
                        current
                    }),
            )
            .child(div().flex_1())
            .when(fit.speed, |el| {
                el.child(
                    explained(
                        self.glass_backing("floating-speed", SMALL, ui.speed != 1., cx)
                            .w_auto()
                            .px(px(9.))
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.glyph(ui.speed != 1.))
                            .child(ui.speed_label.clone()),
                        "controls.openPlaybackSpeed",
                    )
                    .cursor_pointer()
                    .on_click(cx.listener(|view, _, _, cx| {
                        view.set_speed(next_speed(view.ui.speed), cx);
                    })),
                )
            })
            .when(has_captions && fit.captions, |el| {
                el.child(
                    small(
                        "floating-captions",
                        "subtitles",
                        "shortcuts.actions.cycleSubtitles",
                        shown,
                    )
                    .cursor_pointer()
                    .on_click(cx.listener(|view, _, _, cx| view.cycle_track("subtitle", cx))),
                )
            })
            .child(
                self.volume_area(cx)
                    .rounded_full()
                    .bg(Rgba {
                        a: 0.36 * self.volume_reveal(),
                        ..GLASS
                    })
                    // The window edge is at the right, so the line opens to the left.
                    .children(
                        self.volume_line(VolumeRoom::new(FLOATING_VOLUME), p, cx)
                            .filter(|_| fit.volume),
                    )
                    .child(command(
                        small(
                            "floating-mute",
                            self.volume_glyph(),
                            if ui.muted {
                                "controls.unmute"
                            } else {
                                "controls.mute"
                            },
                            false,
                        ),
                        "toggleMute",
                        Value::Null,
                        true,
                        cx,
                    )),
            );
        let bottom = div()
            .absolute()
            .left(px(EDGE + 4.))
            .right(px(EDGE + 4.))
            .bottom(px(if fit.lower { EDGE } else { 2. }))
            .flex()
            .flex_col()
            .child(div().flex().occlude().child(seek_slider(
                position,
                ui.duration,
                self.seek_growth,
                p,
                cx,
            )))
            .when(fit.lower, |el| el.child(lower));
        div()
            .absolute()
            .inset_0()
            .child(
                soft_fade(
                    Rgba { a: 0.5, ..GLASS },
                    (height * 0.34).clamp(44., 120.),
                    true,
                )
                .bottom_0(),
            )
            .child(centre)
            .child(top)
            .child(bottom)
    }

    /// Clear glass: the picture stays visible through the button. The row
    /// around it keeps clicks from the video. A button that did so itself
    /// would also hide the pointer from the volume area it sits in.
    fn glass_backing(
        &self,
        id: &'static str,
        size: f32,
        active: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let feel = self.feel(id);
        let light = Rgba { a: 0.92, ..WHITE };
        let rest = Rgba {
            a: if active { 0.56 } else { 0.36 },
            ..GLASS
        };
        self.live_area(id, cx)
            .size(px(size))
            .rounded_full()
            .border_1()
            .border_color(Rgba {
                a: 0.12 + 0.14 * feel.hover,
                ..WHITE
            })
            .bg(mix(
                rest,
                light,
                (0.2 * feel.hover + 0.12 * feel.press).min(1.),
            ))
    }

    fn glass(
        &self,
        id: &'static str,
        glyph: &'static str,
        size: f32,
        glyph_size: f32,
        active: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let color = if active { self.palette.accent } else { WHITE };
        self.glass_backing(id, size, active, cx).child(scaled_icon(
            glyph,
            color,
            glyph_size,
            self.feel(id).scale(),
        ))
    }
}

/// What fits into the window at its present size.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Fit {
    play: f32,
    title: bool,
    minimize: bool,
    skip: bool,
    queue: bool,
    lower: bool,
    total: bool,
    captions: bool,
    speed: bool,
    volume: bool,
}

impl Fit {
    fn new(width: f32, height: f32) -> Self {
        Self {
            play: (width.min(height * 1.6) * 0.15).clamp(40., 76.),
            title: width >= 220.,
            minimize: width >= 180.,
            skip: width >= 180.,
            queue: width >= 320.,
            lower: height >= LOWER_ROW,
            total: width >= 220.,
            captions: width >= 180.,
            speed: width >= 300.,
            volume: width >= 360.,
        }
    }
}

fn next_speed(now: f64) -> f64 {
    [1., 1.25, 1.5, 2.]
        .into_iter()
        .find(|speed| *speed > now + 0.001)
        .unwrap_or(1.)
}

fn shade(alpha: f32, blur: f32) -> Vec<BoxShadow> {
    vec![BoxShadow::new(px(0.), px(0.), Rgba { a: alpha, ..GLASS }.into()).blur_radius(px(blur))]
}

/// A soft shadow close around text, instead of a dark panel.
fn halo(text: Div) -> Div {
    text.px(px(4.)).rounded_full().shadow(shade(0.36, 9.))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controls_never_overlap_at_any_size_the_window_can_have() {
        for width in (130..1200).step_by(10) {
            for aspect in [0.3, 0.5625, 0.75, 1., 1.333, 1.778, 2.39, 4.] {
                let (width, height) = (width as f32, width as f32 / aspect);
                if height < 112. {
                    continue;
                }
                let fit = Fit::new(width, height);
                let side = fit.play * 0.7;
                let gap = fit.play * 0.26;
                let row = fit.play
                    + if fit.skip { 2. * (side + gap) } else { 0. }
                    + if fit.queue { 2. * (SMALL + gap) } else { 0. };
                assert!(row <= width - 8., "{width}x{height}: {row}");
                let below = height / 2. - fit.play / 2.;
                assert!(EDGE + SMALL <= below, "{width}x{height} top");
                let bottom = if fit.lower { EDGE + SMALL + 20. } else { 22. };
                assert!(bottom <= below, "{width}x{height} bottom");
            }
        }
    }

    #[test]
    fn the_speed_button_goes_round() {
        assert_eq!(next_speed(1.), 1.25);
        assert_eq!(next_speed(1.1), 1.25);
        assert_eq!(next_speed(2.), 1.);
        assert_eq!(next_speed(0.5), 1.);
        assert_eq!(next_speed(4.), 1.);
    }
}
