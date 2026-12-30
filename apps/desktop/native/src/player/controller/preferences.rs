#[cfg(windows)]
mod legacy_shortcuts;

use std::{collections::BTreeMap, path::PathBuf};

pub(super) const LAYOUT: &str = "emptyWindowLayout";
pub(super) const APPEARANCE: &str = "nativeThemeChoice";
pub(super) const ACCENT: &str = "accentOverride";
pub(super) const LANGUAGE: &str = "languageMode";
pub(super) const INCOGNITO: &str = "incognitoMode";
pub(super) const MOUSE: &str = "stageMouseBindings";
pub(super) const HIDE_DELAY: &str = "playbackControlsIdleSeconds";
pub(super) const QUIET_KEYBOARD: &str = "quietKeyboardControls";
pub(super) const AUTO_UPDATE: &str = "automaticUpdates";
/// The version of the last start, to notice an update.
pub(super) const LAST_VERSION: &str = "lastStartedVersion";
pub(super) const TIMELINE_PREVIEW: &str = "timelinePreview";
pub(super) const TIMELINE_PREVIEW_SIZE: &str = "timelinePreviewSize";
pub(super) const TITLEBAR_OPACITY: &str = "titlebarOpacity";
pub(super) const TRANSPORT_OPACITY: &str = "transportOpacity";
pub(super) const SHORTCUTS: &str = "nativeShortcutBindings";
/// Further keys of the same actions. The first key stays in `SHORTCUTS`.
pub(super) const SHORTCUT_EXTRAS: &str = "nativeShortcutExtras";
pub(super) const FAVORITE_DIRECTORIES: &str = "mediaFavoriteDirectories";
pub(super) const FAVORITE_MEDIA: &str = "mediaFavoriteFiles";
pub(super) const LAST_MEDIA_DIRECTORY: &str = "lastMediaBrowserDirectory";
pub(super) const MEDIA_BROWSER_OPTIONS: &str = "mediaBrowserOptions";
pub(super) const PLUGIN_DATA: &str = "nativePluginPreferences";
pub(super) const PLUGIN_ENABLEMENT: &str = "nativePluginEnablement";
pub(super) const PLUGIN_PLAYBACK_CONTROLS: &str = "nativePluginPlaybackControls";
pub(super) const TOOLBAR_ORDER: &str = "playbackToolbarOrder";
pub(super) const MENU_ORDER: &str = "playerMenuOrder";
pub(super) const SETTINGS_WINDOW: &str = "settingsWindow";
pub(super) const MENU: &str = "playerMenuOverrides";
pub(super) const NATIVE_PLAYBACK_CONTROLS: &str = "hiddenNativePlaybackControls";
pub(super) const EXPORT_QUEUE: &str = "nativeVideoExportQueue";
pub(super) const CAPTURE_OPTIONS: &str = "nativeCaptureOptions";
pub(super) const PICTURE: &str = "nativePicture";
pub(super) const SOUND: &str = "nativeSound";
pub(super) const SUBTITLE_STYLE: &str = "nativeSubtitleStyle";
pub(super) const FRAME_GENERATION_RESOLUTION: &str = "nativeFrameGenerationResolution";
pub(super) const NEURAL_RENDERING: &str = "nativeNeuralRendering";
pub(super) const COMPUTE_GPUS: &str = "nativeComputeGpus";
pub(super) const DEFAULT_TITLEBAR_OPACITY: f64 = 0.60;
pub(super) const DEFAULT_TRANSPORT_OPACITY: f64 = 0.88;

const FIT_WINDOW: (&str, &str) = ("fitWindowToVideo", "Ctrl+H");

const MONITOR: (&str, &str) = ("performanceMonitor", "Ctrl+Shift+P");
const SPEED_DOWN: (&str, &str) = ("speedDown", "X");
const SPEED_UP: (&str, &str) = ("speedUp", "C");
const SPEED_RESET: (&str, &str) = ("speedReset", "Z");
const STOP: (&str, &str) = ("stopPlayback", "Ctrl+Space");
// Actions added after the first native release, absent from older profiles.
const LATER_ACTIONS: [(&str, &str); 6] =
    [FIT_WINDOW, MONITOR, SPEED_DOWN, SPEED_UP, SPEED_RESET, STOP];
const PICTURE_AND_MARKS: [(&str, &str); 32] = [
    ("cycleAudio", "A"),
    ("cycleSubtitles", "S"),
    ("subtitleEarlier", ";"),
    ("subtitleLater", "'"),
    ("audioEarlier", "["),
    ("audioLater", "]"),
    ("toggleBookmarks", "B"),
    ("addBookmark", "Ctrl+B"),
    ("loopStart", "I"),
    ("loopEnd", "O"),
    ("clearLoop", "Alt+X"),
    ("toggleSections", "Alt+L"),
    ("previousSection", "Shift+J"),
    ("nextSection", "Shift+L"),
    ("undoSection", "Alt+Z"),
    ("takeScreenshot", "Ctrl+E"),
    ("pictureInPicture", "Ctrl+P"),
    ("toggleView", "V"),
    ("cycleAspect", "Shift+A"),
    ("rotateVideo", "Shift+R"),
    ("zoomIn", "Ctrl+="),
    ("zoomOut", "Ctrl+-"),
    ("resetView", "Shift+Z"),
    ("previousItem", "PageUp"),
    ("nextItem", "PageDown"),
    ("skipBack", "J"),
    ("skipAhead", "L"),
    ("seekBackwardLong", "Ctrl+ArrowLeft"),
    ("seekForwardLong", "Ctrl+ArrowRight"),
    ("toggleMute", "M"),
    ("searchHistory", "Ctrl+F"),
    ("toggleEqualizer", "E"),
];

// Saved next to the bindings once they follow the defaults of version 3.10.2.
const MOVED: &str = "defaults:3.10.2";
/// Action, its old default and the key it has now.
const MOVES: [(&str, &str, &str); 5] = [
    ("toggleFullscreen", "Enter", "F"),
    ("frameBackward", "D", ","),
    ("frameForward", "F", "."),
    ("subtitleEarlier", ",", ";"),
    ("subtitleLater", ".", "'"),
];

/// Give an older profile the new default keys. Keys the viewer chose stay.
fn move_defaults(stored: &mut BTreeMap<String, Option<String>>) {
    if stored.contains_key(MOVED) {
        return;
    }
    let moves: Vec<_> = MOVES
        .into_iter()
        .filter(|(action, old, _)| stored.get(*action).and_then(Option::as_deref) == Some(old))
        .collect();
    for (action, _, _) in &moves {
        stored.insert((*action).into(), None);
    }
    for (action, old, new) in moves {
        let chord = [new, old].into_iter().find(|chord| {
            !stored
                .values()
                .any(|value| value.as_deref() == Some(*chord))
        });
        stored.insert(action.into(), chord.map(str::to_owned));
    }
}

fn later_actions() -> impl Iterator<Item = (&'static str, &'static str)> {
    LATER_ACTIONS.into_iter().chain(PICTURE_AND_MARKS)
}

const FIRST_CHORDS: [(&str, &str); 19 + 2 * cfg!(all(windows, target_arch = "x86_64")) as usize] = [
    MONITOR,
    #[cfg(all(windows, target_arch = "x86_64"))]
    ("toggleFrameGeneration", ""),
    #[cfg(all(windows, target_arch = "x86_64"))]
    ("toggleNeuralRendering", ""),
    ("openMedia", "Ctrl+O"),
    ("togglePlayback", "Space"),
    ("restart", "R"),
    STOP,
    ("togglePlaylist", "P"),
    ("seekBackward", "ArrowLeft"),
    ("seekForward", "ArrowRight"),
    ("frameBackward", ","),
    ("frameForward", "."),
    SPEED_DOWN,
    SPEED_UP,
    SPEED_RESET,
    ("volumeDown", "ArrowDown"),
    ("volumeUp", "ArrowUp"),
    ("toggleFullscreen", "F"),
    FIT_WINDOW,
    ("toggleAlwaysOnTop", "\\"),
    ("openSettings", "Ctrl+,"),
];

/// Every configurable action in the order the settings page lists them.
pub(super) fn all_chords() -> impl Iterator<Item = (&'static str, &'static str)> {
    FIRST_CHORDS.into_iter().chain(PICTURE_AND_MARKS)
}

pub(super) fn default_chords() -> BTreeMap<String, String> {
    all_chords()
        .filter(|(_, chord)| !chord.is_empty())
        .map(|(action, chord)| (action.to_owned(), chord.to_owned()))
        .collect()
}

/// Keys that people know from other players, next to the first one.
const SECOND_KEYS: [(&str, &[&str]); 4] = [
    ("toggleFullscreen", &["Enter", "F11"]),
    ("togglePlayback", &["K"]),
    LATER_SECOND_KEYS[0],
    LATER_SECOND_KEYS[1],
];
/// Added after people could already save their own second keys.
const LATER_SECOND_KEYS: [(&str, &[&str]); 2] = [
    ("previousItem", &["Alt+ArrowLeft"]),
    ("nextItem", &["Alt+ArrowRight"]),
];
/// Saved next to the second keys once they include the later ones, so a key
/// that someone removes stays removed.
const SECOND_KEYS_MARK: &str = "defaults:alt-arrows";

pub(super) type Extras = BTreeMap<String, Vec<String>>;

pub(super) fn default_extras() -> Extras {
    SECOND_KEYS
        .into_iter()
        .map(|(action, keys)| {
            let keys = keys.iter().map(|key| (*key).to_owned()).collect();
            (action.to_owned(), keys)
        })
        .collect()
}

/// One key does one thing. First keys win, and only an action that has a first
/// key can have more of them.
pub(super) fn tidy_extras(bindings: &BTreeMap<String, String>, extras: &mut Extras) {
    let mut used: std::collections::HashSet<String> = bindings.values().cloned().collect();
    extras.retain(|action, keys| {
        keys.retain(|key| bindings.contains_key(action) && used.insert(key.clone()));
        !keys.is_empty()
    });
}

pub(super) fn load_extras(stored: Option<&String>, bindings: &BTreeMap<String, String>) -> Extras {
    let mut extras = stored
        .and_then(|value| serde_json::from_str(value).ok())
        .unwrap_or_else(default_extras);
    if extras.remove(SECOND_KEYS_MARK).is_none() {
        for (action, keys) in LATER_SECOND_KEYS {
            for key in keys {
                let used = extras.values().flatten().any(|used| used == key);
                if !used {
                    extras
                        .entry(action.to_owned())
                        .or_default()
                        .push((*key).to_owned());
                }
            }
        }
    }
    tidy_extras(bindings, &mut extras);
    extras
}

pub(super) fn encode_extras(extras: &Extras) -> serde_json::Result<String> {
    let mut stored = extras.clone();
    stored.insert(SECOND_KEYS_MARK.to_owned(), Vec::new());
    serde_json::to_string(&stored)
}

fn decode_chords(value: &str) -> BTreeMap<String, String> {
    let Ok(mut stored) = serde_json::from_str::<BTreeMap<String, Option<String>>>(value) else {
        return default_chords();
    };
    move_defaults(&mut stored);
    for (action, chord) in later_actions() {
        // Older native profiles have no entry for the new action. A saved null is an explicit unbind.
        if !stored.contains_key(action)
            && !stored.values().any(|value| value.as_deref() == Some(chord))
        {
            stored.insert(action.to_owned(), Some(chord.to_owned()));
        }
    }
    stored
        .into_iter()
        .filter_map(|(action, chord)| chord.map(|chord| (action, chord)))
        .collect()
}

fn encode_chords(bindings: &BTreeMap<String, String>) -> serde_json::Result<String> {
    let mut stored: BTreeMap<_, _> = bindings
        .iter()
        .map(|(action, chord)| (action.as_str(), Some(chord.as_str())))
        .collect();
    for (action, _) in later_actions() {
        stored.entry(action).or_insert(None);
    }
    stored.insert(MOVED, None);
    serde_json::to_string(&stored)
}

fn smoke_profile() -> Option<std::ffi::OsString> {
    let configured = std::env::var_os("SASSY_PLAYER_WINDOWS_SMOKE_PROFILE");
    #[cfg(windows)]
    if configured.is_none() {
        // Explorer cannot forward test environment variables. The full path
        // is still checked against this user's data directory at startup.
        let mut args = std::env::args_os().skip(1);
        if args.next()?.to_str()? == "--mcp-launch" {
            let path = PathBuf::from(args.next()?);
            let folder = path.parent()?.file_name()?.to_str()?;
            return sassy_control::smoke_suffix(folder).map(Into::into);
        }
    }
    configured
}

pub(super) fn storage_directory() -> PathBuf {
    let profile = match smoke_profile() {
        Some(value) => match value.to_str() {
            Some(name)
                if !name.is_empty()
                    && name != "1"
                    && name.bytes().all(|byte| {
                        byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_')
                    }) =>
            {
                format!("dev.sassyplayer.gpui-smoke-{name}")
            }
            _ => "dev.sassyplayer.gpui-smoke".to_owned(),
        },
        None if cfg!(target_os = "macos") => "dev.sassyplayer.desktop".to_owned(),
        None => "dev.sassyplayer.app".to_owned(),
    };
    #[cfg(windows)]
    let data = std::env::var_os("APPDATA")
        .or_else(|| std::env::var_os("LOCALAPPDATA"))
        .map(PathBuf::from);
    #[cfg(unix)]
    let data = dirs::data_dir();
    data.unwrap_or_else(std::env::temp_dir)
        .join(profile)
        .join("storage")
}

pub(super) struct Preferences {
    path: PathBuf,
    // Refresh the settings index only on configuration edits, never on playback ticks.
    revision: u64,
    pub(super) pending: BTreeMap<&'static str, Option<String>>,
}

impl Preferences {
    pub(super) fn new(path: PathBuf) -> Self {
        Self {
            path,
            revision: 0,
            pending: BTreeMap::new(),
        }
    }

    pub(super) fn read(&self) -> anyhow::Result<BTreeMap<&'static str, String>> {
        sassy_storage::settings(
            &self.path,
            [
                ACCENT,
                APPEARANCE,
                LAYOUT,
                LANGUAGE,
                INCOGNITO,
                QUIET_KEYBOARD,
                MOUSE,
                HIDE_DELAY,
                TIMELINE_PREVIEW,
                AUTO_UPDATE,
                LAST_VERSION,
                TIMELINE_PREVIEW_SIZE,
                TITLEBAR_OPACITY,
                TRANSPORT_OPACITY,
                SHORTCUTS,
                SHORTCUT_EXTRAS,
                FAVORITE_DIRECTORIES,
                FAVORITE_MEDIA,
                LAST_MEDIA_DIRECTORY,
                MEDIA_BROWSER_OPTIONS,
                PLUGIN_ENABLEMENT,
                PLUGIN_DATA,
                PLUGIN_PLAYBACK_CONTROLS,
                MENU,
                TOOLBAR_ORDER,
                MENU_ORDER,
                SETTINGS_WINDOW,
                NATIVE_PLAYBACK_CONTROLS,
                EXPORT_QUEUE,
                CAPTURE_OPTIONS,
                PICTURE,
                SOUND,
                SUBTITLE_STYLE,
                FRAME_GENERATION_RESOLUTION,
                NEURAL_RENDERING,
                COMPUTE_GPUS,
            ],
        )
    }

    pub(super) fn set(&mut self, key: &'static str, value: Option<String>) {
        if !matches!(
            key,
            SETTINGS_WINDOW
                | EXPORT_QUEUE
                | LAST_MEDIA_DIRECTORY
                | MEDIA_BROWSER_OPTIONS
                | FAVORITE_DIRECTORIES
                | FAVORITE_MEDIA
        ) {
            self.revision = self.revision.wrapping_add(1);
        }
        self.pending.insert(key, value);
    }

    pub(super) fn revision(&self) -> u64 {
        self.revision
    }

    pub(super) fn load_shortcuts(&self, stored: Option<&str>) -> BTreeMap<String, String> {
        if let Some(value) = stored {
            return decode_chords(value);
        }
        #[cfg(windows)]
        if smoke_profile().is_none()
            && let Some(path) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
        {
            let source = path.join(r"dev.sassyplayer.app\EBWebView\Default\Local Storage\leveldb");
            match legacy_shortcuts::read(&source) {
                Ok(Some(bindings)) => match self.store_imported_shortcuts(&bindings) {
                    Ok(effective) => return effective,
                    Err(error) => {
                        eprintln!("Sassy Player shortcut migration: {error:#}");
                        return bindings;
                    }
                },
                Ok(None) => {}
                Err(error) => eprintln!("Sassy Player shortcut migration: {error:#}"),
            }
        }
        default_chords()
    }

    pub(super) fn save_shortcuts(
        &mut self,
        bindings: &BTreeMap<String, String>,
    ) -> serde_json::Result<()> {
        self.set(SHORTCUTS, Some(encode_chords(bindings)?));
        Ok(())
    }

    #[cfg(windows)]
    fn store_imported_shortcuts(
        &self,
        bindings: &BTreeMap<String, String>,
    ) -> anyhow::Result<BTreeMap<String, String>> {
        let existing =
            sassy_storage::insert_if_missing(&self.path, SHORTCUTS, &encode_chords(bindings)?)?;
        Ok(existing
            .as_deref()
            .map(decode_chords)
            .unwrap_or_else(|| bindings.clone()))
    }

    pub(super) fn flush(&mut self) -> anyhow::Result<()> {
        sassy_storage::write_settings(&self.path, &mut self.pending)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_shortcuts_round_trip_and_reset_without_changing_native_defaults() {
        let mut bindings = default_chords();
        let id = "plugin:example.inspector:inspect";
        bindings.insert(id.into(), "Ctrl+Shift+I".into());
        assert_eq!(decode_chords(&encode_chords(&bindings).unwrap()), bindings);
        assert!(!default_chords().contains_key(id));
    }

    #[test]
    fn performance_monitor_preserves_shortcut_conflicts_and_explicit_unbinds() {
        assert_eq!(default_chords()[MONITOR.0], MONITOR.1);
        assert_eq!(decode_chords("{}")[MONITOR.0], MONITOR.1);
        let conflict = decode_chords(r#"{"openMedia":"Ctrl+Shift+P"}"#);
        assert!(!conflict.contains_key(MONITOR.0));
        let mut reset = default_chords();
        reset.remove(MONITOR.0);
        assert_eq!(decode_chords(&encode_chords(&reset).unwrap()), reset);
    }

    #[test]
    fn supplies_the_new_fit_shortcut_to_existing_profiles() {
        let chords = decode_chords(r#"{"openMedia":"Ctrl+M"}"#);
        assert_eq!(chords["openMedia"], "Ctrl+M");
        assert_eq!(chords[FIT_WINDOW.0], FIT_WINDOW.1);
        assert_eq!(decode_chords("{}")[FIT_WINDOW.0], FIT_WINDOW.1);
    }

    #[test]
    fn older_profiles_get_the_new_keys_once_and_keep_their_own() {
        let old = r#"{"toggleFullscreen":"Enter","frameBackward":"D","frameForward":"F","subtitleEarlier":",","subtitleLater":"."}"#;
        let moved = decode_chords(old);
        for (action, _, new) in MOVES {
            assert_eq!(moved[action], new);
        }
        // Choosing an old key again later is respected.
        let mut chosen = moved.clone();
        chosen.insert("toggleFullscreen".into(), "Enter".into());
        assert_eq!(decode_chords(&encode_chords(&chosen).unwrap()), chosen);
        // A key that already does something else keeps doing it.
        let custom = decode_chords(
            r#"{"restart":"F","toggleFullscreen":"Enter","frameForward":"K","subtitleLater":"."}"#,
        );
        assert_eq!(custom["restart"], "F");
        assert_eq!(custom["toggleFullscreen"], "Enter");
        assert_eq!(custom["frameForward"], "K");
        assert_eq!(custom["subtitleLater"], "'");
    }

    #[test]
    fn stop_reaches_older_profiles_and_stays_removed() {
        assert_eq!(
            decode_chords(r#"{"togglePlayback":"Space"}"#)[STOP.0],
            STOP.1
        );
        let mut chords = default_chords();
        chords.remove(STOP.0);
        let saved = encode_chords(&chords).unwrap();
        assert!(!decode_chords(&saved).contains_key(STOP.0));
    }

    #[test]
    fn default_chords_are_unique_and_leave_customised_keys_alone() {
        let chords = default_chords();
        let mut keys: Vec<_> = chords.values().collect();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), chords.len());
        // The second keys do not clash with them either.
        assert_eq!(load_extras(None, &chords), default_extras());
        let custom = decode_chords(r#"{"togglePlaylist":"S"}"#);
        assert_eq!(custom["togglePlaylist"], "S");
        assert!(!custom.contains_key("cycleSubtitles"));
        assert_eq!(custom["cycleAudio"], "A");
    }

    #[test]
    fn second_keys_never_take_a_key_that_is_in_use() {
        let mut chords = default_chords();
        chords.insert("restart".into(), "K".into());
        let extras = load_extras(None, &chords);
        assert!(!extras.contains_key("togglePlayback"));
        assert_eq!(extras["toggleFullscreen"], ["Enter", "F11"]);
        // Without a first key the others are off as well.
        chords.remove("toggleFullscreen");
        assert!(!load_extras(None, &chords).contains_key("toggleFullscreen"));
        // Alt and an arrow reach people who already chose their own keys.
        let own = load_extras(Some(&r#"{"restart":["F4"]}"#.to_owned()), &default_chords());
        assert_eq!(own["restart"], ["F4"]);
        assert_eq!(own["previousItem"], ["Alt+ArrowLeft"]);
        assert_eq!(own["nextItem"], ["Alt+ArrowRight"]);
        // A key that does something else keeps doing it, and removed is removed.
        let taken = r#"{"restart":["Alt+ArrowLeft"]}"#.to_owned();
        assert!(!load_extras(Some(&taken), &default_chords()).contains_key("previousItem"));
        let mut less = default_extras();
        less.remove("nextItem");
        let saved = encode_extras(&less).unwrap();
        assert_eq!(load_extras(Some(&saved), &default_chords()), less);
        let saved = r#"{"openMedia":["F2","F2","Space"]}"#.to_owned();
        assert_eq!(load_extras(Some(&saved), &chords)["openMedia"], ["F2"]);
    }

    #[test]
    fn keeps_conflicting_and_explicitly_unbound_fit_shortcuts() {
        let chords = decode_chords(r#"{"openMedia":"Ctrl+H"}"#);
        assert!(!chords.contains_key(FIT_WINDOW.0));
        assert_eq!(chords["openMedia"], FIT_WINDOW.1);

        let mut chords = default_chords();
        chords.remove(FIT_WINDOW.0);
        let saved = encode_chords(&chords).unwrap();
        assert_eq!(decode_chords(&saved), chords);
    }
}
