//! Offline SDK 3.5 gallery. No files, media, commands or persistent preferences.
use sassy_plugin_sdk::{
    Component as C, Control, PlaybackContext, ViewAction, ViewEvent, ViewRequest, ViewResponse,
    ViewTab, Widget, export_plugin, export_view, validate_time_range,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

mod cards;
#[cfg(test)]
mod tests;

fn invoke(index: u32, _: PlaybackContext) -> Option<u32> {
    (index == 0).then_some(0)
}

// Each click gets a new Wasm instance. Carry drafts and the return page only
// for the lifetime of this window, including when opening a card from search.
#[derive(Default, Serialize, Deserialize)]
struct Gallery {
    tab: usize,
    selected: Option<usize>,
    preview: bool,
    fields: BTreeMap<String, String>,
}

fn render(r: ViewRequest) -> ViewResponse {
    let tabs = [
        ("cards", "Cards", "home"),
        ("layout", "Layout", "category"),
        ("form", "Edit", "search"),
        ("video", "Image", "frames"),
        ("clip", "Range", "play"),
    ];
    let click = match &r.event {
        ViewEvent::Click { id } => id.as_str(),
        _ => "",
    };
    let mut gallery = serde_json::from_str::<Gallery>(&r.state).unwrap_or_default();
    gallery.fields.extend(r.fields);
    if let Some(tab) = tabs.iter().position(|t| t.0 == click) {
        gallery.tab = tab;
        gallery.selected = None;
    } else {
        match click {
            "clear" => {
                gallery.fields.remove("q");
            }
            "reset" => gallery
                .fields
                .retain(|key, _| !PICTURE_FIELDS.contains(&key.as_str())),
            "back" => gallery.selected = None,
            "info" => gallery.preview = false,
            "preview" => gallery.preview = true,
            _ => {
                if let Some((action @ ("open" | "play"), number)) = click.split_once('-')
                    && let Ok(i) = number.parse::<usize>()
                    && i < cards::TITLES.len()
                {
                    gallery.selected = Some(i);
                    gallery.preview = action == "play";
                }
            }
        }
    }
    let mut out = ViewResponse::default();
    if let Some(i) = gallery.selected.filter(|&i| i < cards::TITLES.len()) {
        cards::detail(&mut out, i, gallery.preview);
    } else {
        gallery.tab = gallery.tab.min(tabs.len() - 1);
        let page = tabs[gallery.tab].0;
        out.components.push(C::IconTabs {
            items: tabs
                .iter()
                .map(|&(id, label, icon)| ViewTab {
                    id: id.into(),
                    label: label.into(),
                    icon: icon.into(),
                })
                .collect(),
            active: gallery.tab,
        });
        if page != "layout" {
            out.components.push(C::FormScope { id: page.into() });
        }
        match page {
            "cards" => cards::shelves(&mut out),
            "layout" => gallery.layouts(&mut out),
            "form" => gallery.form(&mut out, click),
            "video" => gallery.picture(&mut out),
            _ => gallery.range(&mut out, click),
        }
    }
    out.state = serde_json::to_string(&gallery).unwrap_or_default();
    out
}

const PICTURE_FIELDS: &[&str] = &["on", "factor", "count", "tint", "device", "profile"];

impl Gallery {
    fn form(&self, out: &mut ViewResponse, click: &str) {
        let query = self.fields.get("q").cloned().unwrap_or_default();
        out.components.push(C::Search {
            id: "q".into(),
            label: "Search sample titles".into(),
            value: query.clone(),
            submit: "find".into(),
            clear: Some("clear".into()),
        });
        if !query.trim().is_empty() {
            cards::results(out, query.trim());
        } else if click == "find" {
            out.label("Enter part of a title");
        }
        let note = self
            .fields
            .get("note")
            .cloned()
            .unwrap_or_else(|| "First line\nSecond line".into());
        if click == "apply" {
            if note.trim().is_empty() {
                out.components.push(C::FieldError {
                    field: "note".into(),
                    message: "Enter a description".into(),
                });
            } else {
                out.label("Description validated");
            }
        }
        out.components.push(C::TextArea {
            id: "note".into(),
            label: "Description".into(),
            value: note,
        });
        out.components.push(C::ActionBar {
            items: vec![
                action("apply", "Check"),
                ViewAction {
                    id: "save".into(),
                    label: "Save".into(),
                    primary: false,
                    disabled_reason: Some("Offline demo · no storage".into()),
                },
            ],
        });
    }

    fn control(&self, out: &mut ViewResponse, id: &str, label: &str, widget: Widget) {
        let mut c = Control {
            id: id.into(),
            label: label.into(),
            widget,
            tooltip: String::new(),
        };
        if let Some(value) = self.fields.get(id) {
            c.set_value(value);
        }
        out.components.push(C::Control(c));
    }

    fn picture(&self, out: &mut ViewResponse) {
        let mut control = |id, label, widget| self.control(out, id, label, widget);
        control("basic", "Local preview", Widget::Group);
        control("on", "Enable", Widget::Switch { checked: true });
        control(
            "factor",
            "Amount",
            Widget::Slider {
                min: 0,
                max: 100,
                value: 70,
                step: 1,
            },
        );
        control(
            "profile",
            "Profile",
            Widget::Select {
                index: 0,
                options: (1..=12).map(|n| format!("{} {n}", "Profile")).collect(),
            },
        );
        control(
            "advanced",
            "Advanced",
            Widget::Collapsible { expanded: true },
        );
        control("device", "Device", Widget::DevicePicker { index: 0 });
        control(
            "count",
            "Frames",
            Widget::NumberInput {
                min: 1,
                max: 24,
                value: 3,
                step: 1,
            },
        );
        control("tint", "Tint", Widget::ColorPicker { rgb: 0xcaa05d });
        control("output", "Result", Widget::Group);
        let enabled = self.fields.get("on").is_none_or(|v| v != "false");
        let amount = self
            .fields
            .get("factor")
            .and_then(|v| v.parse::<u8>().ok())
            .filter(|&v| v <= 100)
            .unwrap_or(70);
        control(
            "status",
            "State",
            Widget::Status {
                text: if enabled { "Enabled" } else { "Disabled" }.into(),
            },
        );
        control(
            "task",
            "Effective amount",
            Widget::Progress {
                percent: if enabled { amount } else { 0 },
            },
        );
        out.button("reset", "Reset picture controls", false);
    }

    fn range(&self, out: &mut ViewResponse, click: &str) {
        let get = |id: &str, default: &str| {
            self.fields
                .get(id)
                .cloned()
                .unwrap_or_else(|| default.into())
        };
        let start = get("start", "00:00:01.000");
        let end = get("end", "00:00:06.000");
        let duration_ms = 10_000;
        let minimum_ms = 100;
        out.input("start", "From", start.clone());
        out.input("end", "To", end.clone());
        out.components.push(C::TimeRange {
            start: "start".into(),
            end: "end".into(),
            submit: "apply".into(),
            duration_ms,
            minimum_ms,
        });
        if click == "apply" {
            match validate_time_range(&start, &end, duration_ms, minimum_ms) {
                Ok((a, b)) => out.label(format!("{} {} ms", "Clip length", b - a)),
                Err(_) => out.label("Invalid range"),
            }
        }
        out.components.push(C::ActionBar {
            items: vec![action("apply", "Check range")],
        });
    }
}

fn action(id: &str, label: &str) -> ViewAction {
    ViewAction {
        id: id.into(),
        label: label.into(),
        primary: true,
        disabled_reason: None,
    }
}

export_plugin!(invoke);
export_view!(render);
