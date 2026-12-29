//! One preference model for the page, search results and the modified filter.
//! Values are compared with defaults, never with the presence of a storage key.
use super::{Gesture, HIDE_DELAYS, PlayerView, Section, Value, json};
use crate::player::search::SearchIndex;
use crate::player::{
    controller::{Controller, LayoutSnapshot},
    interaction::MouseBindings,
    locale,
    player_view::plugins::preferences::PluginPreference,
    subtitle_style::{HEIGHT_STEPS, SIZE_STEPS},
    theme::catalog,
    ui_state::{PreviewSize, Shortcut, UiState},
};
use gpui::{Context, SharedString};
use sassy_plugin_sdk::{Binding, SettingUi, SettingWidget, SettingsSection};
use std::{cell::OnceCell, rc::Rc, time::Duration};

/// Kept only while the preferences window is visible. The first query fills each
/// row's language index lazily. Click handlers still resolve the live manifest.
pub(super) struct Index {
    pub revision: u64,
    rows: Rc<[Entry]>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Target {
    Native(&'static str),
    Mouse(Gesture),
    Shortcut(String),
    Plugin(String, String, bool),
    Layout(bool),
    #[cfg(windows)]
    Picture(&'static str),
}
#[derive(Clone)]
pub(super) struct OptionItem {
    pub value: Value,
    pub label: SharedString,
    pub icon: Option<&'static str>,
    pub detail: Option<SharedString>,
}
impl OptionItem {
    fn new(value: Value, label: impl Into<SharedString>) -> Self {
        Self {
            value,
            label: label.into(),
            icon: None,
            detail: None,
        }
    }
}
pub(super) enum Kind {
    Switch,
    Options(Vec<OptionItem>),
    Shortcut,
    Slider {
        name: &'static str,
        min: f64,
        max: f64,
    },
    /// Minus, value and plus, in percent.
    Steps(&'static str, (i64, i64, i64)),
    Detail,
}

pub(super) struct Entry {
    pub section: Section,
    pub key: String,
    pub target: Target,
    pub title: SharedString,
    pub help: Option<SharedString>,
    pub owner: Option<String>,
    pub glyph: Option<SharedString>,
    pub skin: Option<SettingUi>,
    pub current: Value,
    pub default: Value,
    pub modified: bool,
    pub on_page: bool,
    pub kind: Kind,
    pub extra: String,
    index: OnceCell<SearchIndex>,
}
impl Entry {
    pub fn display(&self, value: &Value, ui: &UiState) -> SharedString {
        match &self.kind {
            Kind::Switch => ui.label(if value.as_bool() == Some(true) {
                "preferences.on"
            } else {
                "preferences.off"
            }),
            Kind::Options(items) => items
                .iter()
                .find(|opt| opt.value == *value)
                .map(|item| item.label.clone())
                .unwrap_or_else(|| ui.label("common.unset")),
            _ if value.is_null() => ui.label("preferences.automatic"),
            _ if matches!(self.target, Target::Layout(_)) => {
                ui.label(if value == &Value::Bool(true) {
                    "layout.customize"
                } else {
                    "layout.standard"
                })
            }
            _ if matches!(self.target, Target::Native("theme")) => {
                let selected = value
                    .get("selected")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                ui.themes
                    .iter()
                    .find(|t| t.id == selected)
                    .map_or_else(|| ui.label("design.system"), |t| t.name.clone().into())
            }
            _ if matches!(
                self.target,
                Target::Native("titlebarOpacity" | "transportOpacity" | "panelOpacity")
            ) =>
            {
                format!("{:.0}%", value.as_f64().unwrap_or_default() * 100.).into()
            }
            Kind::Steps(..) => format!("{value}%").into(),
            Kind::Shortcut => {
                let keys: Vec<_> = value
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .map(|chord| super::shortcuts::caps(chord).join("+"))
                    .collect();
                if keys.is_empty() {
                    ui.label("common.unset")
                } else {
                    keys.join(", ").into()
                }
            }
            _ => value
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| value.to_string())
                .into(),
        }
    }
    pub fn matches(&self, query: &crate::player::search::Query, ui: &UiState) -> bool {
        if query.is_empty() {
            return true;
        }
        query.matches_index(self.index.get_or_init(|| {
            let nav = format!("settings.nav.{}", self.section.id());
            let mut text = format!(
                "{} {} {} {} {} {} {} {}",
                self.title,
                self.extra,
                self.owner.as_deref().unwrap_or_default(),
                self.help.as_deref().unwrap_or_default(),
                ui.label(&nav),
                locale::label("en-US", &nav),
                locale::label("en-US", &self.key),
                self.display(&self.current, ui)
            );
            if let Kind::Options(items) = &self.kind {
                for item in items {
                    text.push(' ');
                    text.push_str(&item.label);
                }
            }
            SearchIndex::new(&[&text], "")
        }))
    }
    fn new(
        ui: &UiState,
        section: Section,
        key: &str,
        target: Target,
        current: Value,
        default: Value,
        kind: Kind,
    ) -> Self {
        let title = ui.label(key);
        let help_key = match key {
            "design.remember" => "design.rememberHint".into(),
            "settings.playback.controlsIdle" => "preferences.hideHelp".into(),
            _ => format!("{key}Description"),
        };
        let help = locale::label(&ui.language, &help_key);
        let extra = locale::label("en-US", &help_key).to_string();
        Self {
            index: OnceCell::new(),
            section,
            key: key.into(),
            target,
            title,
            help: (!help.is_empty()).then(|| help.into()),
            owner: None,
            glyph: None,
            skin: None,
            modified: current != default,
            on_page: true,
            current,
            default,
            kind,
            extra,
        }
    }
    fn plugin(ui: &UiState, row: PluginPreference, on_page: bool) -> Self {
        let language = locale::resolve_language(&ui.language);
        let modified = row.modified();
        let f = row.field;
        let section = match row.section {
            Some(SettingsSection::Appearance) => Section::Appearance,
            Some(SettingsSection::Playback) => Section::Playback,
            Some(SettingsSection::Subtitles) => Section::Subtitles,
            #[cfg(windows)]
            Some(SettingsSection::Picture) => Section::Picture,
            _ if f.binding != Binding::Preference => Section::Subtitles,
            _ => Section::Plugins,
        };
        let title = f.label.for_locale(language).to_owned().into();
        let help = row
            .presentation
            .as_ref()
            .and_then(|s| s.help.as_ref())
            .map(|h| h.for_locale(language).to_owned().into())
            .or_else(|| {
                matches!(f.binding, Binding::Presentation | Binding::Suggestions)
                    .then(|| crate::player::player_view::controls::subtitle_hint(ui, &f.id))
                    .flatten()
            });
        let mut extra = format!("{} {} {}", row.owner, f.id, f.label.for_locale("en-US"));
        let (current, default, kind) = match &f.widget {
            SettingWidget::Toggle => (
                json!(row.value == "true"),
                json!(f.default == "true"),
                Kind::Switch,
            ),
            SettingWidget::Choices { items }
                if f.binding == Binding::Suggestions
                    && f.id == "dual"
                    && items.len() == 2
                    && ["both", "translated"]
                        .iter()
                        .all(|v| items.iter().any(|i| i.value == *v)) =>
            {
                (
                    json!(row.value == "both"),
                    json!(f.default == "both"),
                    Kind::Switch,
                )
            }
            SettingWidget::Choices { items } => {
                let options = items
                    .iter()
                    .map(|item| {
                        let mut option = OptionItem::new(
                            json!(item.value),
                            item.label.for_locale(language).to_owned(),
                        );
                        if f.binding == Binding::Suggestions && f.id == "mode" {
                            let speech = item.value == "speech";
                            option.icon = Some(if speech { "waveform" } else { "subtitles" });
                            option.detail = Some(ui.label(if speech {
                                "preferences.speechHelp"
                            } else {
                                "preferences.trackHelp"
                            }));
                        }
                        extra.push(' ');
                        extra.push_str(item.label.for_locale("en-US"));
                        option
                    })
                    .collect();
                (json!(row.value), json!(f.default), Kind::Options(options))
            }
            _ => (json!(row.value), json!(f.default), Kind::Detail),
        };
        let key = format!("plugin:{}:{}", row.owner, f.id);
        let dual =
            f.binding == Binding::Suggestions && f.id == "dual" && matches!(kind, Kind::Switch);
        Self {
            index: OnceCell::new(),
            section,
            key,
            target: Target::Plugin(row.owner, f.id, dual),
            title: if dual {
                ui.label("preferences.dual")
            } else {
                title
            },
            help,
            owner: Some(row.name),
            on_page,
            glyph: Some(row.glyph),
            skin: row.presentation,
            current,
            default,
            modified,
            kind,
            extra,
        }
    }
    fn shortcut(ui: &UiState, shortcut: &Shortcut) -> Self {
        let id = &shortcut.id;
        let mut row = Self::new(
            ui,
            Section::Shortcuts,
            &format!("shortcuts.actions.{id}"),
            Target::Shortcut(id.clone()),
            json!(shortcut.keys),
            json!(Controller::default_shortcuts(id)),
            Kind::Shortcut,
        );
        row.title = shortcut.label.clone().into();
        row
    }
}

impl PlayerView {
    pub(super) fn displayed_entries(&self) -> Rc<[Entry]> {
        let revision = self.controller.settings_revision();
        let mut index = self.preferences.index.borrow_mut();
        if let Some(cached) = index.as_ref()
            && cached.revision == revision
        {
            return cached.rows.clone();
        }
        let rows: Rc<[Entry]> = self.entries().into();
        *index = Some(Index {
            revision,
            rows: rows.clone(),
        });
        rows
    }

    fn entries(&self) -> Vec<Entry> {
        use Kind::*;
        use Section::*;
        let ui = &self.ui;
        let mut rows = Vec::new();
        let mut native = |section, key: &str, cmd, current, default, kind| {
            rows.push(Entry::new(
                ui,
                section,
                key,
                Target::Native(cmd),
                current,
                default,
                kind,
            ));
        };
        let mut theme = ui.choice.clone();
        let standard = catalog::Choice::default();
        theme.icons = None;
        theme.panel_opacity = None;
        theme.tint_app_icon = standard.tint_app_icon;
        native(
            Appearance,
            "settings.appearance.builtInTheme",
            "theme",
            json!(theme),
            json!(standard),
            Detail,
        );
        if self.has_icon_packs() {
            native(
                Appearance,
                "design.icons",
                "icons",
                json!(ui.choice.icons),
                Value::Null,
                Detail,
            );
        }
        native(
            Appearance,
            "design.sync",
            "sync",
            json!(ui.choice.tint_app_icon),
            json!(standard.tint_app_icon),
            Switch,
        );
        native(
            Appearance,
            "settings.appearance.accent",
            "accent",
            json!(ui.accent_override),
            Value::Null,
            Detail,
        );
        for (i, (name, opacity)) in [
            ("titlebarOpacity", ui.titlebar_opacity),
            ("transportOpacity", ui.transport_opacity),
        ]
        .into_iter()
        .enumerate()
        {
            native(
                Appearance,
                &format!("settings.appearance.{name}"),
                name,
                json!(ui.opacity_custom[i].then_some(opacity)),
                Value::Null,
                Slider {
                    name,
                    min: 0.,
                    max: 1.,
                },
            );
        }
        native(
            Appearance,
            "design.panelOpacity",
            "panelOpacity",
            json!(ui.choice.panel_opacity),
            Value::Null,
            Slider {
                name: "panelOpacity",
                min: 0.,
                max: 1.,
            },
        );
        let delays = HIDE_DELAYS
            .iter()
            .map(|&delay| {
                let title = if delay == 0 {
                    ui.label("settings.playback.alwaysShow")
                } else {
                    format!("{} {}", delay, ui.label("settings.playback.seconds")).into()
                };
                let mut item = OptionItem::new(json!(delay), title);
                item.icon = Some("schedule");
                item
            })
            .collect();
        native(
            Playback,
            "settings.playback.controlsIdle",
            "controlsIdle",
            json!(ui.hide_delay),
            json!(crate::player::interaction::DEFAULT_HIDE_DELAY),
            Options(delays),
        );
        for (id, flag, initial) in [
            ("timelinePreview", ui.timeline_preview, true),
            ("quietKeyboard", ui.quiet_keyboard, false),
            ("incognito", ui.incognito, false),
        ] {
            native(
                Playback,
                &format!("settings.playback.{id}"),
                id,
                json!(flag),
                json!(initial),
                Switch,
            );
            if id == "timelinePreview" {
                let sizes = PreviewSize::ALL.map(|size| {
                    let label = format!("settings.playback.previewSizes.{}", size.id());
                    OptionItem::new(json!(size.id()), ui.label(&label))
                });
                native(
                    Playback,
                    "settings.playback.previewSize",
                    "timelinePreviewSize",
                    json!(ui.timeline_preview_size.id()),
                    json!(PreviewSize::default().id()),
                    Options(sizes.into()),
                );
            }
        }
        native(
            Playback,
            "design.remember",
            "rememberLayout",
            json!(ui.layout.enabled),
            json!(false),
            Switch,
        );
        native(
            About,
            "settings.about.autoUpdate",
            "autoUpdate",
            json!(ui.auto_update),
            json!(true),
            Switch,
        );
        for (menu, section) in [(false, Toolbar), (true, Menu)] {
            rows.push(Entry::new(
                ui,
                section,
                &format!("settings.nav.{}", section.id()),
                Target::Layout(menu),
                json!(self.layout_modified(menu)),
                json!(false),
                Detail,
            ));
        }
        for gesture in Gesture::ALL {
            let key = |action| format!("settings.shortcuts.mouse{action:?}");
            let actions = gesture
                .actions()
                .iter()
                .map(|a| OptionItem::new(json!(a), ui.label(&key(a))))
                .collect();
            rows.push(Entry::new(
                ui,
                Shortcuts,
                &format!("settings.shortcuts.mouse{gesture:?}"),
                Target::Mouse(gesture),
                json!(ui.mouse.get(gesture)),
                json!(MouseBindings::default().get(gesture)),
                Options(actions),
            ));
        }
        rows.extend(
            ui.shortcut_rows
                .iter()
                .chain(self.plugin_shortcuts().iter())
                .map(|s| Entry::shortcut(ui, s)),
        );
        let sound = self.controller.sound();
        let flag = |key: &str, command, on: bool| {
            let target = Target::Native(command);
            Entry::new(ui, Sound, key, target, json!(on), json!(false), Switch)
        };
        rows.push(flag("sound.equalizer", "soundOn", sound.enabled));
        let presets = sound
            .choices()
            .map(|name| OptionItem::new(json!(name), ui.label(&format!("sound.presets.{name}"))));
        rows.push(Entry::new(
            ui,
            Sound,
            "sound.preset",
            Target::Native("soundPreset"),
            json!(sound.preset()),
            json!("flat"),
            Options(presets.collect()),
        ));
        rows.push(flag(
            "sound.passthrough",
            "soundPassthrough",
            sound.passthrough,
        ));
        let style = self.controller.subtitle_style();
        for (key, command, percent, default, steps) in [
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
        ] {
            rows.push(Entry::new(
                ui,
                Subtitles,
                key,
                Target::Native(command),
                json!(percent),
                json!(default),
                Steps(command, steps),
            ));
        }
        #[cfg(windows)]
        {
            use crate::player::picture::{CHANNELS, Mapping};
            let picture = self.picture();
            for (i, (name, level)) in CHANNELS.into_iter().zip(picture.levels).enumerate() {
                rows.push(Entry::new(
                    ui,
                    Picture,
                    &format!("settings.picture.{name}"),
                    Target::Picture(name),
                    json!(level),
                    json!(0),
                    Slider {
                        name,
                        min: crate::player::picture::Picture::min(i) as f64,
                        max: 100.,
                    },
                ));
            }
            rows.push(Entry::new(
                ui,
                Picture,
                "settings.picture.hdr",
                Target::Picture("hdr"),
                json!(!picture.sdr_only),
                json!(true),
                Options(
                    [(true, "hdrAuto"), (false, "sdr")]
                        .map(|(flag, label)| {
                            OptionItem::new(
                                json!(flag),
                                ui.label(&format!("settings.picture.{label}")),
                            )
                        })
                        .into(),
                ),
            ));
            let modes = [Mapping::Auto, Mapping::Reinhard, Mapping::Hable]
                .into_iter()
                .map(|mode| {
                    OptionItem::new(
                        json!(mode),
                        ui.label(&format!("settings.picture.{}", mode.name())),
                    )
                })
                .collect();
            rows.push(Entry::new(
                ui,
                Picture,
                "settings.picture.mapping",
                Target::Picture("mapping"),
                json!(picture.mapping),
                json!(Mapping::Auto),
                Options(modes),
            ));
        }
        let plugins = self.plugin_preferences();
        // Older suggestion providers expose the speech-language choice even for
        // text tracks. Keep its saved value accessible through search and reset.
        let text_sources: std::collections::HashSet<_> = plugins
            .iter()
            .filter(|row| {
                row.field.binding == Binding::Suggestions
                    && row.field.id == "mode"
                    && row.value == "track"
            })
            .map(|row| row.owner.clone())
            .collect();
        rows.extend(plugins.into_iter().map(|f| {
            let on_page = f.field.binding != Binding::Suggestions
                || f.field.id != "source"
                || !text_sources.contains(&f.owner);
            Entry::plugin(ui, f, on_page)
        }));
        rows
    }
}

pub(super) struct Undo {
    target: Target,
    old: Value,
    expected: Value,
    layout: Option<LayoutSnapshot>,
    pub title: SharedString,
    _expires: gpui::Task<()>,
}

impl PlayerView {
    pub(super) fn restore_one(&mut self, target: &Target, cx: &mut Context<Self>) {
        // Re-read on click to discard stale rows after an async package update.
        let Some(row) = self
            .entries()
            .into_iter()
            .find(|r| r.target == *target && r.modified)
        else {
            return;
        };
        let layout = if let Target::Layout(menu) = target {
            Some(self.controller.layout_snapshot(*menu))
        } else {
            None
        };
        if !self.set_entry(target, row.default.clone(), cx) {
            return;
        }
        let expires = cx.spawn(async move |owner, cx| {
            cx.background_executor().timer(Duration::from_secs(6)).await;
            let _ = owner.update(cx, |v, cx| {
                v.preferences.undo = None;
                v.preferences.dirty.set(true);
                cx.notify();
            });
        });
        self.preferences.undo = Some(Undo {
            target: target.clone(),
            old: row.current,
            expected: row.default,
            layout,
            title: row.title,
            _expires: expires,
        });
        self.preferences.dirty.set(true);
        cx.notify();
    }

    pub(super) fn undo_restore(&mut self, cx: &mut Context<Self>) {
        let Some(undo) = self.preferences.undo.take() else {
            return;
        };
        if self
            .entries()
            .iter()
            .any(|r| r.target == undo.target && r.current == undo.expected)
        {
            if let Some(snapshot) = undo.layout {
                if self.controller.restore_layout_snapshot(snapshot).is_ok() {
                    self.after_command(cx);
                }
            } else {
                self.set_entry(&undo.target, undo.old, cx);
            }
        }
        self.preferences.dirty.set(true);
        cx.notify();
    }

    pub(super) fn set_entry(
        &mut self,
        target: &Target,
        value: Value,
        cx: &mut Context<Self>,
    ) -> bool {
        self.preferences.invalidate();
        self.preferences.conflict = None;
        match target {
            Target::Native("theme" | "icons" | "sync") => {
                let mut choice = self.ui.choice.clone();
                match target {
                    Target::Native("icons") => choice.icons = value.as_str().map(str::to_owned),
                    Target::Native("sync") => choice.tint_app_icon = value == true,
                    _ => {
                        let Ok(old) = serde_json::from_value::<catalog::Choice>(value) else {
                            return false;
                        };
                        choice.selected = old.selected;
                        choice.dark = old.dark;
                        choice.light = old.light;
                    }
                }
                self.send("themeChoice", json!(choice), cx);
            }
            Target::Native(key @ ("titlebarOpacity" | "transportOpacity")) if value.is_null() => {
                self.controller.reset_opacity(*key == "titlebarOpacity");
                self.after_command(cx);
            }
            Target::Native(key) => self.send(key, value, cx),
            Target::Mouse(gesture) => self.send("assignMouse", json!([gesture, value]), cx),
            Target::Shortcut(id) => {
                let keys: Vec<String> = serde_json::from_value(value).unwrap_or_default();
                return self.set_keys(id, keys, cx);
            }
            Target::Layout(menu) => self.send(
                if *menu {
                    "resetMenu"
                } else {
                    "resetPlaybackBar"
                },
                Value::Null,
                cx,
            ),
            Target::Plugin(owner, id, dual) => {
                let arg = if *dual && value.is_boolean() {
                    if value == true {
                        "both".to_owned()
                    } else {
                        "translated".to_owned()
                    }
                } else {
                    value
                        .as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| value.to_string())
                };
                return self.set_plugin_field(owner, id, &arg, cx);
            }
            #[cfg(windows)]
            Target::Picture(key) => {
                let mut next = self.picture();
                match *key {
                    "hdr" => next.sdr_only = value != true,
                    "mapping" => next.mapping = serde_json::from_value(value).unwrap_or_default(),
                    _ => {
                        if let Some(i) = crate::player::picture::CHANNELS
                            .iter()
                            .position(|n| n == key)
                        {
                            next.levels[i] = value.as_i64().unwrap_or_default() as i32;
                        }
                    }
                }
                self.change_picture(next, cx);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::search::Query;

    #[test]
    fn unbound_and_explicitly_cleared_shortcuts_are_distinct() {
        let ui = UiState::default();
        let shortcut = |id: &str, keys: &[&str]| {
            Entry::shortcut(
                &ui,
                &Shortcut {
                    id: id.into(),
                    label: id.into(),
                    keys: keys.iter().map(|key| (*key).to_owned()).collect(),
                },
            )
        };
        assert!(!shortcut("toggleFrameGeneration", &[]).modified);
        assert!(!shortcut("plugin:example:overlay", &[]).modified);
        assert!(shortcut("plugin:example:overlay", &["Ctrl+L"]).modified);
        assert!(shortcut("openMedia", &[]).modified);
        assert!(!shortcut("openMedia", &["Ctrl+O"]).modified);
        let several = shortcut("toggleFullscreen", &["F", "Enter", "F11"]);
        assert!(!several.modified);
        assert_eq!(several.display(&several.current, &ui), "F, Enter, F11");
    }

    #[test]
    fn preview_search_is_lazy_and_matches_words() {
        let ui = UiState {
            language: "en-US".into(),
            labels: locale::labels("en-US"),
            ..Default::default()
        };
        let row = Entry::new(
            &ui,
            Section::Playback,
            "settings.playback.timelinePreview",
            Target::Native("timelinePreview"),
            json!(false),
            json!(true),
            Kind::Switch,
        );
        assert!(row.index.get().is_none());
        assert!(row.help.is_some());
        assert!(row.modified);
        for needle in ["preview", "timeline"] {
            assert!(row.matches(&Query::new(needle), &ui), "{needle}");
        }
        assert!(row.index.get().is_some());
        assert!(!row.matches(&Query::new("not-a-preference-219"), &ui));
    }
}
