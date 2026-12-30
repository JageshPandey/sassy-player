//! The speaker button and the line that slides out beside it.
use std::time::Duration;

use gpui::{Context, Div, FontWeight, Stateful, div, prelude::*, px};
use gpui_ce_motion::MotionState;
use serde_json::Value;

use super::PlayerView;
use crate::player::{
    motion::sample_level,
    theme::{Palette, scaled_icon},
    widgets::{command, slider, tooltip_keys},
};

const LINE: f32 = 88.;
const SHORT_LINE: f32 = 56.;
const NUMBER: f32 = 34.;
const PADDING: f32 = 10.;
/// How long the pointer rests on the speaker before the line slides out.
const REST: Duration = Duration::from_millis(110);

#[derive(Default)]
pub(super) struct VolumeControl {
    hovered: bool,
    /// The pointer is on the speaker or on a button beside it.
    near: bool,
    since: Option<Duration>,
    open: bool,
    motion: MotionState,
    reveal: f32,
}

impl VolumeControl {
    pub(super) fn reset(&mut self) {
        self.hovered = false;
        self.near = false;
    }

    /// Whether the line should be out. Passing over the speaker does not open
    /// it, and it stays while the pointer goes on to a neighbour, so no button
    /// slips away from under the pointer.
    fn wants_open(&mut self, held: bool, now: Duration) -> bool {
        self.since = self
            .hovered
            .then(|| self.since.unwrap_or(now))
            .filter(|_| !self.open);
        let rested = self
            .since
            .is_some_and(|since| now.saturating_sub(since) >= REST);
        self.open = held || rested || (self.open && (self.hovered || self.near));
        self.open
    }

    /// The window has to look again although nothing moves yet.
    pub(super) fn waiting(&self) -> bool {
        self.since.is_some() && !self.open
    }

    /// Returns the animation of the line, so the window can ask for frames.
    pub(super) fn sample(
        &mut self,
        held: bool,
        now: Duration,
        reduced: bool,
    ) -> gpui_ce_motion::Frame {
        let open = self.wants_open(held, now);
        let frame = sample_level(&mut self.motion, open, now, reduced);
        self.reveal = frame.target().alpha().clamp(0., 1.);
        frame
    }
}

/// How far the line can slide out without moving the middle of the bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::player) struct VolumeRoom {
    line: f32,
    number: bool,
    /// In a very narrow window the line borrows the place of the next buttons.
    pub covers_neighbours: bool,
}

impl VolumeRoom {
    pub(in crate::player) fn new(room: f32) -> Self {
        let line = (room - PADDING * 2.).min(LINE);
        if line < SHORT_LINE {
            return Self {
                line: SHORT_LINE,
                number: false,
                covers_neighbours: true,
            };
        }
        Self {
            line,
            number: room >= LINE + PADDING * 2. + NUMBER,
            covers_neighbours: false,
        }
    }

    fn width(self) -> f32 {
        self.line + PADDING * 2. + if self.number { NUMBER } else { 0. }
    }
}

impl PlayerView {
    pub(super) fn effective_volume(&self) -> f64 {
        if self.ui.muted { 0. } else { self.ui.volume }
    }

    pub(super) fn volume_text(&self) -> String {
        format!("{:.0}", self.effective_volume() * 100.)
    }

    pub(super) fn volume_glyph(&self) -> &'static str {
        match self.effective_volume() {
            value if value <= 0. => "volumeMuted",
            value if value <= 1. / 3. => "volumeLow",
            value if value <= 2. / 3. => "volumeMedium",
            _ => "volumeHigh",
        }
    }

    pub(super) fn dragging_volume(&self) -> bool {
        self.slider_drag
            .as_ref()
            .is_some_and(|drag| drag.adjusts("volume"))
    }

    pub(in crate::player) fn volume_reveal(&self) -> f32 {
        self.volume_control.reveal
    }

    /// The buttons beside the speaker, which move with the line.
    pub(in crate::player) fn volume_neighbours(&self, cx: &Context<Self>) -> Stateful<Div> {
        div()
            .id("volume-neighbours")
            .flex()
            .flex_none()
            .items_center()
            .on_hover(cx.listener(|view, near, _, cx| {
                if view.volume_control.near != *near {
                    view.volume_control.near = *near;
                    cx.notify();
                }
            }))
    }

    /// Opens the line while the pointer is on the button or on the line.
    pub(super) fn volume_area(&self, cx: &Context<Self>) -> Stateful<Div> {
        div()
            .id("volume-hover")
            .flex()
            .flex_none()
            .items_center()
            .on_hover(cx.listener(|view, hovered, _, cx| {
                if view.volume_control.hovered != *hovered {
                    view.volume_control.hovered = *hovered;
                    cx.notify();
                }
            }))
            .on_scroll(cx.listener(Self::wheel))
    }

    pub(super) fn volume_line(
        &self,
        room: VolumeRoom,
        palette: Palette,
        cx: &Context<Self>,
    ) -> Option<Div> {
        let reveal = self.volume_reveal();
        (reveal > 0.).then(|| {
            div()
                .flex_none()
                .w(px(room.width() * reveal))
                .overflow_hidden()
                .opacity(reveal)
                .child(
                    div()
                        .w(px(room.width()))
                        .px(px(PADDING))
                        .flex()
                        .items_center()
                        .child(slider("volume", self.effective_volume(), 1., palette, cx))
                        .when(room.number, |line| {
                            line.child(
                                div()
                                    .flex_none()
                                    .w(px(NUMBER))
                                    .text_right()
                                    .text_size(px(12.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(palette.muted)
                                    .child(self.volume_text()),
                            )
                        }),
                )
        })
    }

    pub(in crate::player) fn volume_button(
        &self,
        size: f32,
        room: VolumeRoom,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let label = self.ui.label(if self.ui.muted {
            "controls.unmute"
        } else {
            "controls.mute"
        });
        let button = command(
            tooltip_keys(
                self.live_button("toggleMute", size, false, cx)
                    .child(scaled_icon(
                        self.volume_glyph(),
                        self.palette.text,
                        22.,
                        self.feel("toggleMute").scale(),
                    )),
                label,
                self.ui.shortcut_hint("toggleMute"),
                self.palette,
            ),
            "toggleMute",
            Value::Null,
            true,
            cx,
        );
        self.volume_area(cx)
            .h(px(size))
            .child(button)
            .children(self.volume_line(room, self.palette, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passing_the_speaker_keeps_the_line_in_and_a_neighbour_keeps_it_out() {
        let at = Duration::from_millis;
        let mut volume = VolumeControl {
            hovered: true,
            near: true,
            ..Default::default()
        };
        assert!(!volume.wants_open(false, at(0)));
        assert!(volume.waiting());
        volume.hovered = false;
        assert!(!volume.wants_open(false, at(300)));
        volume.hovered = true;
        assert!(!volume.wants_open(false, at(400)));
        assert!(volume.wants_open(false, at(520)));
        // On to the next button, which must stay where it is.
        volume.hovered = false;
        assert!(volume.wants_open(false, at(900)));
        volume.near = false;
        assert!(volume.wants_open(true, at(950)));
        assert!(!volume.wants_open(false, at(1000)));
        assert!(!volume.waiting());
    }

    #[test]
    fn the_volume_line_uses_only_the_free_space() {
        for room in (0..400).map(|room| room as f32) {
            let fitted = VolumeRoom::new(room);
            assert!(fitted.line >= SHORT_LINE);
            assert!(fitted.covers_neighbours || fitted.width() <= room, "{room}");
        }
        assert!(VolumeRoom::new(20.).covers_neighbours);
        assert!(VolumeRoom::new(200.).number);
    }
}
