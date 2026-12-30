use std::{collections::BTreeSet, sync::Arc};

use gpui::Pixels;

use super::{
    ui_state::{MediaPanel, UiState},
    window_layout::COMPACT_WIDTH,
};

pub(super) struct PluginButton {
    pub key: String,
    pub plugin: String,
    pub label: String,
    pub glyph: gpui::SharedString,
    pub visible: bool,
    pub default_visible: bool,
    pub enabled: bool,
}

/// An order only ranks known items inside their existing group. Visibility and
/// the availability of plugin commands are always decided by the host.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Order(Arc<Vec<String>>);

impl Order {
    pub(super) fn restore(value: Option<&String>) -> Self {
        let mut ids: Vec<String> = value
            .and_then(|v| serde_json::from_str(v).ok())
            .unwrap_or_default();
        let mut seen = BTreeSet::new();
        ids.retain(|id| !id.is_empty() && seen.insert(id.clone()));
        Self(Arc::new(ids))
    }

    pub(super) fn save(&self) -> Option<String> {
        (!self.0.is_empty()).then(|| serde_json::to_string(&*self.0).expect("layout item IDs"))
    }

    pub(super) fn rank(&self, key: &str) -> usize {
        self.0.iter().position(|id| id == key).unwrap_or(usize::MAX)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Reorder just the visible slots. Hidden and temporarily unavailable
    /// entries keep their place, including when a plugin is re-enabled.
    pub(super) fn moved(
        &self,
        defaults: &[&str],
        visible: &[&str],
        from: &str,
        to: &str,
    ) -> Option<Self> {
        let start = visible.iter().position(|id| *id == from)?;
        let end = visible.iter().position(|id| *id == to)?;
        if start == end {
            return None;
        }
        let mut moved = visible.to_vec();
        moved.remove(start);
        moved.insert(end, from);
        let mut ids = (*self.0).clone();
        for &id in defaults {
            if !ids.iter().any(|other| other == id) {
                ids.push(id.to_owned());
            }
        }
        let slots = ids.iter_mut().filter(|id| visible.contains(&id.as_str()));
        for (slot, next) in slots.zip(moved) {
            *slot = next.to_owned();
        }
        // Do not discard slots around a plugin that is temporarily missing.
        let plugin = |id: &str| id.starts_with("plugin:") || id.starts_with("group:");
        let missing_plugin = defaults.iter().any(|id| plugin(id))
            && ids
                .iter()
                .any(|id| plugin(id) && !defaults.contains(&id.as_str()));
        if !missing_plugin
            && ids
                .iter()
                .map(String::as_str)
                .filter(|id| defaults.contains(id))
                .eq(defaults.iter().copied())
        {
            ids.retain(|id| !defaults.contains(&id.as_str()));
        }
        Some(Self(Arc::new(ids)))
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum NativePlaybackControl {
    Open,
    Volume,
    Speed,
    Loop,
    Stop,
    Decode,
    Equalizer,
    Previous,
    SeekBack,
    SeekForward,
    Next,
    Tracks,
    Bookmarks,
    Screenshot,
    View,
    PictureInPicture,
    Playlist,
    Fullscreen,
}

/// The bar has three zones. The left one sets up the session, the middle one
/// moves through the video and the right one changes what is on screen.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(super) enum ControlPosition {
    Leading,
    BeforePlay,
    AfterPlay,
    Tail,
}

impl NativePlaybackControl {
    pub(super) const ALL: [Self; 18] = [
        Self::Open,
        Self::Volume,
        Self::Speed,
        Self::Loop,
        Self::Stop,
        Self::Decode,
        Self::Equalizer,
        Self::Previous,
        Self::SeekBack,
        Self::SeekForward,
        Self::Next,
        Self::Tracks,
        Self::Bookmarks,
        Self::Screenshot,
        Self::View,
        Self::PictureInPicture,
        Self::Playlist,
        Self::Fullscreen,
    ];

    pub(super) fn from_action(action: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|control| control.action() == action)
    }

    pub(super) fn action(self) -> &'static str {
        match self {
            Self::Open => "openMedia",
            Self::Previous => "previous",
            Self::Next => "next",
            Self::SeekBack => "seekBack",
            Self::SeekForward => "seekAhead",
            Self::Stop => "stopPlayback",
            Self::Loop => "toggleLoop",
            Self::Volume => "toggleMute",
            Self::Speed => "toggleSpeed",
            Self::Decode => "toggleDecode",
            Self::Equalizer => "toggleEqualizer",
            Self::Tracks => "toggleTracks",
            Self::Bookmarks => "toggleBookmarks",
            Self::Screenshot => "takeScreenshot",
            Self::View => "toggleView",
            Self::PictureInPicture => "pictureInPicture",
            Self::Playlist => "togglePlaylist",
            Self::Fullscreen => "toggleFullscreen",
        }
    }

    /// The keyboard action that does the same.
    pub(super) fn shortcut(self) -> &'static str {
        match self {
            Self::Previous => "previousItem",
            Self::Next => "nextItem",
            Self::SeekBack => "skipBack",
            Self::SeekForward => "skipAhead",
            _ => self.action(),
        }
    }

    pub(super) fn position(self) -> ControlPosition {
        match self {
            Self::Open
            | Self::Volume
            | Self::Speed
            | Self::Loop
            | Self::Stop
            | Self::Decode
            | Self::Equalizer => ControlPosition::Leading,
            Self::Previous | Self::SeekBack => ControlPosition::BeforePlay,
            Self::SeekForward | Self::Next => ControlPosition::AfterPlay,
            Self::Tracks
            | Self::Bookmarks
            | Self::Screenshot
            | Self::View
            | Self::PictureInPicture
            | Self::Playlist
            | Self::Fullscreen => ControlPosition::Tail,
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Open => "controls.openMedia",
            Self::Previous => "controls.previousVideo",
            Self::Next => "controls.nextVideo",
            Self::SeekBack => "controls.back10",
            Self::SeekForward => "controls.forward10",
            Self::Stop => "controls.stop",
            Self::Loop => "controls.openLoopMode",
            Self::Volume => "controls.volume",
            Self::Speed => "controls.openPlaybackSpeed",
            Self::Decode => "settings.toolbar.decode",
            Self::Equalizer => "sound.equalizer",
            Self::Tracks => "controls.openTracks",
            Self::Bookmarks => "controls.bookmarks",
            Self::Screenshot => "plugins.captureTakeScreenshot",
            Self::View => "controls.pictureView",
            Self::PictureInPicture => "controls.pictureInPicture",
            Self::Playlist => "contextMenu.playlist",
            Self::Fullscreen => "contextMenu.fullscreen",
        }
    }

    pub(super) fn glyph(self) -> &'static str {
        match self {
            Self::Open => "openMedia",
            Self::Previous => "previous",
            Self::Next => "next",
            Self::SeekBack => "back10",
            Self::SeekForward => "forward10",
            Self::Stop => "stop",
            Self::Loop => "repeat",
            Self::Volume => "volumeHigh",
            Self::Speed => "speed",
            Self::Decode => "decodeHardware",
            Self::Equalizer => "equalizer",
            Self::Tracks => "subtitles",
            Self::Bookmarks => "bookmark",
            Self::Screenshot => "camera",
            Self::View => "pictureView",
            Self::PictureInPicture => "pictureInPicture",
            Self::Playlist => "list",
            Self::Fullscreen => "fullscreen",
        }
    }

    pub(super) fn presentation(
        self,
        ui: &UiState,
        fullscreen: bool,
    ) -> (&'static str, &'static str, bool) {
        match self {
            Self::Loop => (
                self.label(),
                self.glyph(),
                ui.panel == Some(MediaPanel::Loop) || ui.section_loop,
            ),
            Self::Volume if ui.muted => ("controls.unmute", "volumeMuted", false),
            Self::Volume => ("controls.mute", self.glyph(), false),
            Self::Speed => (
                self.label(),
                self.glyph(),
                ui.panel == Some(MediaPanel::Speed),
            ),
            Self::Decode if ui.software_decode => {
                ("hardware.switchToHardware", "decodeHardware", false)
            }
            Self::Decode => ("hardware.switchToSoftware", "decodeSoftware", false),
            Self::Tracks => (
                self.label(),
                self.glyph(),
                ui.panel == Some(MediaPanel::Tracks),
            ),
            Self::Equalizer => (
                self.label(),
                self.glyph(),
                ui.panel == Some(MediaPanel::Equalizer),
            ),
            Self::Bookmarks => (
                self.label(),
                self.glyph(),
                ui.panel == Some(MediaPanel::Bookmarks),
            ),
            Self::View => (
                self.label(),
                self.glyph(),
                ui.panel == Some(MediaPanel::View),
            ),
            Self::Playlist => (
                if ui.playlist {
                    "controls.hidePlaylist"
                } else {
                    "controls.showPlaylist"
                },
                self.glyph(),
                ui.playlist,
            ),
            Self::Fullscreen if fullscreen => ("controls.exitFullscreen", "exitFullscreen", true),
            _ => (self.label(), self.glyph(), false),
        }
    }

    pub(super) fn enabled(self, ui: &UiState, picker_open: bool) -> bool {
        match self {
            Self::Open => !picker_open,
            Self::Previous => ui.queued_previous,
            Self::Next => ui.queued_next,
            Self::Stop | Self::Bookmarks | Self::SeekBack | Self::SeekForward => ui.loaded,
            Self::Screenshot | Self::View | Self::PictureInPicture => ui.loaded && !ui.audio_only,
            _ => true,
        }
    }

    /// Technical or rare actions live in More, so the bar stays easy to read.
    fn rare(self) -> bool {
        matches!(self, Self::Stop | Self::Decode | Self::Equalizer)
    }

    fn inline_on_compact(self) -> bool {
        matches!(
            self,
            Self::Previous
                | Self::SeekBack
                | Self::SeekForward
                | Self::Next
                | Self::Volume
                | Self::Tracks
                | Self::Fullscreen
        )
    }

    /// Handy but never essential: plugins and every other control come first
    /// when the bar runs out of room.
    fn extra(self) -> bool {
        matches!(
            self,
            Self::Bookmarks | Self::Screenshot | Self::View | Self::PictureInPicture
        )
    }

    /// The lowest value moves into More first when the bar runs out of room.
    /// Moving through the video always stays within reach.
    fn priority(self) -> u8 {
        match self {
            Self::View => 0,
            Self::Screenshot => 1,
            Self::Bookmarks => 2,
            Self::PictureInPicture => 3,
            Self::Loop => 4,
            Self::Open => 5,
            Self::Speed => 6,
            Self::Playlist => 7,
            Self::Tracks => 8,
            Self::Volume => 9,
            Self::Fullscreen => 10,
            _ => 11,
        }
    }
}

/// Every button has the same footprint, so the row keeps one rhythm.
pub(super) const BUTTON: f32 = 38.;
const COMPACT_BUTTON: f32 = 36.;
/// Play is the one action everybody needs, so it is the largest target.
const PLAY_BUTTON: f32 = 58.;
const COMPACT_PLAY_BUTTON: f32 = 50.;

pub(super) struct PlaybackToolbarLayout {
    pub compact: bool,
    pub gap: f32,
    pub button: f32,
    pub play: f32,
    strip: Vec<NativePlaybackControl>,
    pub native_overflow: Vec<NativePlaybackControl>,
    pub inline_plugin_count: usize,
    pub has_overflow: bool,
}

impl PlaybackToolbarLayout {
    pub(super) fn new(
        width: Pixels,
        hidden: &BTreeSet<NativePlaybackControl>,
        plugin_count: usize,
        order: &Order,
    ) -> Self {
        let compact = width < COMPACT_WIDTH;
        let width = f32::from(width);
        let gap = if width < 660. { 2. } else { 6. };
        let button = if compact { COMPACT_BUTTON } else { BUTTON };
        let content_width = width - 2. * if compact { 10. } else { 24. };
        let play = if compact {
            COMPACT_PLAY_BUTTON
        } else {
            PLAY_BUTTON
        };
        // Play is always there. The two gaps between the zones need air too.
        let room = content_width - play - gap - if compact { 0. } else { 24. };
        let slots = (room / (button + gap)).max(0.) as usize;
        let mut strip = Vec::new();
        let mut native_overflow = Vec::new();
        let mut controls = NativePlaybackControl::ALL;
        if !order.0.is_empty() {
            controls.sort_by_key(|c| (c.position(), order.rank(c.action())));
        }
        for control in controls {
            if hidden.contains(&control) {
                continue;
            }
            if control.rare() || compact && !control.inline_on_compact() {
                native_overflow.push(control);
            } else {
                strip.push(control);
            }
        }
        let has_overflow = !native_overflow.is_empty() || strip.len() + plugin_count > slots;
        let direct = slots.saturating_sub(usize::from(has_overflow));
        let mut moved = Vec::new();
        let mut drop_lowest = |strip: &mut Vec<NativePlaybackControl>, extras: bool| {
            let lowest = (0..strip.len())
                .filter(|&i| !extras || strip[i].extra())
                .min_by_key(|&i| strip[i].priority());
            if let Some(index) = lowest {
                moved.push(strip.remove(index));
            }
            lowest.is_some()
        };
        // Extras make room for plugins, everything else for the window.
        while strip.len() + plugin_count > direct && drop_lowest(&mut strip, true) {}
        while strip.len() > direct && drop_lowest(&mut strip, false) {}
        moved.sort();
        moved.append(&mut native_overflow);
        Self {
            compact,
            gap,
            button,
            play,
            inline_plugin_count: (direct - strip.len().min(direct)).min(plugin_count),
            strip,
            native_overflow: moved,
            has_overflow,
        }
    }

    /// Free space between the left buttons and the middle of the bar.
    pub(super) fn leading_room(&self, width: Pixels) -> f32 {
        let content = f32::from(width) - 2. * if self.compact { 10. } else { 24. };
        let row = |position| self.controls_at(position).count() as f32 * (self.button + self.gap);
        let middle = self.play + row(ControlPosition::BeforePlay) + row(ControlPosition::AfterPlay);
        // The speed label is wider than a symbol.
        let label = if self.strip.contains(&NativePlaybackControl::Speed) {
            16.
        } else {
            0.
        };
        (content - middle) / 2. - row(ControlPosition::Leading) - self.gap - label
    }

    pub(super) fn holds(&self, control: NativePlaybackControl) -> bool {
        self.strip.contains(&control)
    }

    pub(super) fn controls_at(
        &self,
        position: ControlPosition,
    ) -> impl Iterator<Item = NativePlaybackControl> + '_ {
        self.strip
            .iter()
            .copied()
            .filter(move |control| control.position() == position)
    }
}

#[cfg(test)]
mod tests {
    use gpui::px;

    use super::*;

    #[test]
    fn moving_through_the_video_stays_in_the_bar_at_every_width() {
        use NativePlaybackControl::*;
        for width in [320., 340., 400., 519., 520., 640., 820., 1100., 1600.] {
            for plugins in [0, 3] {
                let bar = PlaybackToolbarLayout::new(
                    px(width),
                    &BTreeSet::new(),
                    plugins,
                    &Order::default(),
                );
                let at = |position| bar.controls_at(position).collect::<Vec<_>>();
                assert_eq!(
                    at(ControlPosition::BeforePlay),
                    [Previous, SeekBack],
                    "{width}"
                );
                assert_eq!(
                    at(ControlPosition::AfterPlay),
                    [SeekForward, Next],
                    "{width}"
                );
                // Everything fits, and nothing is lost.
                let count = bar.strip.len() + bar.inline_plugin_count + 1;
                let used = bar.play + (bar.button + bar.gap) * count as f32;
                assert!(used <= width - 20., "{width}: {used}");
                assert_eq!(bar.strip.len() + bar.native_overflow.len(), ALL_COUNT);
            }
        }
    }

    const ALL_COUNT: usize = NativePlaybackControl::ALL.len();

    #[test]
    fn narrow_bars_keep_sound_and_fullscreen_before_secondary_controls() {
        use NativePlaybackControl::*;
        let tail = |width| {
            let bar = PlaybackToolbarLayout::new(px(width), &BTreeSet::new(), 0, &Order::default());
            assert!(bar.compact && bar.has_overflow);
            (
                bar.controls_at(ControlPosition::Leading)
                    .collect::<Vec<_>>(),
                bar.controls_at(ControlPosition::Tail).collect::<Vec<_>>(),
            )
        };
        assert_eq!(tail(400.), (vec![Volume], vec![Tracks, Fullscreen]));
        assert_eq!(tail(340.), (vec![Volume], vec![Fullscreen]));
        assert_eq!(tail(320.), (vec![], vec![Fullscreen]));
    }

    #[test]
    fn wide_windows_show_every_everyday_control_and_plugin() {
        use NativePlaybackControl::*;
        let bar = PlaybackToolbarLayout::new(px(1000.), &BTreeSet::new(), 2, &Order::default());
        assert_eq!(bar.native_overflow, [Stop, Decode, Equalizer]);
        assert_eq!(bar.inline_plugin_count, 2);
    }

    #[test]
    fn extras_make_room_for_plugins_and_hidden_buttons_free_space() {
        let bar = |hidden: BTreeSet<_>| {
            PlaybackToolbarLayout::new(px(760.), &hidden, 3, &Order::default())
        };
        let full = bar(BTreeSet::new());
        assert!(full.native_overflow.iter().any(|control| control.extra()));
        assert!(full.strip.contains(&NativePlaybackControl::Fullscreen));
        let freed = bar([NativePlaybackControl::Open, NativePlaybackControl::Loop].into());
        assert_eq!(freed.inline_plugin_count, 3);
        assert!(!freed.native_overflow.contains(&NativePlaybackControl::Open));
    }

    #[test]
    fn all_optional_controls_can_be_hidden_without_leaving_an_empty_overflow() {
        let hidden = NativePlaybackControl::ALL.into();
        let layout = PlaybackToolbarLayout::new(px(340.), &hidden, 0, &Order::default());
        assert!(!layout.has_overflow);
        assert!(layout.strip.is_empty());
    }

    #[test]
    fn restored_order_preserves_disabled_contributions_and_only_ranks_host_buttons() {
        let order = Order::restore(Some(
            &r#"["plugin:b","plugin:c","plugin:a","plugin:a",""]"#.to_owned(),
        ));
        let defaults = ["plugin:a", "plugin:b"];
        let reordered = order
            .moved(&defaults, &["plugin:b", "plugin:a"], "plugin:b", "plugin:a")
            .unwrap();
        assert_eq!(
            reordered.save().as_deref(),
            Some(r#"["plugin:a","plugin:c","plugin:b"]"#)
        );
        let full = PlaybackToolbarLayout::new(px(1000.), &BTreeSet::new(), 0, &reordered);
        assert_eq!(full.inline_plugin_count, 0);
        assert_eq!(Order::restore(Some(&"broken".to_owned())), Order::default());
    }
}
