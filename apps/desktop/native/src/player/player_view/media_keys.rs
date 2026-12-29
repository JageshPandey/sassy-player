//! Play, pause and skip from headsets, keyboards and the Windows media popup.
//!
//! Windows sends these buttons only to programs that registered their media
//! controls. The calls cross into another process, so they run on their own
//! thread and can never hold up a video frame.
use std::sync::mpsc::{Receiver, Sender, channel};

use anyhow::Result;
use gpui::{Context, SharedString, Task};
use sassy_core::PlaybackCommand;
use serde_json::Value;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use windows::{
    Foundation::TypedEventHandler,
    Media::{
        MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls,
        SystemMediaTransportControlsButton as Button,
        SystemMediaTransportControlsButtonPressedEventArgs,
    },
    Win32::{
        Foundation::HWND,
        System::WinRT::{
            ISystemMediaTransportControlsInterop, RO_INIT_MULTITHREADED, RoInitialize,
            RoUninitialize,
        },
    },
    core::{HSTRING, factory},
};

use super::{PlayerView, title::readable};
use crate::player::{WINDOW_TITLE, ui_state::UiState};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Press {
    Play,
    Pause,
    Stop,
    Next,
    Previous,
}

impl Press {
    fn of(button: Button) -> Option<Self> {
        Some(match button {
            Button::Play => Self::Play,
            Button::Pause => Self::Pause,
            Button::Stop => Self::Stop,
            Button::Next => Self::Next,
            Button::Previous => Self::Previous,
            _ => return None,
        })
    }
}

/// What Windows knows about the player. It also appears on the lock screen.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Shown {
    title: String,
    audio: bool,
    status: MediaPlaybackStatus,
    previous: bool,
    next: bool,
}

impl Shown {
    /// Nothing to control without media, so other programs keep the buttons.
    fn of(ui: &UiState, private: bool) -> Option<Self> {
        let media = ui.media.as_ref()?;
        Some(Self {
            title: if private {
                WINDOW_TITLE.into()
            } else {
                readable(&media.name).to_string()
            },
            audio: ui.audio_only,
            status: if !ui.loaded {
                MediaPlaybackStatus::Changing
            } else if ui.playing {
                MediaPlaybackStatus::Playing
            } else {
                MediaPlaybackStatus::Paused
            },
            previous: ui.queued_previous,
            next: ui.queued_next,
        })
    }
}

pub(super) struct MediaKeys {
    window: Option<isize>,
    shown: Option<Shown>,
    /// Dropping it ends the thread, which takes the controls away again.
    updates: Option<Sender<Option<Shown>>>,
    presses: Option<Task<()>>,
}

impl MediaKeys {
    pub(super) fn new(window: Option<isize>) -> Self {
        Self {
            window,
            shown: None,
            updates: None,
            presses: None,
        }
    }
}

impl PlayerView {
    pub(super) fn sync_media_keys(&mut self, cx: &Context<Self>) {
        let shown = Shown::of(&self.ui, self.controller.control_blocked());
        if shown == self.media_keys.shown {
            return;
        }
        // Register with the first video, so opening the window stays fast.
        if self.media_keys.updates.is_none() {
            let Some(window) = self.media_keys.window.take() else {
                return;
            };
            self.start_media_keys(window, cx);
        }
        if let Some(updates) = &self.media_keys.updates {
            let _ = updates.send(shown.clone());
        }
        self.media_keys.shown = shown;
    }

    fn start_media_keys(&mut self, window: isize, cx: &Context<Self>) {
        let (updates, changes) = channel();
        let (presses, mut pressed) = unbounded_channel();
        let thread = std::thread::Builder::new()
            .name("media-keys".into())
            .spawn(move || {
                if let Err(error) = serve(window, &changes, presses) {
                    eprintln!("Sassy Player media keys: {error:#}");
                }
            });
        if let Err(error) = thread {
            eprintln!("Sassy Player media keys: {error}");
            return;
        }
        self.watch_headset(cx);
        self.media_keys.updates = Some(updates);
        self.media_keys.presses = Some(cx.spawn(async move |view, cx| {
            while let Some(press) = pressed.recv().await {
                if view
                    .update(cx, |view, cx| view.media_key(press, cx))
                    .is_err()
                {
                    break;
                }
            }
        }));
    }

    /// The headset is gone. Wait instead of playing out loud somewhere else.
    pub(super) fn headset_lost(&mut self, cx: &mut Context<Self>) {
        self.media_key(Press::Pause, cx);
    }

    fn media_key(&mut self, press: Press, cx: &mut Context<Self>) {
        match press {
            // Windows names the wanted state. Never toggle: a late or repeated
            // press would do the opposite of what the button showed.
            Press::Play | Press::Pause if self.ui.loaded => {
                let play = press == Press::Play;
                if self.ui.playing != play && !self.ui.audio_only {
                    let glyph = if play { "play" } else { "pause" };
                    self.show_indicator(glyph, SharedString::default(), cx);
                }
                self.playback(PlaybackCommand::SetPaused(!play), cx);
            }
            Press::Stop if self.ui.media.is_some() => self.playback(PlaybackCommand::Stop, cx),
            Press::Next if self.ui.queued_next => self.send("next", Value::Null, cx),
            Press::Previous if self.ui.queued_previous => self.send("previous", Value::Null, cx),
            _ => {}
        }
    }
}

/// Balances every successful `RoInitialize` on this thread.
struct Apartment;

impl Apartment {
    fn enter() -> Result<Self> {
        unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
        Ok(Self)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() };
    }
}

fn serve(
    window: isize,
    changes: &Receiver<Option<Shown>>,
    presses: UnboundedSender<Press>,
) -> Result<()> {
    let _apartment = Apartment::enter()?;
    let interop = factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
    let controls: SystemMediaTransportControls =
        unsafe { interop.GetForWindow(HWND(window as *mut _))? };
    let token = controls.ButtonPressed(&TypedEventHandler::<
        _,
        SystemMediaTransportControlsButtonPressedEventArgs,
    >::new(move |_, event| {
        if let Some(press) = event.as_ref().and_then(|e| Press::of(e.Button().ok()?)) {
            let _ = presses.send(press);
        }
        Ok(())
    }))?;
    let mut last = None;
    while let Ok(mut shown) = changes.recv() {
        // Only the newest state matters after a slow call.
        while let Ok(newer) = changes.try_recv() {
            shown = newer;
        }
        // One failed update must not end the buttons for the whole session.
        match show(&controls, last.as_ref(), shown.as_ref()) {
            Ok(()) => last = shown,
            Err(error) => {
                eprintln!("Sassy Player media controls: {error}");
                last = None;
            }
        }
    }
    controls.RemoveButtonPressed(token)?;
    show(&controls, last.as_ref(), None)?;
    Ok(())
}

fn show(
    controls: &SystemMediaTransportControls,
    last: Option<&Shown>,
    shown: Option<&Shown>,
) -> windows::core::Result<()> {
    let display = controls.DisplayUpdater()?;
    let Some(shown) = shown else {
        controls.SetPlaybackStatus(MediaPlaybackStatus::Closed)?;
        display.ClearAll()?;
        display.Update()?;
        return controls.SetIsEnabled(false);
    };
    if last.is_none() {
        controls.SetIsEnabled(true)?;
        controls.SetIsPlayEnabled(true)?;
        controls.SetIsPauseEnabled(true)?;
        controls.SetIsStopEnabled(true)?;
    }
    controls.SetIsPreviousEnabled(shown.previous)?;
    controls.SetIsNextEnabled(shown.next)?;
    if last.is_none_or(|last| last.title != shown.title || last.audio != shown.audio) {
        let title = HSTRING::from(&shown.title);
        display.ClearAll()?;
        if shown.audio {
            display.SetType(MediaPlaybackType::Music)?;
            display.MusicProperties()?.SetTitle(&title)?;
        } else {
            display.SetType(MediaPlaybackType::Video)?;
            display.VideoProperties()?.SetTitle(&title)?;
        }
        display.Update()?;
    }
    controls.SetPlaybackStatus(shown.status)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::ui_state::NamedItem;

    fn playing(name: &str) -> UiState {
        UiState {
            media: Some(NamedItem { name: name.into() }),
            loaded: true,
            playing: true,
            ..Default::default()
        }
    }

    #[test]
    fn windows_sees_the_state_of_the_player() {
        assert_eq!(Shown::of(&UiState::default(), false), None);

        let mut ui = playing("Holiday_in_Goa.mp4");
        ui.queued_next = true;
        let shown = Shown::of(&ui, false).unwrap();
        assert_eq!(shown.title, "Holiday in Goa");
        assert_eq!(shown.status, MediaPlaybackStatus::Playing);
        assert!(shown.next && !shown.previous && !shown.audio);

        ui.playing = false;
        let shown = Shown::of(&ui, false).unwrap();
        assert_eq!(shown.status, MediaPlaybackStatus::Paused);

        ui.loaded = false;
        let shown = Shown::of(&ui, false).unwrap();
        assert_eq!(shown.status, MediaPlaybackStatus::Changing);
    }

    #[test]
    fn a_private_name_never_reaches_windows() {
        let shown = Shown::of(&playing("secret.mp4"), true).unwrap();
        assert_eq!(shown.title, WINDOW_TITLE);
        assert_eq!(shown.status, MediaPlaybackStatus::Playing);
        assert!(!format!("{shown:?}").contains("secret"));
    }

    #[test]
    fn only_buttons_with_an_action_are_used() {
        assert_eq!(Press::of(Button::Play), Some(Press::Play));
        assert_eq!(Press::of(Button::Pause), Some(Press::Pause));
        assert_eq!(Press::of(Button::Stop), Some(Press::Stop));
        assert_eq!(Press::of(Button::Next), Some(Press::Next));
        assert_eq!(Press::of(Button::Previous), Some(Press::Previous));
        assert_eq!(Press::of(Button::Record), None);
    }
}
