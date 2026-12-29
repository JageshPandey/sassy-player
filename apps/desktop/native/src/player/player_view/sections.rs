//! Marked sections: the answers to their keys, the list in the Loop panel and
//! their place on the timeline.
use gpui::{Context, Div, Rgba, SharedString, div, prelude::*, px, relative};
use serde_json::{Value, json};

use super::PlayerView;
use crate::player::{
    controller::sections::section_at,
    panels::exact_time,
    settings::shortcuts::{caps, key_cap},
    widgets::{
        command, icon_button, row, section_label, setting_line, step_value, text_button, tooltip,
    },
};

/// Steps of the fine adjustment.
const STEP: f64 = 0.1;

impl PlayerView {
    fn key_for(&self, action: &str) -> Option<String> {
        self.ui
            .shortcut_bindings
            .get(action)
            .map(|chord| caps(chord).join("+"))
    }

    /// Texts name the keys the viewer really has. Without a key, the hint of
    /// that action is left out.
    fn with_key(&self, text: &str, action: &str) -> Option<String> {
        Some(self.ui.label(text).replace("{key}", &self.key_for(action)?))
    }

    /// Every key says what happened and what the next key can be.
    pub(super) fn section_key(&mut self, kind: &'static str, cx: &mut Context<Self>) {
        if !self.ui.loaded {
            return;
        }
        let before = (self.ui.sections.clone(), self.ui.section_start);
        self.send(kind, Value::Null, cx);
        let ui = &self.ui;
        let list = &ui.sections;
        let count = list.len();
        let text = |key: &str| ui.label(key).to_string();
        let counted = |key: &str| text(key).replace("{count}", &count.to_string());
        let (head, next) = match kind {
            "loopStart" => (
                format!(
                    "{}  {}",
                    text("loop.sections.started"),
                    exact_time(ui.section_start.unwrap_or(ui.position))
                ),
                self.with_key("loop.sections.thenEnd", "loopEnd"),
            ),
            "loopEnd" if before.0 != *list => {
                // A neighbour that was cut is new to the list as well.
                let new = list
                    .iter()
                    .position(|s| Some(s.start) == before.1)
                    .or_else(|| list.iter().position(|s| !before.0.contains(s)));
                let head = new.map_or_else(String::new, |i| {
                    text("loop.sections.added")
                        .replace("{number}", &(i + 1).to_string())
                        .replace("{start}", &exact_time(list[i].start))
                        .replace("{end}", &exact_time(list[i].end))
                });
                let next = if !ui.section_loop {
                    self.with_key("loop.sections.thenPlay", "toggleSections")
                } else if count == 1 {
                    Some(text("loop.sections.repeats"))
                } else {
                    Some(counted("loop.sections.repeatAll"))
                };
                (head, next)
            }
            "loopEnd" => (text("loop.sections.tooShort"), None),
            "clearLoop" => (
                text("loop.sections.cleared"),
                (!before.0.is_empty())
                    .then(|| self.with_key("loop.sections.thenUndo", "undoSection"))
                    .flatten(),
            ),
            "undoSection" if before == (list.clone(), ui.section_start) => {
                (text("loop.sections.nothingToUndo"), None)
            }
            "undoSection" => (
                text("loop.sections.undone"),
                (count > 0).then(|| counted("loop.sections.count")),
            ),
            _ if count == 0 => (
                text("loop.sections.none"),
                self.with_key("loop.sections.thenStart", "loopStart"),
            ),
            "toggleSections" if ui.section_loop => (counted("loop.sections.on"), None),
            "toggleSections" => (
                text("loop.sections.off"),
                Some(text("loop.sections.offHint")),
            ),
            _ => {
                let i = section_at(list, self.ui.position + 0.05).unwrap_or(0);
                (
                    text("loop.sections.place")
                        .replace("{number}", &(i + 1).to_string())
                        .replace("{count}", &count.to_string()),
                    Some(exact_time(list[i].start)),
                )
            }
        };
        let text = match next {
            Some(next) => format!("{head}   ·   {next}"),
            None => head,
        };
        self.show_indicator("repeat", text.into(), cx);
    }

    /// The part of the Loop panel below the loop modes.
    pub(in crate::player) fn section_controls(&self, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let ui = &self.ui;
        let list = &ui.sections;
        let note = |text: SharedString| div().text_size(px(12.)).text_color(p.muted).child(text);
        let key = |action: &str| {
            ui.shortcut_bindings.get(action).map(|chord| {
                div()
                    .flex()
                    .flex_none()
                    .gap(px(2.))
                    .children(caps(chord).into_iter().map(|cap| key_cap(cap, false, p)))
            })
        };
        let playing = section_at(list, ui.position);
        let total: f64 = list.iter().map(|s| s.end - s.start).sum();
        let title = div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(section_label(ui.label("loop.sections.title"), p)),
            )
            .when(!list.is_empty(), |el| {
                el.child(note(format!("{} · {:.1} s", list.len(), total).into()))
                    .child(super::controls::Toggle::new(
                        "sections-on",
                        ui.label("loop.sections.title"),
                        ui.section_loop,
                        p,
                        cx,
                        |view, on, _, cx| {
                            if view.ui.section_loop != on {
                                view.send("toggleSections", Value::Null, cx);
                            }
                        },
                    ))
            });
        // What the two keys do, in the order they are pressed.
        let step = |action: &'static str, label: &str, at: Option<f64>, ready: bool| {
            let words = match at {
                Some(at) => SharedString::from(exact_time(at)),
                None => ui.label(label),
            };
            command(
                row(action, p, at.is_some())
                    .flex_1()
                    .justify_center()
                    .gap_2()
                    .min_h(px(36.))
                    .bg(if at.is_some() {
                        p.accent_soft
                    } else {
                        p.control
                    })
                    .text_size(px(13.))
                    .child(words)
                    .children(key(action)),
                action,
                Value::Null,
                ready,
                cx,
            )
        };
        let marks = div()
            .flex()
            .gap_2()
            .child(step(
                "loopStart",
                "loop.sections.start",
                ui.section_start,
                ui.loaded,
            ))
            .child(step("loopEnd", "loop.sections.end", None, ui.loaded));
        let rows = list.iter().enumerate().map(|(index, section)| {
            let now = playing == Some(index);
            let open = self.section_edit == Some(index);
            let badge = div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(22.))
                .rounded_full()
                .text_size(px(11.5))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .bg(if now { p.accent } else { p.control })
                .text_color(if now { p.on_accent } else { p.muted })
                .child((index + 1).to_string());
            let line = div()
                .flex()
                .items_center()
                .gap_1()
                .child(command(
                    row(("section", index), p, false)
                        .flex_1()
                        .gap_2()
                        .min_h(px(34.))
                        .px_2()
                        .child(badge)
                        .child(div().flex_1().min_w_0().text_size(px(13.)).child(format!(
                            "{} – {}",
                            exact_time(section.start),
                            exact_time(section.end)
                        )))
                        .child(note(format!("{:.1} s", section.end - section.start).into())),
                    "openSection",
                    json!(index),
                    true,
                    cx,
                ))
                .child(
                    tooltip(
                        icon_button(("edit-section", index), "edit", p, open).size(px(30.)),
                        ui.label("loop.sections.adjust"),
                        p,
                    )
                    .cursor_pointer()
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.section_edit = (!open).then_some(index);
                        cx.notify();
                    })),
                )
                .child(command(
                    tooltip(
                        icon_button(("remove-section", index), "close", p, false).size(px(30.)),
                        ui.label("loop.sections.remove"),
                        p,
                    ),
                    "removeSection",
                    json!(index),
                    true,
                    cx,
                ));
            let stepper = |edge: &'static str, at: f64| {
                let button = |sign: &'static str, by: f64| {
                    let id = SharedString::from(format!("section-{edge}{sign}{index}"));
                    command(
                        text_button(id, sign, p, false).min_w(px(30.)),
                        "moveSection",
                        json!([index, edge, by]),
                        true,
                        cx,
                    )
                };
                setting_line(
                    ui.label(if edge == "start" {
                        "loop.sections.start"
                    } else {
                        "loop.sections.end"
                    }),
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(button("−", -STEP))
                        .child(step_value(exact_time(at), 74., p))
                        .child(button("+", STEP)),
                )
            };
            div().flex().flex_col().child(line).when(open, |el| {
                el.child(
                    div()
                        .pl(px(38.))
                        .pr_1()
                        .pb_1()
                        .child(stepper("start", section.start))
                        .child(stepper("end", section.end)),
                )
            })
        });
        let hint = if list.is_empty() {
            "loop.sections.hint"
        } else {
            "loop.sections.tip"
        };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .border_t_1()
            .border_color(p.line)
            .mt_2()
            .pt_3()
            .child(title)
            .child(marks)
            .when(!list.is_empty(), |el| {
                el.child(
                    div()
                        .id("section-list")
                        .flex()
                        .flex_col()
                        .max_h(px(260.))
                        .overflow_y_scroll()
                        .children(rows),
                )
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(note(ui.label(hint)).flex_1().min_w_0())
                    .when(!list.is_empty(), |el| {
                        el.child(command(
                            tooltip(
                                text_button("clearLoop", ui.label("loop.sections.clear"), p, false),
                                ui.label("shortcuts.actions.clearLoop"),
                                p,
                            ),
                            "clearLoop",
                            Value::Null,
                            true,
                            cx,
                        ))
                    }),
            )
    }

    /// The sections under the timeline: bright while the loop is on, quiet
    /// while it is off. A new one grows with the playhead until it has an end.
    pub(in crate::player) fn section_marks(&self, position: f64) -> Vec<Div> {
        let p = self.palette;
        let ui = &self.ui;
        let duration = ui.duration;
        if duration <= 0. {
            return Vec::new();
        }
        let share = |at: f64| relative((at / duration).clamp(0., 1.) as f32);
        let on = ui.section_loop && ui.section_start.is_none();
        let playing = section_at(&ui.sections, position);
        let band = |start: f64, end: f64, color: Rgba| {
            div()
                .absolute()
                .left(share(start))
                .w(share(end - start))
                .min_w(px(3.))
                .bottom(px(-1.))
                .h(px(4.))
                .rounded_full()
                .border_1()
                .border_color(gpui::transparent_black())
                .bg(color)
        };
        let mut marks: Vec<Div> = ui
            .sections
            .iter()
            .enumerate()
            .map(|(index, section)| {
                let color = if on && playing == Some(index) {
                    p.accent
                } else if on {
                    Rgba {
                        a: 0.62,
                        ..p.accent
                    }
                } else {
                    Rgba { a: 0.45, ..p.text }
                };
                band(section.start, section.end, color)
            })
            .collect();
        if let Some(start) = ui.section_start {
            if position > start {
                marks.push(band(
                    start,
                    position,
                    Rgba {
                        a: 0.75,
                        ..p.accent
                    },
                ));
            }
            marks.push(
                div()
                    .absolute()
                    .left(share(start))
                    .ml(px(-1.))
                    .top(px(2.))
                    .bottom(px(-1.))
                    .w(px(2.))
                    .rounded_full()
                    .bg(p.accent),
            );
        }
        marks
    }
}
