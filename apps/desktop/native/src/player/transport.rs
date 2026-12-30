use gpui::{AnyElement, Context, Div, FontWeight, Rgba, Stateful, Window, div, prelude::*, px};
use serde_json::{Value, json};

use super::{
    player_view::{MORE, PlayerView, VolumeRoom, mix, soft_fade},
    theme::scaled_icon,
    toolbar::{ControlPosition, NativePlaybackControl},
    ui_state::MediaPanel,
    widgets::{SEEK_GROWTH, button_feedback, command, seek_slider, tooltip, tooltip_keys},
};

/// How far the bar fades into the picture above it. There is no panel and no
/// edge, the video simply gets darker towards the controls.
const SHADE: f32 = 96.;

impl PlayerView {
    pub(super) fn transport(&self, slide: f32, window: &Window, cx: &Context<Self>) -> Div {
        let layout = self.playback_toolbar_layout(window.viewport_size().width);
        let compact = layout.compact;
        let palette = self.palette;
        let (position, current_time, total_time) = self.timeline();
        // Reserve the wider label at both ends so the seek bar stays put as
        // the frame number gains digits or thousands separators.
        let digits = current_time.len().max(total_time.len());
        let label_width = (digits as f32 * 7.6 + 16.).ceil().max(54.);
        let toggle_time = |id, value: String, color, end: bool| {
            let label = if self.ui.time_display_frames {
                "controls.showTime"
            } else {
                "controls.showFrames"
            };
            command(
                tooltip(
                    button_feedback(
                        div()
                            .id(id)
                            .w(px(label_width))
                            .h(px(22.))
                            .flex_none()
                            .flex()
                            .items_center()
                            .when(end, |el| el.justify_end())
                            .px(px(8.))
                            .whitespace_nowrap()
                            .line_height(px(18.))
                            .rounded_full()
                            .text_size(px(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(color)
                            .child(value),
                        palette,
                    ),
                    self.ui.label(label),
                    palette,
                ),
                "toggleTime",
                Value::Null,
                self.ui.loaded,
                cx,
            )
        };
        let timeline = div()
            .flex()
            .items_center()
            .gap(px(if compact { 4. } else { 8. }))
            .child(toggle_time(
                "current-time",
                current_time,
                palette.text,
                false,
            ))
            .child(
                seek_slider(position, self.ui.duration, self.seek_growth, palette, cx)
                    .children(self.hovered_stretch(position))
                    .children(self.timeline_marks(position)),
            )
            .child(toggle_time("duration", total_time, palette.text, true));
        let play = self.play_button(layout.play, cx);
        let volume = VolumeRoom::new(layout.leading_room(window.viewport_size().width));
        let gap = px(layout.gap);
        let zone = || div().flex().items_center().gap(gap);
        let neighbours = self.volume_neighbours(cx).gap(gap).children(
            layout
                .controls_at(ControlPosition::Leading)
                .map(|control| {
                    self.native_toolbar_button(control, layout.button, volume, window, cx)
                })
                .collect::<Vec<_>>(),
        );
        let leading = zone().flex_1().min_w_0().child(neighbours);
        let icon = |control| self.native_toolbar_icon(control, layout.button, window, cx);
        let middle = zone()
            .flex_none()
            .children(
                layout
                    .controls_at(ControlPosition::BeforePlay)
                    .map(|control| {
                        if volume.covers_neighbours && self.volume_reveal() > 0. {
                            div().flex_none().size(px(layout.button)).into_any_element()
                        } else {
                            icon(control).into_any_element()
                        }
                    }),
            )
            .child(play)
            .children(layout.controls_at(ControlPosition::AfterPlay).map(icon));
        let tail = zone()
            .flex_1()
            .justify_end()
            .children(self.playback_control_buttons(layout.inline_plugin_count, cx))
            .children(
                layout
                    .controls_at(ControlPosition::Tail)
                    .filter(|control| *control != NativePlaybackControl::Fullscreen)
                    .map(icon),
            )
            .when(layout.has_overflow, |el| {
                let open = self.playback_overflow_open();
                let more = self
                    .live_icon(MORE, "more", layout.button, 22., open, cx)
                    .child(self.mark_spot(MORE));
                el.child(command(
                    if open {
                        more
                    } else {
                        tooltip(
                            more,
                            self.ui.label("controls.morePlaybackControls"),
                            palette,
                        )
                    },
                    "togglePlaybackPlugin",
                    Value::Null,
                    true,
                    cx,
                ))
            })
            // The corner is the easiest place to hit without looking.
            .children(
                layout
                    .controls_at(ControlPosition::Tail)
                    .filter(|control| *control == NativePlaybackControl::Fullscreen)
                    .map(icon),
            );
        let height = if compact { 86. } else { 102. };
        // Small windows keep most of their picture free.
        let shade = SHADE.min(f32::from(window.viewport_size().height) * 0.22);
        div()
            .absolute()
            .left_0()
            .right_0()
            // Sliding only ever moves it down, so the edge never shows a gap.
            .bottom(px(-slide))
            .h(px(height))
            .flex()
            .flex_col()
            .gap(px(6.))
            .px(px(if compact { 10. } else { 24. }))
            .pt(px(if compact { 4. } else { 8. }))
            .occlude()
            .child(soft_fade(palette.transport, height + shade, true).bottom_0())
            .child(timeline)
            .child(
                zone()
                    .h(px(layout.play))
                    .child(leading)
                    .child(middle)
                    .child(tail),
            )
    }

    fn play_button(&self, size: f32, cx: &Context<Self>) -> Stateful<Div> {
        let palette = self.palette;
        let (glyph, label) = if self.ui.playing {
            ("pause", "controls.pause")
        } else {
            ("play", "controls.play")
        };
        let glass = Rgba {
            a: 0.17,
            ..palette.text
        };
        let button = self.play_disc("togglePlayback", glyph, size, glass, palette.text, cx);
        command(
            tooltip_keys(
                button,
                self.ui.label(label),
                self.ui.shortcut_hint("togglePlayback"),
                palette,
            ),
            "togglePlayback",
            Value::Null,
            !self.picker_open || self.ui.loaded,
            cx,
        )
    }

    /// A quiet circle of glass. Its size makes it the main action, and the
    /// symbol takes the accent only under the pointer.
    pub(super) fn play_disc(
        &self,
        id: &'static str,
        glyph: &'static str,
        size: f32,
        glass: Rgba,
        ink: Rgba,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let feel = self.feel(id);
        let disc = size * (0.95 + 0.05 * feel.hover - 0.06 * feel.press);
        let lit = Rgba {
            a: (glass.a + 0.1).min(1.),
            ..mix(glass, ink, 0.08)
        };
        self.live_area(id, cx).size(px(size)).child(
            div()
                .size(px(disc))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(mix(glass, lit, feel.hover))
                .child(scaled_icon(
                    glyph,
                    mix(ink, self.palette.accent, feel.hover),
                    size * 0.52,
                    feel.scale() * self.swap_scale(),
                )),
        )
    }

    pub(super) fn live_icon(
        &self,
        id: &'static str,
        glyph: &'static str,
        size: f32,
        glyph_size: f32,
        active: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        self.live_button(id, size, active, cx).child(scaled_icon(
            glyph,
            self.palette.glyph(active),
            glyph_size,
            self.feel(id).scale(),
        ))
    }

    /// Show how far a click at the pointer would jump.
    fn hovered_stretch(&self, position: f64) -> Option<Div> {
        let target = self.hovered_time()?;
        let duration = self.ui.duration;
        if target <= position || duration <= 0. {
            return None;
        }
        let share = |at: f64| gpui::relative((at / duration).clamp(0., 1.) as f32);
        let height = self.palette.track + SEEK_GROWTH * self.seek_growth;
        Some(
            div()
                .absolute()
                .left(share(position))
                .w(share(target - position))
                .top(px((20. - height) / 2.))
                .h(px(height))
                .rounded_r(px(height / 2.))
                .bg(gpui::Rgba {
                    a: 0.32,
                    ..self.palette.text
                }),
        )
    }

    fn native_toolbar_icon(
        &self,
        control: NativePlaybackControl,
        size: f32,
        window: &Window,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let (label, glyph, active) = control.presentation(&self.ui, window.is_fullscreen());
        // Leaving fullscreen is not a mode that needs attention.
        let active = active && control != NativePlaybackControl::Fullscreen;
        let glyph_size = match control.position() {
            ControlPosition::BeforePlay | ControlPosition::AfterPlay => 26.,
            _ => 22.,
        };
        let element = self
            .live_icon(control.action(), glyph, size, glyph_size, active, cx)
            .child(self.mark_spot(control.action()));
        // An open menu explains itself.
        let element = if active {
            element
        } else {
            tooltip_keys(
                element,
                self.ui.label(label),
                self.ui.shortcut_hint(control.shortcut()),
                self.palette,
            )
        };
        if matches!(
            control,
            NativePlaybackControl::Fullscreen | NativePlaybackControl::PictureInPicture
        ) {
            let enabled = control.enabled(&self.ui, self.picker_open);
            command(element, "contextItem", json!(control.action()), enabled, cx)
        } else {
            command(
                element,
                control.action(),
                Value::Null,
                control.enabled(&self.ui, self.picker_open),
                cx,
            )
        }
    }

    fn native_toolbar_button(
        &self,
        control: NativePlaybackControl,
        size: f32,
        volume: VolumeRoom,
        window: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        match control {
            NativePlaybackControl::Volume => {
                self.volume_button(size, volume, cx).into_any_element()
            }
            NativePlaybackControl::Speed => {
                let palette = self.palette;
                let active = self.ui.panel == Some(MediaPanel::Speed);
                let button = self
                    .live_button(control.action(), size, active, cx)
                    .w_auto()
                    .min_w(px(size + 4.))
                    .px(px(6.))
                    .text_size(px(14.))
                    .child(self.ui.speed_label.clone())
                    .child(self.mark_spot(control.action()))
                    .text_color(palette.glyph(active || self.ui.speed != 1.))
                    .font_weight(FontWeight::SEMIBOLD);
                command(
                    if active {
                        button
                    } else {
                        tooltip(button, self.ui.label(control.label()), palette)
                    },
                    control.action(),
                    Value::Null,
                    true,
                    cx,
                )
                .into_any_element()
            }
            _ => self
                .native_toolbar_icon(control, size, window, cx)
                .into_any_element(),
        }
    }
}
