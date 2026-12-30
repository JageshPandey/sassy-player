use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
    time::Instant,
};

use gpui::SharedString;
use sassy_media::Track;
use serde_json::Value;

#[derive(Clone, Debug, Default)]
pub(crate) struct UiState {
    pub(super) labels: Arc<Value>,
    pub(super) appearance: Option<Arc<HashMap<String, String>>>,
    pub(super) choice: super::theme::catalog::Choice,
    pub(super) layout: super::window_layout::placement::Layout,
    pub(super) system_light: bool,
    pub(super) preview_theme: Option<Arc<sassy_plugin_runtime::theme::ThemeBundle>>,
    pub(super) appearance_generation: u64,
    pub(super) media: Option<NamedItem>,
    pub(super) audio_only: bool,
    pub(super) audio_codec: Option<String>,
    /// Shown to the viewer, for example "Dolby Digital Plus · 5.1".
    pub(super) sound_format: Option<String>,
    /// "HDR10", "HLG" or "Dolby Vision". Ordinary video has none.
    pub(super) dynamic_range: Option<&'static str>,
    pub(super) video_aspect_ratio: Option<f64>,
    pub(super) loaded: bool,
    pub(super) loading: bool,
    pub(super) playing: bool,
    pub(super) advancing: bool,
    pub(super) sampled_at: Option<Instant>,
    pub(super) timeline_generation: u64,
    pub(super) fps: Option<f64>,
    pub(super) time_display_frames: bool,
    pub(super) position: f64,
    pub(super) duration: f64,
    pub(super) queued_previous: bool,
    pub(super) queued_next: bool,
    pub(super) muted: bool,
    pub(super) volume: f64,
    pub(super) speed: f64,
    pub(super) speed_label: String,
    pub(super) speeds: Arc<[Speed]>,
    pub(super) software_decode: bool,
    pub(super) panel: Option<MediaPanel>,
    pub(super) playlist: bool,
    pub(super) loop_mode: String,
    pub(super) loops: Arc<[LoopMode]>,
    pub(super) tracks: Arc<[Track]>,
    pub(super) video_fill: bool,
    pub(super) subtitle_delay: f64,
    pub(super) audio_delay: f64,
    pub(super) geometry: super::controller::geometry::Geometry,
    /// Parts that play one after another, in the order of the video.
    pub(super) sections: Arc<[crate::playback_store::Section]>,
    /// Where the section begins that has no end yet.
    pub(super) section_start: Option<f64>,
    pub(super) section_loop: bool,
    pub(super) bookmarks: Arc<[crate::playback_store::Bookmark]>,
    /// Where playback continued from, while the offer to start over shows.
    pub(super) resumed: Option<f64>,
    pub(super) queue: Arc<[NamedItem]>,
    pub(super) queue_index: Option<usize>,
    pub(super) history: Arc<[HistoryEntry]>,
    pub(super) context: Option<ContextMenu>,
    pub(super) toolbar_order: super::toolbar::Order,
    pub(super) menu_order: super::toolbar::Order,
    pub(super) settings_window: super::settings::WindowPreferences,
    pub(super) menu: super::menu::Preferences,
    pub(super) settings: Option<String>,
    pub(super) themes: Arc<[Theme]>,
    pub(super) theme_id: Option<String>,
    pub(super) accent_override: Option<String>,
    pub(super) accents: Arc<[String]>,
    pub(super) language: String,
    pub(super) incognito: bool,
    pub(super) quiet_keyboard: bool,
    pub(super) auto_update: bool,
    /// This is the first start after an update.
    pub(super) updated: bool,
    pub(super) mouse: super::interaction::MouseBindings,
    pub(super) hide_delay: u64,
    pub(super) timeline_preview: bool,
    pub(super) timeline_preview_size: PreviewSize,
    pub(super) opacity_custom: [bool; 2],
    pub(super) titlebar_opacity: f64,
    pub(super) transport_opacity: f64,
    pub(super) shortcut_bindings: Arc<BTreeMap<String, String>>,
    /// Further keys of actions that have one in `shortcut_bindings`.
    pub(super) shortcut_extras: Arc<BTreeMap<String, Vec<String>>>,
    pub(super) shortcut_rows: Arc<[Shortcut]>,
    /// The action that waits for a key, and which of its keys changes.
    pub(super) recording_shortcut: Option<(String, usize)>,
    pub(super) version: Option<Version>,
    pub(super) stream: Option<StreamDialog>,
    pub(super) error: Option<String>,
    pub(super) feedback: Option<String>,
}

impl UiState {
    /// Every key of an action, the most important one first.
    pub fn shortcut_keys(&self, action: &str) -> Vec<String> {
        self.shortcut_bindings
            .get(action)
            .into_iter()
            .chain(self.shortcut_extras.get(action).into_iter().flatten())
            .cloned()
            .collect()
    }

    /// The keys for the tooltip of a button. Two are enough to learn.
    pub fn shortcut_hint(&self, action: &str) -> Vec<String> {
        let mut keys = self.shortcut_keys(action);
        keys.truncate(2);
        keys
    }

    /// The action a key starts.
    pub fn shortcut_owner(&self, chord: &str) -> Option<&str> {
        self.shortcut_bindings
            .iter()
            .find_map(|(action, key)| (key == chord).then_some(action.as_str()))
            .or_else(|| {
                self.shortcut_extras.iter().find_map(|(action, keys)| {
                    keys.iter()
                        .any(|key| key == chord)
                        .then_some(action.as_str())
                })
            })
    }

    pub fn label(&self, key: &str) -> SharedString {
        key.split('.')
            .try_fold(self.labels.as_ref(), |value, part| value.get(part))
            .and_then(Value::as_str)
            .unwrap_or_else(|| key.rsplit('.').next().unwrap_or_default())
            .to_owned()
            .into()
    }
}

#[derive(Clone, Debug)]
pub(super) struct NamedItem {
    pub name: String,
}

#[derive(Clone, Debug)]
pub(super) struct HistoryEntry {
    pub name: String,
    pub position: f64,
    pub duration: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MediaPanel {
    Speed,
    Tracks,
    Loop,
    View,
    Bookmarks,
    Equalizer,
}

#[derive(Clone, Debug)]
pub(super) struct Speed {
    pub value: f64,
    pub label: String,
}

#[derive(Clone, Debug)]
pub(super) struct LoopMode {
    pub mode: String,
    pub label: String,
    pub description: String,
}

#[derive(Clone, Debug)]
pub(super) struct Theme {
    pub bundle: Arc<sassy_plugin_runtime::theme::ThemeBundle>,
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug)]
pub(super) struct ContextMenu {
    pub position: MenuPosition,
    pub items: Vec<MenuItem>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum MenuPosition {
    Pointer { x: f32, y: f32 },
}

#[derive(Clone, Debug)]
pub(super) struct MenuItem {
    pub id: String,
    pub label: Option<String>,
    pub icon: Option<String>,
    pub shortcut: Option<String>,
    pub disabled: bool,
    pub divider: bool,
}

#[derive(Clone, Debug)]
pub(super) struct Shortcut {
    pub id: String,
    pub label: String,
    pub keys: Vec<String>,
}

#[derive(Clone, Debug)]
pub(super) struct Version {
    pub name: String,
    pub version: String,
    pub license: String,
    pub developer: String,
}

#[derive(Clone, Debug)]
pub(super) struct StreamDialog {
    pub error: Option<String>,
    pub history: Vec<NamedItem>,
}

/// How large the picture above the seek bar is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum PreviewSize {
    Small,
    #[default]
    Medium,
    Large,
    ExtraLarge,
}

impl PreviewSize {
    pub(super) const ALL: [Self; 4] = [Self::Small, Self::Medium, Self::Large, Self::ExtraLarge];

    pub(super) const fn id(self) -> &'static str {
        match self {
            Self::Small => "small",
            Self::Medium => "medium",
            Self::Large => "large",
            Self::ExtraLarge => "extraLarge",
        }
    }

    pub(super) fn parse(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|size| size.id() == id)
    }

    pub(super) const fn factor(self) -> f32 {
        match self {
            Self::Small => 0.65,
            Self::Medium => 0.85,
            Self::Large => 1.1,
            Self::ExtraLarge => 1.4,
        }
    }
}
