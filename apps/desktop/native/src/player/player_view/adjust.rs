//! Keyboard and pointer adjustments of the current video: tracks, delays,
//! picture geometry and marked places. Every change is confirmed on screen.
use gpui::{Context, Pixels, Point, SharedString, Window};
use sassy_core::PlaybackCommand;
use sassy_media::Track;
use serde_json::{Value, json};

use super::PlayerView;
use crate::player::{
    controller::geometry::{ASPECTS, Geometry, Stage},
    panels::exact_time,
};

const DELAY_STEP: f64 = 0.1;
const ZOOM_STEP: f64 = 0.1;
const LONG_SEEK: f64 = 60.;

/// Actions that repeat while their key is held.
pub(super) fn repeats(action: &str) -> bool {
    matches!(
        action,
        "subtitleEarlier"
            | "subtitleLater"
            | "audioEarlier"
            | "audioLater"
            | "zoomIn"
            | "zoomOut"
            | "seekBackwardLong"
            | "seekForwardLong"
            | "skipBack"
            | "skipAhead"
    )
}

/// The title and language a viewer recognises, not just a codec name.
pub(in crate::player) fn track_name(track: &Track) -> String {
    let language = track
        .language
        .as_deref()
        .filter(|code| !code.is_empty() && *code != "und")
        .map(|code| language_name(code).map_or_else(|| code.to_uppercase(), str::to_owned));
    let title = track.title.as_deref().filter(|title| !title.is_empty());
    match (title, language) {
        (Some(title), Some(language))
            if !title.to_lowercase().contains(&language.to_lowercase()) =>
        {
            format!("{title} · {language}")
        }
        (Some(title), _) => title.to_owned(),
        (None, Some(language)) => language,
        (None, None) => track
            .codec
            .clone()
            .unwrap_or_else(|| format!("#{}", track.id)),
    }
}

fn language_name(code: &str) -> Option<&'static str> {
    let code = code.split(['-', '_']).next()?.to_ascii_lowercase();
    Some(match code.as_str() {
        "en" | "eng" => "English",
        "hi" | "hin" => "हिन्दी (Hindi)",
        "bn" | "ben" => "বাংলা (Bengali)",
        "ta" | "tam" => "தமிழ் (Tamil)",
        "te" | "tel" => "తెలుగు (Telugu)",
        "ml" | "mal" => "മലയാളം (Malayalam)",
        "kn" | "kan" => "ಕನ್ನಡ (Kannada)",
        "mr" | "mar" => "मराठी (Marathi)",
        "gu" | "guj" => "ગુજરાતી (Gujarati)",
        "pa" | "pan" => "ਪੰਜਾਬੀ (Punjabi)",
        "ur" | "urd" => "اردو (Urdu)",
        "ne" | "nep" => "नेपाली (Nepali)",
        "zh" | "zho" | "chi" => "Chinese",
        "ja" | "jpn" => "Japanese",
        "ko" | "kor" => "Korean",
        "es" | "spa" => "Español",
        "fr" | "fra" | "fre" => "Français",
        "de" | "deu" | "ger" => "Deutsch",
        "it" | "ita" => "Italiano",
        "pt" | "por" => "Português",
        "ru" | "rus" => "Русский",
        "uk" | "ukr" => "Українська",
        "ar" | "ara" => "العربية",
        "fa" | "fas" | "per" => "فارسی",
        "tr" | "tur" => "Türkçe",
        "pl" | "pol" => "Polski",
        "nl" | "nld" | "dut" => "Nederlands",
        "sv" | "swe" => "Svenska",
        "th" | "tha" => "ไทย",
        "vi" | "vie" => "Tiếng Việt",
        "id" | "ind" => "Bahasa Indonesia",
        _ => return None,
    })
}

impl PlayerView {
    /// Handle the actions added to the original playback keys.
    pub(super) fn adjust_shortcut(
        &mut self,
        action: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(action, "toggleBookmarks" | "toggleView" | "searchHistory") {
            self.leave_picture_in_picture(cx);
        }
        match action {
            "cycleAudio" => self.cycle_track("audio", cx),
            "cycleSubtitles" => self.cycle_track("subtitle", cx),
            "subtitleEarlier" => self.shift_delay(true, -DELAY_STEP, cx),
            "subtitleLater" => self.shift_delay(true, DELAY_STEP, cx),
            "audioEarlier" => self.shift_delay(false, -DELAY_STEP, cx),
            "audioLater" => self.shift_delay(false, DELAY_STEP, cx),
            "toggleBookmarks" => self.send("toggleBookmarks", Value::Null, cx),
            "toggleView" => self.send("toggleView", Value::Null, cx),
            "addBookmark" => self.add_bookmark(cx),
            "loopStart" => self.mark_loop("loopStart", cx),
            "loopEnd" => self.mark_loop("loopEnd", cx),
            "clearLoop" => self.mark_loop("clearLoop", cx),
            "takeScreenshot" => self.take_screenshot(cx),
            "pictureInPicture" => self.toggle_picture_in_picture(window, cx),
            "cycleAspect" => {
                let mut next = self.ui.geometry;
                next.aspect = (next.aspect + 1) % ASPECTS.len();
                self.change_geometry(next, cx);
            }
            "rotateVideo" => {
                let mut next = self.ui.geometry;
                next.turns = (next.turns + 1) % 4;
                self.change_geometry(next, cx);
            }
            "zoomIn" => self.zoom_picture(ZOOM_STEP, None, window, cx),
            "zoomOut" => self.zoom_picture(-ZOOM_STEP, None, window, cx),
            "resetView" => self.change_geometry(Geometry::default(), cx),
            "nextItem" => self.playback(PlaybackCommand::Next, cx),
            "previousItem" => self.playback(PlaybackCommand::Previous, cx),
            "seekBackwardLong" => self.skip(-LONG_SEEK, true, cx),
            "skipBack" => self.skip(-10., true, cx),
            "seekForwardLong" => self.skip(LONG_SEEK, true, cx),
            "skipAhead" => self.skip(10., true, cx),
            "toggleMute" => self.send("toggleMute", Value::Null, cx),
            "searchHistory" => self.open_history_search(window, cx),
            _ => {}
        }
    }

    pub(super) fn cycle_track(&mut self, kind: &'static str, cx: &mut Context<Self>) {
        if !self.ui.loaded {
            return;
        }
        self.send("cycleTrack", json!(kind), cx);
        let (id, label, glyph) = if kind == "audio" {
            ("audio", "media.audioTracks", "headphones")
        } else {
            ("sub", "media.subtitles", "subtitles")
        };
        let tracks: Vec<_> = self.ui.tracks.iter().filter(|t| t.kind == id).collect();
        let state = match tracks.iter().position(|track| track.selected) {
            Some(index) => format!(
                "{} · {}/{}",
                track_name(tracks[index]),
                index + 1,
                tracks.len()
            ),
            None if tracks.is_empty() => self.ui.label("common.none").to_string(),
            None => self.ui.label("common.off").to_string(),
        };
        let text = format!("{}: {state}", self.ui.label(label));
        self.show_indicator(glyph, text.into(), cx);
    }

    fn shift_delay(&mut self, subtitles: bool, by: f64, cx: &mut Context<Self>) {
        if !self.ui.loaded {
            return;
        }
        let (kind, label, glyph) = if subtitles {
            ("subtitleDelay", "media.subtitleSync", "subtitles")
        } else {
            ("audioDelay", "media.audioDelay", "headphones")
        };
        let current = |view: &Self| {
            if subtitles {
                view.ui.subtitle_delay
            } else {
                view.ui.audio_delay
            }
        };
        // Stay on tenths so repeated steps return to exactly zero.
        let next = ((current(self) + by) * 10.).round() / 10.;
        self.send(kind, json!(next), cx);
        let text = format!("{}: {:+.1} s", self.ui.label(label), current(self) + 0.);
        self.show_indicator(glyph, text.into(), cx);
    }

    fn mark_loop(&mut self, kind: &'static str, cx: &mut Context<Self>) {
        if !self.ui.loaded {
            return;
        }
        self.send(kind, Value::Null, cx);
        let range = self.ui.loop_range;
        let text = match (range.start, range.end) {
            (Some(start), Some(end)) => format!(
                "A–B  {} – {}  ({:.1} s)",
                exact_time(start),
                exact_time(end),
                end - start
            ),
            (Some(start), None) => format!("A  {}", exact_time(start)),
            _ => format!("A–B  {}", self.ui.label("common.off")),
        };
        self.show_indicator("repeat", text.into(), cx);
    }

    fn stage_shape(&self, window: &Window) -> Option<Stage> {
        let viewport = window.viewport_size();
        (self.ui.loaded && !self.ui.audio_only).then_some(())?;
        Some(Stage {
            window: [viewport.width, viewport.height].map(|side| f64::from(f32::from(side))),
            aspect: self.ui.video_aspect_ratio?,
            fill: self.ui.video_fill,
        })
    }

    pub(in crate::player) fn change_geometry(&mut self, next: Geometry, cx: &mut Context<Self>) {
        let before = self.ui.geometry;
        if next == before || !self.ui.loaded || self.ui.audio_only {
            return;
        }
        if let Err(error) = self.controller.set_geometry(next) {
            self.controller.report_error(error);
        }
        let reshaped = (before.aspect, before.turns) != (next.aspect, next.turns);
        if reshaped {
            self.after_command(cx);
        } else {
            // Pointer moves arrive far more often than the clock is sampled.
            let state = self.controller.snapshot();
            self.apply(state, cx, false);
            cx.notify();
        }
        let label = |key: &str| self.ui.label(key);
        let text: SharedString = if next == Geometry::default() {
            label("media.view.original")
        } else if before.aspect != next.aspect {
            let name = ASPECTS[next.aspect].0;
            let name = if name.is_empty() {
                label("media.view.original")
            } else {
                name.into()
            };
            format!("{}: {name}", label("media.view.aspect")).into()
        } else if before.turns != next.turns {
            format!("{}: {}°", label("media.view.rotation"), next.degrees()).into()
        } else if before.zoom != next.zoom {
            format!("{}: {}%", label("media.view.zoom"), next.percent()).into()
        } else {
            return;
        };
        self.show_indicator("pictureView", text, cx);
    }

    /// `at` is a point of the window, the centre when absent.
    pub(in crate::player) fn zoom_picture(
        &mut self,
        delta: f64,
        at: Option<Point<Pixels>>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(stage) = self.stage_shape(window) else {
            return;
        };
        let offset = at.map_or([0., 0.], |at| {
            let centre = window.viewport_size();
            [
                f64::from(f32::from(at.x - centre.width / 2.)),
                f64::from(f32::from(at.y - centre.height / 2.)),
            ]
        });
        let mut next = self.ui.geometry;
        next.zoom_at(delta, offset, stage);
        self.change_geometry(next, cx);
    }

    /// Move the enlarged picture with the pointer. Returns false when the
    /// drag should move the window instead.
    pub(super) fn pan_picture(
        &mut self,
        to: Point<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(from) = self.pan_from else {
            return false;
        };
        if let Some(stage) = self.stage_shape(window) {
            self.pan_from = Some(to);
            let mut next = self.ui.geometry;
            next.drag(
                [to.x - from.x, to.y - from.y].map(|side| f64::from(f32::from(side))),
                stage,
            );
            self.change_geometry(next, cx);
        }
        true
    }

    pub(super) fn may_pan(&self) -> bool {
        self.ui.loaded
            && !self.ui.audio_only
            && self.ui.geometry.zoom > 0.
            && self.ui.geometry.zoomed()
            && self.floating.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracks_are_named_by_title_and_language() {
        let track = |title: Option<&str>, language: Option<&str>| {
            track_name(&Track {
                id: 3,
                kind: "audio".into(),
                title: title.map(Into::into),
                language: language.map(Into::into),
                codec: None,
                selected: false,
            })
        };
        assert_eq!(
            track(Some("Commentary"), Some("eng")),
            "Commentary · English"
        );
        assert_eq!(track(Some("English 5.1"), Some("en-US")), "English 5.1");
        assert_eq!(track(None, Some("jpn")), "Japanese");
        assert_eq!(track(None, Some("tlh")), "TLH");
        assert_eq!(track(None, Some("und")), "#3");
    }
}
