//! The keyboard and mouse page: every action with all of its keys.
use super::{
    super::style,
    entries::{Entry, Target},
    *,
};

/// A key that already does something else. The viewer decides what happens.
pub(super) struct Conflict {
    action: String,
    keys: Vec<String>,
    chord: String,
    owner: SharedString,
}

/// Every action belongs to one group. The order is the order on the page.
const GROUPS: [(&str, &[&str]); 9] = [
    (
        "playback",
        &[
            "togglePlayback",
            "stopPlayback",
            "restart",
            "previousItem",
            "nextItem",
        ],
    ),
    (
        "seek",
        &[
            "seekBackward",
            "seekForward",
            "skipBack",
            "skipAhead",
            "seekBackwardLong",
            "seekForwardLong",
            "frameBackward",
            "frameForward",
        ],
    ),
    ("speed", &["speedDown", "speedUp", "speedReset"]),
    (
        "sections",
        &[
            "loopStart",
            "loopEnd",
            "toggleSections",
            "previousSection",
            "nextSection",
            "undoSection",
            "clearLoop",
        ],
    ),
    (
        "sound",
        &[
            "volumeUp",
            "volumeDown",
            "toggleMute",
            "toggleEqualizer",
            "cycleAudio",
            "audioEarlier",
            "audioLater",
        ],
    ),
    (
        "subtitles",
        &["cycleSubtitles", "subtitleEarlier", "subtitleLater"],
    ),
    (
        "picture",
        &[
            "toggleView",
            "cycleAspect",
            "rotateVideo",
            "zoomIn",
            "zoomOut",
            "resetView",
            "takeScreenshot",
            "toggleFrameGeneration",
            "toggleNeuralRendering",
        ],
    ),
    (
        "window",
        &[
            "toggleFullscreen",
            "pictureInPicture",
            "fitWindowToVideo",
            "toggleAlwaysOnTop",
            "performanceMonitor",
        ],
    ),
    (
        "file",
        &[
            "openMedia",
            "togglePlaylist",
            "searchHistory",
            "toggleBookmarks",
            "addBookmark",
            "openSettings",
        ],
    ),
];

/// From this width on, the groups stand in two columns.
const TWO_COLUMNS: gpui::Pixels = px(800.);

/// The caps of a saved chord such as "Ctrl+ArrowLeft", as they look on a keyboard.
pub(in crate::player) fn caps(chord: &str) -> Vec<String> {
    let mut rest = chord;
    let mut caps = Vec::new();
    while let Some((name, tail)) = ["Ctrl", "Meta", "Alt", "Shift"].iter().find_map(|name| {
        let tail = rest.strip_prefix(name)?.strip_prefix('+')?;
        (!tail.is_empty()).then_some((*name, tail))
    }) {
        caps.push(if name == "Meta" { "Win" } else { name }.to_owned());
        rest = tail;
    }
    caps.push(
        match rest {
            "ArrowLeft" => "←",
            "ArrowRight" => "→",
            "ArrowUp" => "↑",
            "ArrowDown" => "↓",
            "PageUp" => "Page Up",
            "PageDown" => "Page Down",
            "Escape" => "Esc",
            key => key,
        }
        .to_owned(),
    );
    caps
}

pub(in crate::player) fn key_cap(text: impl Into<SharedString>, active: bool, p: Palette) -> Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .h(px(26.))
        .min_w(px(28.))
        .px(px(8.))
        .rounded(p.round_small())
        .bg(if active { p.accent_soft } else { p.control })
        .border_1()
        // The thicker lower edge makes it look like a real key.
        .border_b_2()
        .border_color(if active { p.accent } else { p.line })
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(if active { p.accent } else { p.text })
        .child(text.into())
}

impl PlayerView {
    /// All keys of one action, each with its own small remove button, and a plus.
    pub(super) fn key_buttons(&self, action: &str, narrow: bool, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let ui = &self.ui;
        let keys = ui.shortcut_keys(action);
        let recording = ui
            .recording_shortcut
            .as_ref()
            .filter(|(id, _)| id == action)
            .map(|(_, slot)| *slot);
        let listening = || key_cap(ui.label("settings.shortcuts.press"), true, p);
        let held = |cap: Stateful<Div>| {
            style::focusable(
                cap.border_1()
                    .border_color(gpui::transparent_black())
                    .rounded(p.round_small()),
                p,
            )
        };
        let record = |button: Stateful<Div>, slot: usize| {
            let value = if recording == Some(slot) {
                Value::Null
            } else {
                json!([action, slot])
            };
            command(button, "recordShortcut", value, true, cx)
        };
        let count = keys.len();
        let mut list = div()
            .flex()
            .flex_wrap()
            .justify_end()
            .items_center()
            .gap(px(8.))
            .max_w(px(if narrow { 190. } else { 330. }));
        for (slot, chord) in keys.iter().enumerate() {
            if recording == Some(slot) {
                list = list.child(record(
                    held(div().id(("recording", slot)).child(listening())),
                    slot,
                ));
                continue;
            }
            let group = item_id(&format!("key-{slot}"), action);
            let cap = record(
                held(
                    div()
                        .id(group.clone())
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .hover(|s| s.opacity(0.82))
                        .active(|s| s.opacity(0.64))
                        .children(caps(chord).into_iter().map(|cap| key_cap(cap, false, p))),
                ),
                slot,
            );
            let action = action.to_owned();
            let remove = tooltip(
                style::focusable(
                    div()
                        .id(item_id(&format!("remove-key-{slot}"), &action))
                        .absolute()
                        .top(px(-7.))
                        .right(px(-7.))
                        .size(px(16.))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(p.tooltip)
                        .border_1()
                        .border_color(p.line)
                        .opacity(0.)
                        .in_focus(|s| s.opacity(1.))
                        .group_hover(group.clone(), |s| s.opacity(1.))
                        .hover(move |s| s.border_color(p.text))
                        .child(icon("close", p.text, 9.)),
                    p,
                ),
                ui.label("settings.shortcuts.remove"),
                p,
            )
            .cursor_pointer()
            .on_click(cx.listener(move |view, _, _, cx| {
                cx.stop_propagation();
                view.change_key(&action, slot, None, cx);
            }));
            list = list.child(
                div()
                    .relative()
                    .group(group)
                    .child(tooltip(cap, ui.label("settings.shortcuts.change"), p))
                    .child(remove),
            );
        }
        if recording.is_some_and(|slot| slot >= count) {
            return list.child(record(
                held(div().id(item_id("recording", action)).child(listening())),
                count,
            ));
        }
        list.child(record(
            tooltip(
                style::icon_button_box(item_id("add-key", action), p, false)
                    .text_size(px(style::text::HEADING))
                    .text_color(p.muted)
                    .child("+"),
                ui.label("settings.shortcuts.add"),
                p,
            ),
            count,
        ))
    }

    /// Change, add or remove one key of an action.
    pub(in crate::player) fn change_key(
        &mut self,
        action: &str,
        slot: usize,
        chord: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let mut keys = self.ui.shortcut_keys(action);
        match chord {
            // Pressing a key the action already has changes nothing.
            Some(chord) if keys.contains(&chord) => {}
            Some(chord) if slot < keys.len() => keys[slot] = chord,
            Some(chord) => keys.push(chord),
            None if slot < keys.len() => {
                keys.remove(slot);
            }
            None => {}
        }
        self.preferences.invalidate();
        self.set_keys(action, keys, cx);
    }

    /// Returns false when a key belongs to another action. The page then asks.
    pub(super) fn set_keys(
        &mut self,
        action: &str,
        keys: Vec<String>,
        cx: &mut Context<Self>,
    ) -> bool {
        self.preferences.conflict = keys.iter().find_map(|chord| {
            let owner = self.ui.shortcut_owner(chord).filter(|id| *id != action)?;
            let title = self
                .ui
                .shortcut_rows
                .iter()
                .chain(self.plugin_shortcuts().iter())
                .find(|row| row.id == owner)
                .map_or_else(|| owner.to_owned(), |row| row.label.clone());
            Some(Conflict {
                action: action.to_owned(),
                keys: keys.clone(),
                chord: chord.clone(),
                owner: title.into(),
            })
        });
        let free = self.preferences.conflict.is_none();
        if free {
            self.send("setShortcuts", json!([action, keys]), cx);
        } else {
            self.send("recordShortcut", Value::Null, cx);
        }
        self.preferences.dirty.set(true);
        cx.notify();
        free
    }

    pub(super) fn conflict_notice(
        &self,
        conflict: &Conflict,
        content: Div,
        cx: &Context<Self>,
    ) -> Div {
        let p = self.palette;
        let ui = &self.ui;
        let message = ui
            .label("preferences.inUse")
            .replace("{key}", &caps(&conflict.chord).join("+"))
            .replace("{action}", &conflict.owner);
        let replace = json!([conflict.action, conflict.keys]);
        content
            .child(icon("keyboard", p.accent, 16.))
            .child(div().flex_1().min_w_0().child(message))
            .child(
                secondary("conflict-keep", ui.label("preferences.keep"), p)
                    .cursor_pointer()
                    .on_click(cx.listener(|v, _, _, cx| v.close_conflict(cx))),
            )
            .child(
                primary("conflict-replace", ui.label("preferences.useHere"), p)
                    .cursor_pointer()
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.send("setShortcuts", replace.clone(), cx);
                        v.preferences.invalidate();
                        v.close_conflict(cx);
                    })),
            )
    }

    fn close_conflict(&mut self, cx: &mut Context<Self>) {
        self.preferences.conflict = None;
        self.preferences.dirty.set(true);
        cx.notify();
    }

    fn fixed_keys(&self) -> Div {
        let p = self.palette;
        let ui = &self.ui;
        let wheel = ui.label("shortcuts.fixed.wheel");
        let media = ui.label("shortcuts.fixed.mediaKeys");
        let rows = [
            ("escape", vec!["Esc".into()]),
            ("zoom", vec!["Ctrl".into(), wheel]),
            ("media", vec![media]),
            ("search", vec!["Ctrl".into(), "F".into()]),
        ];
        row_group(
            rows.into_iter()
                .map(|(key, keys): (_, Vec<SharedString>)| {
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .px_4()
                        .py_2()
                        .min_h(px(52.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(14.))
                                .child(ui.label(&format!("shortcuts.fixed.{key}"))),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_none()
                                .gap(px(4.))
                                .opacity(0.7)
                                .children(keys.into_iter().map(|key| key_cap(key, false, p))),
                        )
                        .into_any_element()
                })
                .collect(),
            p,
        )
    }

    pub(super) fn shortcut_settings(
        &self,
        entries: &[Entry],
        width: gpui::Pixels,
        cx: &Context<Self>,
    ) -> Div {
        let p = self.palette;
        let ui = &self.ui;
        let two = width >= TWO_COLUMNS;
        let narrow = two || width < px(490.);
        let find = |id: &str| {
            entries
                .iter()
                .find(|row| matches!(&row.target, Target::Shortcut(action) if action == id))
        };
        let group = |title: SharedString, rows: Vec<&Entry>| {
            let weight = rows.len() + 1;
            let rows = rows
                .into_iter()
                .map(|row| self.preference_row(row, narrow, cx).into_any_element())
                .collect();
            let group = div()
                .child(self.settings_heading("keyboard", title, false))
                .child(row_group(rows, p));
            (weight, group)
        };
        let mut groups: Vec<(usize, Div)> = GROUPS
            .iter()
            .map(|(name, actions)| {
                group(
                    ui.label(&format!("shortcuts.groups.{name}")),
                    actions.iter().filter_map(|id| find(id)).collect(),
                )
            })
            .collect();
        let plugins: Vec<_> = entries
            .iter()
            .filter(|row| matches!(&row.target, Target::Shortcut(id) if id.starts_with("plugin:")))
            .collect();
        if !plugins.is_empty() {
            groups.push(group(ui.label("settings.nav.plugins"), plugins));
        }
        groups.push(group(
            ui.label("settings.shortcuts.mouse"),
            entries
                .iter()
                .filter(|row| matches!(row.target, Target::Mouse(_)))
                .collect(),
        ));
        groups.push((
            5,
            div()
                .child(self.settings_heading("keyboard", ui.label("shortcuts.groups.fixed"), false))
                .child(self.fixed_keys()),
        ));
        let column = || div().flex().flex_col().gap_6().flex_1().min_w_0();
        let body = if two {
            // The next group goes to the shorter column.
            let mut columns = [Vec::new(), Vec::new()];
            let mut heights = [0, 0];
            for (weight, group) in groups {
                let side = usize::from(heights[1] < heights[0]);
                heights[side] += weight;
                columns[side].push(group);
            }
            div()
                .flex()
                .items_start()
                .gap_6()
                .children(columns.map(|groups| column().children(groups)))
        } else {
            column().children(groups.into_iter().map(|(_, group)| group))
        };
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                page_header(ui.label("settings.nav.shortcuts"), p).child(self.setting_button(
                    "reset-shortcuts",
                    "common.restoreDefaults",
                    "resetShortcuts",
                    Value::Null,
                    true,
                    cx,
                )),
            )
            .child(
                div()
                    .text_size(px(13.))
                    .text_color(p.muted)
                    .child(ui.label("settings.shortcuts.hint")),
            )
            .child(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_action_is_on_the_page_once_and_has_a_name() {
        let mut shown: Vec<_> = GROUPS.iter().flat_map(|(_, ids)| *ids).copied().collect();
        // These two need a Windows computer with an x64 processor.
        shown.retain(|id| {
            cfg!(all(windows, target_arch = "x86_64"))
                || !matches!(*id, "toggleFrameGeneration" | "toggleNeuralRendering")
        });
        let mut known: Vec<_> = crate::player::controller::shortcut_actions().collect();
        shown.sort_unstable();
        known.sort_unstable();
        assert_eq!(shown, known);
        for id in shown {
            let key = format!("shortcuts.actions.{id}");
            assert!(!crate::player::locale::label("en-US", &key).is_empty());
        }
    }

    #[test]
    fn chords_read_like_the_keys_on_a_keyboard() {
        assert_eq!(caps("Ctrl+ArrowLeft"), ["Ctrl", "←"]);
        assert_eq!(caps("Ctrl+Meta+Alt+Shift+A").len(), 5);
        assert_eq!(caps("Ctrl++"), ["Ctrl", "+"]);
        assert_eq!(caps("Shift+PageUp"), ["Shift", "Page Up"]);
        assert_eq!(caps("\\"), ["\\"]);
        assert_eq!(caps("+"), ["+"]);
    }
}
