//! The design system: shared sizes and the few controls every screen is built from.
//!
//! Colours come from [`Palette`], so every theme and the Theme Designer reach
//! all of them. Red (the accent) means one of two things: the main action, or
//! something that is on or playing. A selected choice is a filled neutral chip,
//! so it can never be mistaken for a button that does something.
use gpui::{
    Div, ElementId, IntoElement, Pixels, Rgba, SharedString, Stateful, StyleRefinement, div,
    prelude::*, px, transparent_black,
};

use super::theme::{Palette, icon, luminance};

/// Distances follow a grid of 4.
pub(super) mod space {
    pub const XS: f32 = 4.;
    pub const S: f32 = 8.;
    pub const M: f32 = 12.;
    pub const L: f32 = 16.;
    pub const XL: f32 = 24.;
}

/// Text sizes, from the smallest note to the title of a page.
pub(super) mod text {
    pub const TINY: f32 = 11.;
    pub const SMALL: f32 = 12.;
    pub const BODY: f32 = 13.;
    pub const ROW: f32 = 14.;
    pub const HEADING: f32 = 16.;
    pub const TITLE: f32 = 20.;
}

/// How long things take, in milliseconds.
pub(super) mod time {
    /// A switch that slides from one side to the other.
    pub const SWITCH: u64 = 180;
    /// A control that gives way under the pointer.
    pub const PRESS: u64 = 120;
}

/// Every button, chip and menu field has this height.
pub(super) const CONTROL: f32 = 32.;
/// Buttons that sit inside a text field or on a small tag.
pub(super) const INNER: f32 = 24.;
/// Symbol of a button without words.
pub(super) const GLYPH: f32 = 18.;
/// Symbol next to words.
pub(super) const GLYPH_TEXT: f32 = 16.;
/// The one strength of a control that cannot be used.
pub(super) const DISABLED: f32 = 0.4;
/// Lets the player tell a focused button from the picture.
pub(super) const BUTTON: &str = "PlayerButton";
/// A menu or dialog that keeps the keyboard until it is closed.
pub(super) const DIALOG: &str = "PlayerDialog";

/// Corners follow the radius of the theme.
impl Palette {
    /// Tags, keys and parts of a control.
    pub(super) fn round_small(self) -> Pixels {
        px((self.radius * 0.6).min(INNER / 2.))
    }
    /// Buttons, fields and rows of a list.
    pub(super) fn round(self) -> Pixels {
        px((self.radius * 0.8).min(CONTROL / 2.))
    }
    /// Cards and menus.
    pub(super) fn round_card(self) -> Pixels {
        px(self.radius * 1.2)
    }
    /// Panels and dialogs that float over the picture.
    pub(super) fn round_panel(self) -> Pixels {
        px(self.radius * 1.6)
    }

    pub(super) fn is_light(self) -> bool {
        luminance(self.surface) > 0.4
    }

    /// The frame of a window: its title bar and its menu at the side.
    pub(super) fn frame(self) -> Rgba {
        if self.is_light() {
            let shade = Rgba {
                a: 0.045,
                ..self.text
            };
            over(shade, self.surface)
        } else {
            self.surface
        }
    }

    /// The page that lies on the frame, a little closer to the eye.
    pub(super) fn sheet(self) -> Rgba {
        if self.is_light() {
            self.surface
        } else {
            let light = Rgba {
                a: 0.045,
                ..self.text
            };
            over(light, self.surface)
        }
    }

    /// A selected choice: the text colour as fill. It reads without any colour.
    pub(super) fn chosen(self) -> Rgba {
        self.selected.unwrap_or(Rgba {
            a: 0.92,
            ..self.text
        })
    }

    /// Text on a selected choice.
    pub(super) fn on_chosen(self) -> Rgba {
        let fill = over(self.chosen(), self.surface);
        let gap = |c: Rgba| {
            let (a, b) = (luminance(c) + 0.05, luminance(fill) + 0.05);
            a.max(b) / a.min(b)
        };
        let back = Rgba {
            a: 1.,
            ..self.surface
        };
        if gap(back) > gap(self.text) {
            back
        } else {
            self.text
        }
    }
}

/// The colour that is seen when `top` lies on `base`.
pub(super) fn over(top: Rgba, base: Rgba) -> Rgba {
    let blend = |a: f32, b: f32| a * top.a + b * (1. - top.a);
    Rgba {
        r: blend(top.r, base.r),
        g: blend(top.g, base.g),
        b: blend(top.b, base.b),
        a: 1.,
    }
}

/// The ring around the control the keyboard is on. It lies inside the edge, so
/// it never fills a control that has no background of its own.
pub(super) fn focus_ring(style: StyleRefinement, edge: Rgba) -> StyleRefinement {
    style.border_color(edge).shadow(vec![
        gpui::BoxShadow::new(px(0.), px(0.), edge.into())
            .spread_radius(px(2.))
            .inset(),
    ])
}

/// Reachable with Tab, with a visible ring. The pointer never shows the ring.
pub(super) fn focusable(el: Stateful<Div>, p: Palette) -> Stateful<Div> {
    focusable_edge(el, p.focus)
}

fn focusable_edge(el: Stateful<Div>, edge: Rgba) -> Stateful<Div> {
    el.tab_index(0)
        .key_context(BUTTON)
        .focus_visible(move |s| focus_ring(s, edge))
}

fn control(id: impl Into<ElementId>, p: Palette) -> Stateful<Div> {
    control_ringed(id, p, p.focus)
}

/// `edge` is the line of the focused control itself, inside the ring.
fn control_ringed(id: impl Into<ElementId>, p: Palette, edge: Rgba) -> Stateful<Div> {
    focusable_edge(
        div()
            .id(id)
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .h(px(CONTROL))
            .rounded(p.round())
            .border_1()
            .border_color(transparent_black())
            .whitespace_nowrap()
            .cursor_pointer(),
        edge,
    )
}

fn worded(id: impl Into<ElementId>, label: impl IntoElement, p: Palette) -> Stateful<Div> {
    with_words(control(id, p), label)
}

fn with_words(el: Stateful<Div>, label: impl IntoElement) -> Stateful<Div> {
    el.px(px(space::M))
        .gap(px(space::S))
        .text_size(px(text::BODY))
        .child(label)
}

/// The one main action of a view.
pub(super) fn primary(
    id: impl Into<ElementId>,
    label: impl IntoElement,
    p: Palette,
) -> Stateful<Div> {
    let shade = |amount: f32| {
        over(
            Rgba {
                a: amount,
                ..p.on_accent
            },
            p.accent,
        )
    };
    let (hover, pressed) = (shade(0.12), shade(0.24));
    // The ring has the colour of the button, so the edge stands out instead.
    with_words(control_ringed(id, p, p.text), label)
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .bg(p.accent)
        .text_color(p.on_accent)
        .hover(move |s| s.bg(hover))
        .active(move |s| s.bg(pressed))
}

/// The main action if `main`, any other action if not.
pub(super) fn action_button(
    id: impl Into<ElementId>,
    label: impl IntoElement,
    p: Palette,
    main: bool,
) -> Stateful<Div> {
    if main {
        primary(id, label, p)
    } else {
        secondary(id, label, p)
    }
}

/// Any other action.
pub(super) fn secondary(
    id: impl Into<ElementId>,
    label: impl IntoElement,
    p: Palette,
) -> Stateful<Div> {
    worded(id, label, p)
        .bg(p.control)
        .border_color(p.line)
        .text_color(p.text)
        .hover(move |s| s.bg(p.hover))
        .active(move |s| s.bg(p.pressed))
}

/// An action that should not draw attention.
pub(super) fn quiet(
    id: impl Into<ElementId>,
    label: impl IntoElement,
    p: Palette,
) -> Stateful<Div> {
    worded(id, label, p)
        .text_color(p.text)
        .hover(move |s| s.bg(p.hover))
        .active(move |s| s.bg(p.pressed))
}

/// A quiet button that is only a symbol. `on` is for something that is running
/// or open, for example a pinned folder.
pub(super) fn icon_button(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    p: Palette,
    on: bool,
) -> Stateful<Div> {
    icon_button_box(id, p, on).child(icon(name, p.glyph(on), GLYPH))
}

pub(super) fn icon_button_box(id: impl Into<ElementId>, p: Palette, on: bool) -> Stateful<Div> {
    control(id, p)
        .w(px(CONTROL))
        .map(|el| if on { el.bg(p.accent_soft) } else { el })
        .hover(move |s| s.bg(if on { p.accent_muted } else { p.hover }))
        .active(move |s| s.bg(p.pressed))
}

/// Hover and pressed state for special shapes, such as window buttons and tiles.
pub(super) fn button_feedback(el: Stateful<Div>, p: Palette) -> Stateful<Div> {
    el.hover(move |s| s.bg(p.hover))
        .active(move |s| s.bg(p.pressed))
}

/// A tile, a link or another special shape that can be pressed.
pub(super) fn press_area(el: Stateful<Div>, p: Palette) -> Stateful<Div> {
    focusable(button_feedback(el, p), p)
}

/// One choice of several. Selected, it is filled; it never uses the look of an action.
pub(super) fn chip(
    id: impl Into<ElementId>,
    label: impl IntoElement,
    p: Palette,
    selected: bool,
) -> Stateful<Div> {
    choose(
        worded(id, label, p)
            .rounded_full()
            .border_color(if selected {
                transparent_black().into()
            } else {
                p.line
            }),
        p,
        selected,
    )
}

/// The look of a choice, shared by chips and segments.
fn choose(el: Stateful<Div>, p: Palette, selected: bool) -> Stateful<Div> {
    if !selected {
        return el
            .text_color(p.text)
            .hover(move |s| s.bg(p.hover))
            .active(move |s| s.bg(p.pressed));
    }
    let fill = p.chosen();
    let tint = |a: f32| over(Rgba { a, ..p.surface }, over(fill, p.surface));
    let (hover, pressed) = (tint(0.1), tint(0.2));
    el.bg(fill)
        .text_color(p.on_chosen())
        .aria_selected(true)
        .hover(move |s| s.bg(hover))
        .active(move |s| s.bg(pressed))
}

/// Choices that belong together share one rounded track.
pub(super) fn segments(p: Palette) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(2.))
        .p(px(2.))
        .rounded(p.round())
        .bg(p.control)
}

/// One part of such a track. The track has the height of a button.
pub(super) fn segment(
    id: impl Into<ElementId>,
    label: impl IntoElement,
    p: Palette,
    selected: bool,
) -> Stateful<Div> {
    choose(
        control(id, p)
            .h(px(CONTROL - 4.))
            .min_w(px(CONTROL))
            .px(px(space::S))
            .rounded(p.round_small())
            .text_size(px(text::BODY))
            .child(label),
        p,
        selected,
    )
}

/// A row that can be pressed, in a menu or a list.
pub(super) fn row(id: impl Into<ElementId>, p: Palette, active: bool) -> Stateful<Div> {
    focusable(
        div()
            .id(id)
            .flex()
            .items_center()
            .gap(px(space::S))
            .min_w_0()
            .min_h(px(CONTROL))
            .px(px(space::M))
            .py(px(space::XS))
            .rounded(p.round())
            .border_1()
            .border_color(transparent_black())
            .map(|el| {
                if active {
                    el.bg(p.selected_control())
                } else {
                    el
                }
            })
            .hover(move |s| s.bg(if active { p.pressed } else { p.hover }))
            .active(move |s| s.bg(p.pressed)),
        p,
    )
}

/// An engraved line: a dark edge with a light one below it. The theme's line
/// colour is one of the two, so the Theme Designer reaches it.
pub(super) fn groove(p: Palette) -> Div {
    let (upper, lower) = if p.is_light() {
        (p.line, gpui::rgba(0xffffffcc))
    } else {
        (gpui::rgba(0x00000073), p.line)
    };
    div()
        .flex()
        .flex_col()
        .flex_none()
        .h(px(2.))
        .child(div().h(px(1.)).bg(upper))
        .child(div().h(px(1.)).bg(lower))
}

/// The line between rows. It keeps the same distance on both sides.
pub(super) fn divider(p: Palette) -> Div {
    groove(p).mx(px(space::L))
}

/// The line between groups of a menu.
pub(super) fn menu_divider(p: Palette) -> Div {
    groove(p).mx(px(space::S)).my(px(space::XS))
}

/// Engraves the upper edge of a footer or a lower section.
pub(super) fn rule_top<E: Styled + ParentElement>(el: E, p: Palette) -> E {
    el.relative()
        .child(groove(p).absolute().top_0().left_0().right_0())
}

/// Engraves the lower edge of a header.
pub(super) fn rule_bottom<E: Styled + ParentElement>(el: E, p: Palette) -> E {
    el.relative()
        .child(groove(p).absolute().bottom_0().left_0().right_0())
}

/// A raised group of settings: a soft fill, a thin edge and light from above.
pub(super) fn raised(el: Div, p: Palette) -> Div {
    let glow = gpui::rgba(if p.is_light() { 0xffffffe6 } else { 0xffffff0d });
    el.rounded(p.round_card())
        .bg(over(p.card, p.sheet()))
        .border_1()
        .border_color(Rgba {
            a: p.line.a * 0.8,
            ..p.line
        })
        .shadow(vec![
            gpui::BoxShadow::new(px(0.), px(1.), glow.into()).inset(),
        ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::rgba;
    use std::collections::HashMap;

    fn contrast(a: Rgba, b: Rgba) -> f32 {
        let (a, b) = (luminance(a) + 0.05, luminance(b) + 0.05);
        a.max(b) / a.min(b)
    }

    fn theme(values: &[(&str, &str)]) -> Palette {
        let map: HashMap<String, String> = values
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        Palette::new(Some(&map), 0.6, 0.9)
    }

    #[test]
    fn chosen_and_main_action_look_different_and_stay_readable() {
        let themes = [
            Palette::new(None, 0.6, 0.9),
            theme(&[
                ("--surface", "#f7f8fc"),
                ("--text", "#14161d"),
                ("--accent", "#d91f2a"),
            ]),
            theme(&[
                ("--surface", "#101830"),
                ("--accent", "#ffd54a"),
                ("--selected", "#ffd54a40"),
            ]),
        ];
        for p in themes {
            let chosen = over(p.chosen(), p.surface);
            assert!(contrast(p.on_chosen(), chosen) > 4.5);
            assert!(contrast(p.on_accent, p.accent) > 3.);
            assert_ne!(chosen, p.accent);
            // The page stands out from the frame, and its text stays readable.
            let group = over(p.card, p.sheet());
            assert_ne!(p.sheet(), p.frame());
            assert_ne!(group, p.sheet());
            for ground in [p.frame(), p.sheet(), group] {
                assert!(contrast(p.text, ground) > 4.5);
            }
        }
    }

    #[test]
    fn corners_grow_with_the_theme_but_never_past_half_the_height() {
        let mut p = Palette::new(None, 0.6, 0.9);
        assert_eq!(p.round(), px(8.));
        p.radius = 40.;
        assert_eq!(p.round(), px(CONTROL / 2.));
        assert_eq!(p.round_small(), px(INNER / 2.));
        p.radius = 0.;
        assert_eq!(p.round_panel(), px(0.));
    }

    #[test]
    fn a_layer_on_a_solid_colour_is_solid() {
        let mixed = over(rgba(0xffffff80), rgba(0x000000ff));
        assert_eq!(mixed.a, 1.);
        assert!((mixed.r - 0.5).abs() < 0.01);
    }
}
