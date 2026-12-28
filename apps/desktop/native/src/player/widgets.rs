use std::{cell::Cell, rc::Rc};

use gpui::{
    Bounds, Context, Div, ElementId, IntoElement, MouseButton, MouseDownEvent, Pixels, Render,
    Rgba, SharedString, Stateful, Window, canvas, div, prelude::*, px, relative, transparent_black,
};
use sassy_core::PlaybackCommand;
use serde_json::Value;

use super::{
    player_view::{PlayerView, mix},
    theme::{Palette, icon},
};

pub(super) fn chrome_fill(panel: Div, color: gpui::Rgba, window: &Window) -> Div {
    // On 1x displays the quad edge covers only one sample. Use the
    // rounded shadow shader as the fill, not a second translucent layer.
    if window.scale_factor() == 1.0 {
        return panel.shadow(vec![
            gpui::BoxShadow::new(px(0.), px(0.), color.into()).blur_radius(px(0.72)),
        ]);
    }
    panel.bg(color)
}

pub(super) fn download_progress(
    progress: &super::updates::DownloadProgress,
    palette: Palette,
) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .w_full()
        .child(
            div()
                .w_full()
                .h(px(5.))
                .rounded_full()
                .bg(palette.line)
                .child(
                    div()
                        .h_full()
                        .rounded_full()
                        .bg(palette.accent)
                        .w(relative(progress.fraction())),
                ),
        )
        .child(
            div()
                .text_sm()
                .text_color(palette.text)
                .child(progress.details()),
        )
}

pub(super) fn item_id(category: &str, id: &str) -> SharedString {
    format!("{category}:{id}").into()
}

pub(super) fn tooltip(
    element: Stateful<Div>,
    label: impl Into<SharedString>,
    palette: Palette,
) -> Stateful<Div> {
    let label = label.into();
    element.tooltip(move |window, cx| {
        let below = window.viewport_size().height - window.mouse_position().y;
        cx.new(|_| Tooltip {
            label: label.clone(),
            palette,
            lifted: below < px(TOOLTIP_LIFT),
        })
        .into()
    })
}

/// Room for the buttons of the player bar under a tooltip.
const TOOLTIP_LIFT: f32 = 58.;

struct Tooltip {
    label: SharedString,
    palette: Palette,
    /// At the lower edge there is no room below the pointer. Without empty
    /// space under it, the text would cover the button it explains.
    lifted: bool,
}

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let text = div()
            .max_w(px(470.))
            .rounded(px(7.))
            .bg(self.palette.tooltip)
            .border(px(self.palette.border))
            .border_color(self.palette.line)
            .shadow(self.palette.elevation())
            .px_2()
            .py_1()
            .text_color(self.palette.text)
            .text_size(px(12.))
            .child(self.label.clone());
        div()
            .when(self.lifted, |el| el.pb(px(TOOLTIP_LIFT)))
            .child(text)
    }
}

pub(super) fn command(
    el: Stateful<Div>,
    kind: &'static str,
    value: Value,
    enabled: bool,
    cx: &Context<PlayerView>,
) -> Stateful<Div> {
    if enabled {
        el.cursor_pointer()
            .on_click(cx.listener(move |this, _, window, cx| {
                this.send_in_window(kind, value.clone(), window, cx);
            }))
    } else {
        disabled(el)
    }
}

/// Keep layout and identity, but discard all pointer/keyboard handlers and
/// interactive styles. Attach an optional explanation after disabling the button.
pub(super) fn disabled(mut el: Stateful<Div>) -> Stateful<Div> {
    let state = el.interactivity();
    let old = std::mem::take(state);
    state.element_id = old.element_id;
    state.base_style = old.base_style;
    el.opacity(0.38).cursor_default()
}

pub(super) fn status_line(
    p: Palette,
    label: impl Into<SharedString>,
    detail: impl Into<SharedString>,
    warning: bool,
) -> Div {
    div()
        .w_full()
        .min_w_0()
        .flex_none()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_1()
        .rounded(px(7.))
        .px_2()
        .py_1()
        .bg(p.control)
        .text_size(px(12.))
        .line_height(px(18.))
        .child(div().text_color(p.muted).child(label.into()))
        .child(
            div()
                .min_w_0()
                .text_color(if warning { p.warning } else { p.text })
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child(detail.into()),
        )
}

pub(super) fn icon_button(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    palette: Palette,
    active: bool,
) -> Stateful<Div> {
    icon_button_box(id, palette, active).child(icon(name, palette.glyph(active), 18.))
}

pub(super) fn icon_button_box(
    id: impl Into<ElementId>,
    palette: Palette,
    active: bool,
) -> Stateful<Div> {
    button_feedback(
        div()
            .id(id)
            .flex_none()
            .w(px(36.))
            .h(px(34.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(palette.radius))
            .border(px(palette.border))
            .border_color(transparent_black())
            .when(active, |el| el.bg(palette.accent_muted)),
        palette,
    )
}

pub(super) fn button_feedback(el: Stateful<Div>, palette: Palette) -> Stateful<Div> {
    el.hover(move |style| style.bg(palette.hover))
        .active(move |style| style.bg(palette.pressed))
}

pub(super) fn text_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    palette: Palette,
    active: bool,
) -> Stateful<Div> {
    text_button_content(id, label.into(), palette, active)
}

pub(super) fn text_button_content(
    id: impl Into<ElementId>,
    label: impl IntoElement,
    palette: Palette,
    active: bool,
) -> Stateful<Div> {
    button_feedback(
        div()
            .id(id)
            .flex_none()
            .min_h(px(32.))
            .px_3()
            .py_1()
            .rounded(px(palette.radius.min(9.)))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(13.))
            .text_color(if active { palette.accent } else { palette.text })
            .bg(if active {
                palette.selected_control()
            } else {
                palette.control
            })
            .border(px(palette.border))
            .border_color(if active {
                palette.accent_border
            } else {
                palette.line
            })
            .child(label),
        palette,
    )
}

pub(super) fn row(id: impl Into<ElementId>, palette: Palette, active: bool) -> Stateful<Div> {
    button_feedback(
        div()
            .id(id)
            .flex()
            .items_center()
            .gap_2()
            .min_w_0()
            .min_h(px(32.))
            .px_3()
            .py_1()
            .rounded(px(palette.radius))
            .when(active, |el| {
                el.bg(palette.accent_soft).text_color(palette.accent)
            }),
        palette,
    )
}

/// How much thicker the timeline gets under the pointer.
pub(super) const SEEK_GROWTH: f32 = 3.;

pub(super) fn slider(
    kind: &'static str,
    value: f64,
    max: f64,
    palette: Palette,
    cx: &Context<PlayerView>,
) -> Stateful<Div> {
    slider_with(kind, value, max, None, palette, cx)
}

/// The timeline of the player bar. `growth` runs from 0 to 1 while the pointer
/// arrives, so the line swells instead of jumping.
pub(super) fn seek_slider(
    value: f64,
    max: f64,
    growth: f32,
    palette: Palette,
    cx: &Context<PlayerView>,
) -> Stateful<Div> {
    slider_with("seek", value, max, Some(growth), palette, cx).on_hover(cx.listener(
        |view, over, _, cx| {
            view.seek_hovered = *over;
            cx.notify();
        },
    ))
}

fn slider_with(
    kind: &'static str,
    value: f64,
    max: f64,
    growth: Option<f32>,
    palette: Palette,
    cx: &Context<PlayerView>,
) -> Stateful<Div> {
    let ratio = if max > 0. {
        (value / max).clamp(0., 1.) as f32
    } else {
        0.
    };
    // The knob grows out of the line together with it.
    let knob = palette.knob * growth.map_or(1., |growth| 0.35 + 0.65 * growth);
    let bounds: Rc<Cell<Bounds<Pixels>>> = Rc::default();
    let measured = bounds.clone();
    let el = div()
        .id(kind)
        .group(kind)
        .relative()
        .min_w(px(20.))
        .h(px(20.))
        .flex_1()
        .flex()
        .items_center()
        .child(
            div()
                .relative()
                .w_full()
                .h(px(palette.track + SEEK_GROWTH * growth.unwrap_or(0.)))
                .rounded_full()
                .bg(Rgba {
                    a: 0.3,
                    ..palette.text
                })
                .when(growth.is_none(), |track| {
                    track.group_hover(kind, move |track| track.h(px(palette.track + 3.)))
                })
                .flex()
                .items_center()
                .child(
                    div()
                        .w(relative(ratio))
                        .h_full()
                        .rounded_full()
                        // Calm on the picture. The accent answers the pointer.
                        .bg(match growth {
                            Some(growth) => mix(palette.text, palette.progress, growth),
                            None if kind == "volume" => palette.text,
                            None => palette.progress,
                        })
                        .when(kind == "volume", |fill| {
                            fill.group_hover(kind, move |fill| fill.bg(palette.volume))
                        }),
                )
                .when(max > 0., |el| {
                    el.child(
                        div()
                            .absolute()
                            .left(relative(ratio))
                            .ml(px(-knob / 2.))
                            .size(px(knob))
                            .rounded_full()
                            .bg(palette.thumb)
                            .shadow(vec![
                                gpui::BoxShadow::new(px(0.), px(1.), gpui::hsla(0., 0., 0., 0.35))
                                    .blur_radius(px(4.)),
                            ])
                            // The line is enough until the pointer arrives.
                            .map(|knob| match growth {
                                Some(growth) => knob.opacity(growth),
                                None if kind == "seek" => {
                                    knob.opacity(0.).group_hover(kind, |knob| knob.opacity(1.))
                                }
                                None => knob,
                            }),
                    )
                }),
        )
        .child(
            canvas(move |rect, _, _| measured.set(rect), |_, _, _, _| {})
                .absolute()
                .inset_0()
                .size_full(),
        );
    if max <= 0. {
        return el;
    }
    let el = if kind == "seek" {
        let track = bounds.clone();
        el.on_mouse_move(
            cx.listener(move |view, event: &gpui::MouseMoveEvent, _, cx| {
                view.preview_timeline(track.get(), event.position.x, cx);
            }),
        )
    } else {
        el
    };
    el.cursor_pointer().on_mouse_down(
        MouseButton::Left,
        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
            this.slider_drag = Some(SliderDrag {
                kind,
                max,
                bounds: bounds.get(),
                last: None,
            });
            this.move_slider(event.position.x, cx);
            cx.stop_propagation();
        }),
    )
}

// Capture the original track until release. Crossing a neighboring slider must
// never start another adjustment, and dragging outside clamps to the endpoint.
pub(super) struct SliderDrag {
    kind: &'static str,
    max: f64,
    bounds: Bounds<Pixels>,
    last: Option<f64>,
}

impl SliderDrag {
    pub(super) fn adjusts(&self, kind: &str) -> bool {
        self.kind == kind
    }
}

impl PlayerView {
    pub(super) fn move_slider(&mut self, x: Pixels, cx: &mut Context<Self>) {
        let Some(drag) = &mut self.slider_drag else {
            return;
        };
        let mut value = slider_value(x, drag.bounds, drag.max);
        if drag.kind == "volume" {
            value = (value * 100.).round() / 100.;
        }
        if drag.last == Some(value) {
            return;
        }
        drag.last = Some(value);
        if matches!(drag.kind, "live-in" | "live-out") {
            let kind = drag.kind;
            self.scrub_live(kind, value, cx);
        } else if drag.kind == "export-split" {
            self.split_export(value, cx);
        } else if drag.kind == "export-scrub" {
            self.scrub_export(value, cx);
        } else if drag.kind == "seek" {
            let track = drag.bounds;
            self.seek_preview = Some(value);
            self.preview_timeline(track, x, cx);
            cx.notify();
        } else {
            let kind = drag.kind;
            self.send(kind, Value::from(value), cx);
        }
    }

    pub(super) fn release_slider(&mut self, x: Pixels, cx: &mut Context<Self>) {
        self.move_slider(x, cx);
        self.slider_drag = None;
        if let Some(target) = self.seek_preview.take() {
            self.playback(PlaybackCommand::SeekTo(target), cx);
        }
    }
}

fn slider_value(x: Pixels, bounds: Bounds<Pixels>, max: f64) -> f64 {
    let width = f64::from(bounds.size.width);
    if width > 0. {
        (f64::from(x - bounds.origin.x) / width).clamp(0., 1.) * max
    } else {
        0.
    }
}

pub(super) fn heading(label: impl IntoElement, palette: Palette) -> impl IntoElement {
    div()
        .text_size(px(15.))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(palette.text)
        .child(label)
}

/// A quiet name above a group of rows.
pub(super) fn section_label(label: impl IntoElement, palette: Palette) -> Div {
    div()
        .text_size(px(12.))
        .line_height(px(18.))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(palette.muted)
        .child(label)
}

/// One choice of a menu. The check mark says which one is on, so the row does
/// not need a coloured background.
pub(super) fn choice_row(
    id: impl Into<ElementId>,
    palette: Palette,
    active: bool,
    content: impl IntoElement,
) -> Stateful<Div> {
    row(id, palette, false)
        .min_h(px(34.))
        .px_2()
        .rounded(px(palette.radius.min(8.)))
        .text_size(px(13.5))
        .text_color(if active { palette.text } else { palette.muted })
        .when(active, |row| row.font_weight(gpui::FontWeight::SEMIBOLD))
        .child(div().flex_none().size(px(16.)).when(active, |mark| {
            mark.child(icon("check", palette.accent, 16.))
        }))
        .child(div().flex_1().min_w_0().child(content))
}

/// Buttons that belong together share one rounded track.
pub(super) fn segments(palette: Palette) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(2.))
        .p(px(2.))
        .rounded(px(palette.radius.min(9.)))
        .bg(palette.control)
}

pub(super) fn segment(
    id: impl Into<ElementId>,
    label: impl IntoElement,
    palette: Palette,
    active: bool,
) -> Stateful<Div> {
    button_feedback(
        div()
            .id(id)
            .flex()
            .items_center()
            .justify_center()
            .h(px(26.))
            .min_w(px(30.))
            .px(px(10.))
            .rounded(px(palette.radius.min(7.)))
            .text_size(px(12.5))
            .font_weight(gpui::FontWeight::MEDIUM)
            .text_color(if active { palette.accent } else { palette.text })
            .when(active, |el| el.bg(palette.accent_soft))
            .child(label),
        palette,
    )
}

/// The value between the two buttons of a stepper.
pub(super) fn step_value(value: impl IntoElement, width: f32, palette: Palette) -> Div {
    div()
        .flex_none()
        .w(px(width))
        .text_center()
        .text_size(px(12.5))
        .text_color(palette.text)
        .child(value)
}

/// Name at the left, control at the right.
pub(super) fn setting_line(label: impl IntoElement, control: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .gap_3()
        .min_h(px(36.))
        .child(div().flex_1().min_w_0().text_size(px(13.5)).child(label))
        .child(control)
}

/// Title of a page with room for its buttons at the right.
pub(super) fn page_header(title: impl IntoElement, palette: Palette) -> Div {
    div()
        .flex()
        .flex_none()
        .flex_wrap()
        .items_center()
        .gap_2()
        .min_h(px(34.))
        .child(
            div()
                .flex_1()
                .min_w(px(120.))
                .text_size(px(21.))
                .line_height(px(28.))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(palette.text)
                .child(title),
        )
}

/// Rows in one card, separated by fine lines that start below the text.
pub(super) fn row_group(rows: Vec<gpui::AnyElement>, palette: Palette) -> Div {
    let last = rows.len().saturating_sub(1);
    let mut group = div()
        .flex()
        .flex_col()
        .w_full()
        .overflow_hidden()
        .rounded(px(palette.radius + 2.))
        .bg(palette.card)
        .border_1()
        .border_color(palette.line);
    for (index, row) in rows.into_iter().enumerate() {
        group = group.child(row);
        if index < last {
            group = group.child(div().flex_none().h(px(1.)).ml(px(16.)).bg(palette.line));
        }
    }
    group
}

pub(super) fn card(palette: Palette) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_3()
        .rounded(px(palette.radius + 2.))
        .p_4()
        .bg(palette.card)
        .border_1()
        .border_color(palette.line)
}

#[test]
fn dragged_slider_keeps_original_range_and_clamps_to_track() {
    let track = Bounds::new(gpui::point(px(25.), px(30.)), gpui::size(px(200.), px(18.)));
    assert_eq!(slider_value(px(-3.), track, 60.), 0.);
    assert_eq!(slider_value(px(125.), track, 60.), 30.);
    assert_eq!(slider_value(px(226.), track, 60.), 60.);
}
