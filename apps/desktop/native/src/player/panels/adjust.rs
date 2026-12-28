//! The smaller controls that share the playback panels: delays, the picture,
//! screenshots and the A-B loop.
use gpui::{Context, Div, SharedString, Stateful, div, prelude::*, px};
use serde_json::{Value, json};

use super::exact_time;
use crate::player::{
    controller::geometry::{ASPECTS, Geometry},
    player_view::PlayerView,
    subtitle_style::{HEIGHT_STEPS, SIZE_STEPS},
    theme::{Palette, icon},
    widgets::{
        command, disabled, icon_button, item_id, section_label, segment, segments, setting_line,
        step_value, text_button, tooltip,
    },
};

const ZOOM_STEP: f64 = 0.25;

fn note(text: impl Into<SharedString>, p: Palette) -> Div {
    div()
        .text_size(px(12.))
        .text_color(p.muted)
        .child(text.into())
}

impl PlayerView {
    /// A labelled row that moves audio or subtitles by tenths of a second.
    pub(super) fn delay_controls(&self, subtitles: bool, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let ui = &self.ui;
        let (kind, delay, labels) = if subtitles {
            (
                "subtitleDelay",
                ui.subtitle_delay,
                [
                    "media.subtitleSync",
                    "media.subtitlesEarlier",
                    "media.subtitlesLater",
                    "media.resetSubtitleDelay",
                ],
            )
        } else {
            (
                "audioDelay",
                ui.audio_delay,
                [
                    "media.audioDelay",
                    "media.audioEarlier",
                    "media.audioLater",
                    "media.resetAudioDelay",
                ],
            )
        };
        let button = |id: &str, text: SharedString, label: &str, value: f64| {
            command(
                tooltip(
                    segment(item_id(kind, id), text, p, false),
                    ui.label(label),
                    p,
                ),
                kind,
                json!(value),
                ui.loaded,
                cx,
            )
        };
        let changed = ui.loaded && delay.abs() > 0.001;
        setting_line(
            ui.label(labels[0]),
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(self.undo_button(kind, labels[3], changed, json!(0.), cx))
                .child(
                    segments(p)
                        .child(button("minus", "−".into(), labels[1], delay - 0.1))
                        .child(step_value(format!("{delay:+.1} s"), 56., p))
                        .child(button("plus", "+".into(), labels[2], delay + 0.1)),
                ),
        )
    }

    /// Minus, the value and plus for a setting kept in percent.
    pub(in crate::player) fn percent_steps(
        &self,
        kind: &'static str,
        percent: i64,
        (min, max, step): (i64, i64, i64),
        cx: &Context<Self>,
    ) -> Div {
        let p = self.palette;
        let labels = if kind == "subtitleSize" {
            ["media.subtitleSmaller", "media.subtitleLarger"]
        } else {
            ["media.subtitleLower", "media.subtitleHigher"]
        };
        let button = |id: &str, text: &'static str, label: &str, value: i64| {
            command(
                tooltip(
                    segment(item_id(kind, id), text, p, false),
                    self.ui.label(label),
                    p,
                ),
                kind,
                json!(value.clamp(min, max)),
                (min..=max).contains(&value),
                cx,
            )
        };
        segments(p)
            .child(button("less", "−", labels[0], percent - step))
            .child(step_value(format!("{percent}%"), 56., p))
            .child(button("more", "+", labels[1], percent + step))
    }

    /// Text size and position of the subtitles.
    pub(super) fn subtitle_look(&self, cx: &Context<Self>) -> [Div; 2] {
        let style = self.controller.subtitle_style();
        [
            (
                "preferences.subtitleSize",
                "subtitleSize",
                style.size_percent(),
                100,
                SIZE_STEPS,
            ),
            (
                "preferences.subtitleHeight",
                "subtitleHeight",
                style.height_percent(),
                0,
                HEIGHT_STEPS,
            ),
        ]
        .map(|(label, kind, percent, normal, steps)| {
            setting_line(
                self.ui.label(label),
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(self.undo_button(
                        kind,
                        "common.reset",
                        normal != percent,
                        json!(normal),
                        cx,
                    ))
                    .child(self.percent_steps(kind, percent, steps, cx)),
            )
        })
    }

    /// Appears only when there is something to undo.
    fn undo_button(
        &self,
        kind: &'static str,
        label: &str,
        changed: bool,
        normal: Value,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let p = self.palette;
        let reset = tooltip(
            icon_button(item_id(kind, "reset"), "undo", p, false).size(px(30.)),
            self.ui.label(label),
            p,
        );
        if changed {
            command(reset, kind, normal, true, cx)
        } else {
            disabled(reset).opacity(0.)
        }
    }

    fn geometry_button(
        &self,
        button: Stateful<Div>,
        enabled: bool,
        change: impl Fn(&mut Geometry) + 'static,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        if !enabled {
            return crate::player::widgets::disabled(button);
        }
        button
            .cursor_pointer()
            .on_click(cx.listener(move |view, _, _, cx| {
                let mut next = view.ui.geometry;
                change(&mut next);
                view.change_geometry(next, cx);
            }))
    }

    pub(super) fn view_options(&self, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let ui = &self.ui;
        let view = ui.geometry;
        let video = ui.loaded && !ui.audio_only;
        let aspects = ASPECTS.iter().enumerate().map(|(index, (name, _))| {
            let label = if name.is_empty() {
                ui.label("media.view.original")
            } else {
                (*name).into()
            };
            self.geometry_button(
                segment(("aspect", index), label, p, view.aspect == index).flex_1(),
                video,
                move |next| next.aspect = index,
                cx,
            )
        });
        let turn = |id: &'static str, glyph: &'static str, label: &str, by: u8| {
            self.geometry_button(
                tooltip(
                    segment(id, icon(glyph, p.text, 16.), p, false),
                    ui.label(label),
                    p,
                ),
                video,
                move |next| next.turns = (next.turns + by) % 4,
                cx,
            )
        };
        let zoom = |id: &'static str, text: &'static str, label: &str, delta: f64| {
            tooltip(segment(id, text, p, false), ui.label(label), p)
                .when(video, |el| {
                    el.cursor_pointer()
                        .on_click(cx.listener(move |view, _, window, cx| {
                            view.zoom_picture(delta, None, window, cx);
                        }))
                })
                .when(!video, crate::player::widgets::disabled)
        };
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(section_label(ui.label("media.view.aspect"), p))
                    .child(segments(p).w_full().flex_wrap().children(aspects)),
            )
            .child(setting_line(
                ui.label("media.view.rotation"),
                segments(p)
                    .child(turn("turn-left", "rotateLeft", "media.view.rotateLeft", 3))
                    .child(step_value(format!("{}°", view.degrees()), 48., p))
                    .child(turn(
                        "turn-right",
                        "rotateRight",
                        "media.view.rotateRight",
                        1,
                    )),
            ))
            .child(setting_line(
                ui.label("media.view.zoom"),
                segments(p)
                    .child(zoom(
                        "zoom-out",
                        "−",
                        "shortcuts.actions.zoomOut",
                        -ZOOM_STEP,
                    ))
                    .child(step_value(format!("{}%", view.percent()), 48., p))
                    .child(zoom("zoom-in", "+", "shortcuts.actions.zoomIn", ZOOM_STEP)),
            ))
            .child(note(ui.label("media.view.zoomHint"), p))
            .child(self.geometry_button(
                text_button(
                    "reset-view",
                    ui.label("shortcuts.actions.resetView"),
                    p,
                    false,
                ),
                video && view != Geometry::default(),
                |next| *next = Geometry::default(),
                cx,
            ))
            .child(self.screenshot_options(video, cx))
    }

    fn screenshot_options(&self, video: bool, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let ui = &self.ui;
        let folder = self
            .controller
            .capture_options()
            .output_directory()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|_| ui.label("plugins.captureDownloads").to_string());
        div()
            .flex()
            .flex_col()
            .gap_2()
            .border_t_1()
            .border_color(p.line)
            .pt_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(section_label(ui.label("media.view.screenshots"), p))
                    .child(command(
                        text_button(
                            "view-screenshot",
                            ui.label("plugins.captureTakeScreenshot"),
                            p,
                            false,
                        ),
                        "takeScreenshot",
                        Value::Null,
                        video,
                        cx,
                    )),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(command(
                        tooltip(
                            icon_button("screenshot-folder", "folder", p, false).size(px(30.)),
                            ui.label("plugins.captureOpenDirectory"),
                            p,
                        ),
                        "openScreenshotFolder",
                        Value::Null,
                        true,
                        cx,
                    ))
                    .child(note(folder, p).flex_1().min_w_0().truncate())
                    .child(command(
                        text_button(
                            "choose-screenshot-folder",
                            ui.label("common.choose"),
                            p,
                            false,
                        ),
                        "chooseScreenshotFolder",
                        Value::Null,
                        !self.picker_open,
                        cx,
                    )),
            )
    }

    pub(super) fn loop_range_controls(&self, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let ui = &self.ui;
        let range = ui.loop_range;
        let mark = |id: &'static str, label: &str, at: Option<f64>| {
            let label = ui.label(label);
            let text = match at {
                Some(at) => SharedString::from(format!("{label} · {}", exact_time(at))),
                None => label,
            };
            command(
                text_button(id, text, p, at.is_some()),
                id,
                Value::Null,
                ui.loaded,
                cx,
            )
        };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .border_t_1()
            .border_color(p.line)
            .mt_2()
            .pt_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(section_label(ui.label("loop.range.title"), p))
                    .children(
                        range
                            .complete()
                            .map(|(start, end)| note(format!("{:.1} s", end - start), p)),
                    ),
            )
            .child(note(ui.label("loop.range.hint"), p))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(mark("loopStart", "loop.range.start", range.start))
                    .child(mark("loopEnd", "loop.range.end", range.end))
                    .child(command(
                        text_button("clearLoop", ui.label("common.clear"), p, false),
                        "clearLoop",
                        Value::Null,
                        range != Default::default(),
                        cx,
                    )),
            )
    }

    /// The repeated part and the bookmarks, drawn over the seek bar.
    pub(in crate::player) fn timeline_marks(&self) -> Vec<Div> {
        let p = self.palette;
        let duration = self.ui.duration;
        if duration <= 0. {
            return Vec::new();
        }
        let place = |at: f64| gpui::relative((at / duration).clamp(0., 1.) as f32);
        let mut marks: Vec<Div> = self
            .ui
            .bookmarks
            .iter()
            .map(|item| {
                div()
                    .absolute()
                    .left(place(item.position))
                    .ml(px(-2.5))
                    .top(px(0.))
                    .size(px(5.))
                    .rounded_full()
                    .bg(p.text)
            })
            .collect();
        let range = self.ui.loop_range;
        if let Some((start, end)) = range.complete() {
            marks.push(
                div()
                    .absolute()
                    .left(place(start))
                    .w(place(end - start))
                    .bottom(px(1.))
                    .h(px(2.))
                    .bg(p.accent),
            );
        }
        marks.extend([range.start, range.end].into_iter().flatten().map(|at| {
            div()
                .absolute()
                .left(place(at))
                .ml(px(-1.))
                .top(px(2.))
                .bottom(px(1.))
                .w(px(2.))
                .bg(p.accent)
        }));
        marks
    }
}
