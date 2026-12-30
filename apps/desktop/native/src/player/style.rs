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
    /// Rows of a list and small tiles.
    pub(super) fn round(self) -> Pixels {
        px(self.radius.min(CONTROL / 2.))
    }
    /// Buttons, chips and fields. With the usual radius they are capsules.
    pub(super) fn round_button(self) -> Pixels {
        px((self.radius * 1.8).min(CONTROL / 2.))
    }
    /// A held button tightens its corners, so it feels soft under the pointer.
    pub(super) fn round_pressed(self) -> Pixels {
        px((self.radius * 0.9).min(CONTROL / 2.))
    }
    /// Cards and menus. A menu keeps the same gap around the corner of its rows.
    pub(super) fn round_card(self) -> Pixels {
        px(self.radius * 1.6)
    }
    /// Panels and dialogs that float over the picture.
    pub(super) fn round_panel(self) -> Pixels {
        px(self.radius * 2.)
    }

    /// The edge of something that floats: it catches a little light, no more.
    /// Surfaces that lie on a page have no edge at all, their tone is enough.
    pub(super) fn rim(self) -> Rgba {
        Rgba {
            a: self.line.a * 0.55,
            ..self.line
        }
    }

    /// The fill of a group on a page.
    pub(super) fn group(self) -> Rgba {
        over(self.card, self.sheet())
    }

    pub(super) fn is_light(self) -> bool {
        luminance(self.surface) > 0.4
    }

    /// The frame of a window: its title bar and its menu at the side.
    pub(super) fn frame(self) -> Rgba {
        if self.is_light() {
            self.shaded(0.06)
        } else {
            self.surface
        }
    }

    /// The page that lies on the frame, a little closer to the eye.
    pub(super) fn sheet(self) -> Rgba {
        // On a light page the white groups need a little shade behind them.
        self.shaded(if self.is_light() { 0.025 } else { 0.045 })
    }

    fn shaded(self, amount: f32) -> Rgba {
        over(
            Rgba {
                a: amount,
                ..self.text
            },
            self.surface,
        )
    }

    /// The chosen part of a track: a soft raised thumb.
    fn thumb_fill(self) -> Rgba {
        self.selected.unwrap_or(if self.is_light() {
            gpui::rgba(0xffffffff)
        } else {
            Rgba {
                a: 0.18,
                ..self.text
            }
        })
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
            .rounded(p.round_button())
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
    el.px(px(space::L - 2.))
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
        .active(move |s| s.bg(pressed).rounded(p.round_pressed()))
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

/// Any other action: a soft tone without an outline.
pub(super) fn secondary(
    id: impl Into<ElementId>,
    label: impl IntoElement,
    p: Palette,
) -> Stateful<Div> {
    worded(id, label, p)
        .bg(p.control)
        .text_color(p.text)
        .hover(move |s| s.bg(p.hover))
        .active(move |s| s.bg(p.pressed).rounded(p.round_pressed()))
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
        .active(move |s| s.bg(p.pressed).rounded(p.round_pressed()))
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
        .active(move |s| s.bg(p.pressed).rounded(p.round_pressed()))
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
    choose(worded(id, label, p).bg(p.control), p, selected)
}

/// The look of a choice.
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
        .rounded(p.round_button())
        .bg(p.control)
}

/// One part of such a track. The track has the height of a button.
pub(super) fn segment(
    id: impl Into<ElementId>,
    label: impl IntoElement,
    p: Palette,
    selected: bool,
) -> Stateful<Div> {
    let part = control(id, p)
        .h(px(CONTROL - 4.))
        .min_w(px(CONTROL))
        .px(px(space::M))
        .rounded(p.round_button())
        .text_size(px(text::BODY))
        .child(label);
    if !selected {
        return part
            .text_color(p.muted)
            .hover(move |s| s.bg(p.control).text_color(p.text));
    }
    let shade = Rgba {
        a: 0.14,
        ..gpui::rgba(0x000000ff)
    };
    part.bg(p.thumb_fill())
        .text_color(if p.selected.is_some() {
            p.on_chosen()
        } else {
            p.text
        })
        .aria_selected(true)
        .shadow(vec![
            gpui::BoxShadow::new(px(0.), px(1.), shade.into()).blur_radius(px(3.)),
        ])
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
            // Weaker than a chosen row, so the two never look alike.
            .hover(move |s| s.bg(if active { p.pressed } else { p.control }))
            .active(move |s| s.bg(p.pressed)),
        p,
    )
}

/// A quiet line for the few places where space alone does not separate enough.
pub(super) fn hairline(p: Palette) -> Div {
    div().flex_none().h(px(1.)).bg(p.rim())
}

/// The line between groups of a menu.
pub(super) fn menu_divider(p: Palette) -> Div {
    hairline(p).mx(px(space::M)).my(px(space::XS + 1.))
}

/// Marks the upper edge of a footer or a lower section.
pub(super) fn rule_top<E: Styled + ParentElement>(el: E, p: Palette) -> E {
    el.relative()
        .child(hairline(p).absolute().top_0().left_0().right_0())
}

/// Marks the lower edge of a header.
pub(super) fn rule_bottom<E: Styled + ParentElement>(el: E, p: Palette) -> E {
    el.relative()
        .child(hairline(p).absolute().bottom_0().left_0().right_0())
}

/// A group on a page. Its tone sets it apart, without a line around it.
pub(super) fn raised(el: Div, p: Palette) -> Div {
    el.rounded(p.round_card()).bg(p.group())
}

/// The space between two rows of a group. It takes the place of a line.
const SEAM: f32 = 2.;

/// Rows that belong together: soft tiles close to each other. Only the outer
/// corners of the group are wide.
pub(super) fn tiles(rows: Vec<gpui::AnyElement>, p: Palette) -> Div {
    let last = rows.len().saturating_sub(1);
    let (outer, inner) = (p.round_card(), px((p.radius * 0.5).min(6.)));
    div()
        .flex()
        .flex_col()
        .w_full()
        .gap(px(SEAM))
        .children(rows.into_iter().enumerate().map(|(index, row)| {
            div()
                .w_full()
                .flex_none()
                .overflow_hidden()
                .bg(p.group())
                .rounded_t(if index == 0 { outer } else { inner })
                .rounded_b(if index == last { outer } else { inner })
                .child(row)
        }))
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
            let group = p.group();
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
        assert_eq!(p.round(), px(10.));
        assert_eq!(p.round_button(), px(CONTROL / 2.));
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
