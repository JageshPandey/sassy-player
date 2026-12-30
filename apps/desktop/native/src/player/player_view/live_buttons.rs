//! Buttons on the picture that react smoothly to the pointer. A plain hover
//! style switches at once, which looks hard next to moving video.
use std::{collections::HashMap, time::Duration};

use gpui::{Context, Div, MouseButton, Rgba, Stateful, Window, div, prelude::*, px};
use gpui_ce_motion::MotionState;

use super::PlayerView;
use crate::player::{motion::sample_level, style::focusable};

type ButtonId = &'static str;

/// How long the new symbol takes to settle after play or pause.
const SWAP: Duration = Duration::from_millis(220);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(in crate::player) struct Feel {
    pub hover: f32,
    pub press: f32,
}

impl Feel {
    /// Symbols grow a little under the pointer and give way when pressed.
    pub(in crate::player) fn scale(self) -> f32 {
        1. + 0.07 * self.hover - 0.13 * self.press
    }
}

#[derive(Default)]
struct Levels {
    hover: MotionState,
    press: MotionState,
    feel: Feel,
}

#[derive(Default)]
pub(super) struct LiveButtons {
    hovered: Option<ButtonId>,
    pressed: Option<ButtonId>,
    levels: HashMap<ButtonId, Levels>,
    playing: bool,
    swapped: Option<Duration>,
    swap: f32,
}

impl LiveButtons {
    pub(super) fn hover(&mut self, id: ButtonId, over: bool) {
        if over {
            self.hovered = Some(id);
        } else if self.hovered == Some(id) {
            self.hovered = None;
        }
    }

    /// Returns whether a button was held.
    pub(super) fn release(&mut self) -> bool {
        self.pressed.take().is_some()
    }

    /// Hidden buttons never hear that the pointer left.
    pub(super) fn leave(&mut self) {
        self.hovered = None;
        self.pressed = None;
    }

    /// Returns whether another frame is needed.
    pub(super) fn sample(&mut self, playing: bool, now: Duration, reduced: bool) -> bool {
        for id in [self.hovered, self.pressed].into_iter().flatten() {
            self.levels.entry(id).or_default();
        }
        let (hovered, pressed) = (self.hovered, self.pressed);
        let mut moving = false;
        self.levels.retain(|id, levels| {
            let (over, down) = (hovered == Some(*id), pressed == Some(*id));
            let hover = sample_level(&mut levels.hover, over, now, reduced);
            let press = sample_level(&mut levels.press, down, now, reduced);
            levels.feel = Feel {
                hover: hover.target().alpha().clamp(0., 1.),
                press: press.target().alpha().clamp(0., 1.),
            };
            let animating = hover.is_animating() || press.is_animating();
            moving |= animating;
            animating || over || down
        });
        if self.playing != playing {
            self.playing = playing;
            self.swapped = Some(now);
        }
        let share = self.swapped.filter(|_| !reduced).map_or(1., |start| {
            (now.saturating_sub(start).as_secs_f32() / SWAP.as_secs_f32()).min(1.)
        });
        if share >= 1. {
            self.swapped = None;
        }
        self.swap = 1. - (1. - share).powi(3);
        moving || self.swapped.is_some()
    }

    fn feel(&self, id: ButtonId) -> Feel {
        self.levels.get(id).map(|l| l.feel).unwrap_or_default()
    }
}

pub(in crate::player) fn mix(from: Rgba, to: Rgba, share: f32) -> Rgba {
    let blend = |a: f32, b: f32| a + (b - a) * share;
    Rgba {
        r: blend(from.r, to.r),
        g: blend(from.g, to.g),
        b: blend(from.b, to.b),
        a: blend(from.a, to.a),
    }
}

impl PlayerView {
    pub(in crate::player) fn feel(&self, id: ButtonId) -> Feel {
        self.live_buttons.feel(id)
    }

    /// Size of the play or pause symbol while it takes over from the other.
    pub(in crate::player) fn swap_scale(&self) -> f32 {
        0.62 + 0.38 * self.live_buttons.swap
    }

    /// Reports the pointer to the animation. The look is up to the caller.
    pub(in crate::player) fn live_area(&self, id: ButtonId, cx: &Context<Self>) -> Stateful<Div> {
        div()
            .id(id)
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .on_hover(cx.listener(move |view, over, _, cx| {
                view.live_buttons.hover(id, *over);
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, _, _, cx| {
                    view.live_buttons.pressed = Some(id);
                    cx.notify();
                }),
            )
    }

    /// A round button whose backing fades in under the pointer.
    pub(in crate::player) fn live_button(
        &self,
        id: ButtonId,
        size: f32,
        active: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let p = self.palette;
        let feel = self.feel(id);
        let rest = if active {
            p.accent_soft
        } else {
            Rgba { a: 0., ..p.hover }
        };
        let over = if active { p.accent_muted } else { p.hover };
        let fill = mix(mix(rest, over, feel.hover), p.pressed, feel.press);
        focusable(self.live_area(id, cx), p)
            .size(px(size))
            .rounded_full()
            .bg(fill)
    }

    pub(super) fn sample_live_buttons(
        &mut self,
        visible: bool,
        now: Duration,
        reduced: bool,
        window: &mut Window,
    ) -> bool {
        if !visible {
            self.live_buttons.leave();
        }
        let moving = self.live_buttons.sample(self.ui.playing, now, reduced);
        if moving && window.visibility().is_visible() {
            window.request_animation_frame();
        }
        moving
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(buttons: &mut LiveButtons, ms: u64) -> bool {
        buttons.sample(false, Duration::from_millis(ms), false)
    }

    #[test]
    fn moving_to_a_neighbour_fades_one_button_out_and_the_other_in() {
        let mut buttons = LiveButtons::default();
        buttons.hover("next", true);
        at(&mut buttons, 0);
        at(&mut buttons, 600);
        assert!(buttons.feel("next").hover > 0.98);
        // The new button may report first.
        buttons.hover("previous", true);
        buttons.hover("next", false);
        at(&mut buttons, 610);
        assert!(at(&mut buttons, 650));
        let (old, new) = (buttons.feel("next").hover, buttons.feel("previous").hover);
        assert!(old > 0. && old < 1. && new > 0. && new < 1.);
        buttons.leave();
        for ms in (660..2000).step_by(20) {
            at(&mut buttons, ms);
        }
        assert!(!at(&mut buttons, 2000));
        assert!(buttons.levels.is_empty());
    }

    #[test]
    fn the_play_symbol_settles_and_reduced_motion_skips_the_way_there() {
        let mut buttons = LiveButtons::default();
        let time = Duration::from_millis;
        assert!(buttons.sample(true, time(10), false));
        assert!(buttons.swap < 0.1);
        assert!(!buttons.sample(true, time(400), false));
        assert_eq!(buttons.swap, 1.);
        assert!(!buttons.sample(false, time(500), true));
        assert_eq!(buttons.swap, 1.);
    }
}
