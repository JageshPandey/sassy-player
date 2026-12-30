use std::time::{Duration, Instant};

use crate::player::interaction::{Gesture, MouseAction};
use gpui::{
    Context, KeyDownEvent, Keystroke, MouseButton, MouseDownEvent, MouseMoveEvent, ScrollDelta,
    ScrollEvent, Window,
};
use sassy_core::PlaybackCommand;
use serde_json::{Value, json};
#[cfg(windows)]
use windows_sys::Win32::{
    Foundation::POINT,
    Graphics::Gdi::ClientToScreen,
    UI::{
        Input::KeyboardAndMouse::ReleaseCapture,
        WindowsAndMessaging::{
            HTCAPTION, HWND_NOTOPMOST, HWND_TOPMOST, PostMessageW, SC_MOVE, SWP_NOACTIVATE,
            SWP_NOMOVE, SWP_NOSIZE, SetWindowPos, WM_SYSCOMMAND,
        },
    },
};

#[cfg(windows)]
use super::hwnd;
use super::{PlayerView, quick_open::QuickOpenMode};

const DRAG_THRESHOLD: f32 = 4.;
const DOUBLE_CLICK_RADIUS: f32 = 24.;
const DOUBLE_CLICK_INTERVAL: Duration = Duration::from_millis(650);
/// Play and pause act on the first click. A slower second click is a new one.
const TOGGLE_DOUBLE_CLICK: Duration = Duration::from_millis(400);
const SINGLE_CLICK_WAIT: Duration = Duration::from_millis(300);
const VOLUME_STEP: f64 = 0.05;
const SPEED_STEP: f64 = 0.1;
const WHEEL_ZOOM: f64 = 0.125;
/// How long the pointer cannot wake the hidden controls after a command.
const HUSH: Duration = Duration::from_millis(700);

#[cfg(windows)]
pub(super) fn track_leave_after_click(window: &Window) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
    };
    // Windows capture can consume the one-shot leave tracking during activation.
    // Re-arm it on release, even when there is no further move inside the client.
    if let Ok(handle) = hwnd(window) {
        let mut tracking = TRACKMOUSEEVENT {
            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: handle as _,
            dwHoverTime: 0,
        };
        unsafe { TrackMouseEvent(&mut tracking) };
    }
}

fn stands_in(window: &Window, name: &str) -> bool {
    window
        .context_stack()
        .iter()
        .any(|context| context.contains(name))
}

fn on_button(window: &Window) -> bool {
    stands_in(window, crate::player::style::BUTTON)
}

/// Moves inside the open menu or dialog and never to what lies behind it.
fn step_in_dialog(back: bool, window: &mut Window, cx: &mut Context<PlayerView>) {
    // Far more than the controls one window can hold.
    for _ in 0..512 {
        if back {
            window.focus_prev(cx);
        } else {
            window.focus_next(cx);
        }
        if stands_in(window, crate::player::style::DIALOG) {
            break;
        }
    }
    cx.notify();
}

fn step_focus(event: &KeyDownEvent, window: &mut Window, cx: &mut Context<PlayerView>) {
    if event.keystroke.modifiers.shift {
        window.focus_prev(cx);
    } else {
        window.focus_next(cx);
    }
    cx.notify();
}

impl PlayerView {
    pub(super) fn pointer_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.activity(cx);
        self.stage_press = None;
        if self.picker_open {
            return;
        }
        if self.ui.context.is_some() {
            self.send("closeContext", Value::Null, cx);
            return;
        }
        if self.close_playback_control_popup() {
            self.drag_origin = None;
            self.last_stage_click = None;
            cx.notify();
            return;
        }
        // A second press may become a window drag. Do not let a pending
        // single-click action run while the button is still down.
        if self.single_click.is_some() {
            self.single_click = None;
        }
        self.stage_press = Some(event.position);
        self.pan_from = self.may_pan().then_some(event.position);
        self.drag_origin =
            (!window.is_fullscreen() && self.pan_from.is_none()).then_some(event.position);
    }

    pub(super) fn pointer_up(
        &mut self,
        event: &gpui::MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(origin) = self.stage_press.take() else {
            return;
        };
        let distance = event.position - origin;
        if f32::from(distance.x).hypot(f32::from(distance.y)) >= DRAG_THRESHOLD {
            self.cancel_click();
            return;
        }
        // A click beside an open panel only puts the panel away.
        if self.ui.panel.is_some() {
            self.cancel_click();
            self.send("closePanel", Value::Null, cx);
            return;
        }
        let single = self.ui.mouse.get(Gesture::Single);
        let double = self.ui.mouse.get(Gesture::Double);
        // Waiting for a possible second click would make pausing feel slow.
        // A double click takes the first one back instead.
        let instant = single == MouseAction::PlayPause && double != single;
        let defer = self.ui.loaded
            && !instant
            && single != MouseAction::Off
            && double != MouseAction::Off
            && single != double;
        let interval = if defer {
            SINGLE_CLICK_WAIT
        } else if self.ui.loaded && instant {
            TOGGLE_DOUBLE_CLICK
        } else {
            DOUBLE_CLICK_INTERVAL
        };
        let position = event.position;
        let now = Instant::now();
        let paired = self.last_stage_click.take().is_some_and(|(at, before)| {
            let delta = position - before;
            now.duration_since(at) <= interval
                && f32::from(delta.x).hypot(f32::from(delta.y)) <= DOUBLE_CLICK_RADIUS
        });
        if paired && (self.ui.media.is_none() || double != MouseAction::Off) {
            self.single_click = None;
            if self.ui.media.is_none() {
                self.show_quick_open(QuickOpenMode::Open, cx);
            } else if self.ui.loaded && double != single {
                if instant {
                    self.hide_indicator(cx);
                    self.send("togglePlayback", Value::Null, cx);
                }
                self.mouse_action(double, position, window, cx);
            }
            return;
        }
        self.last_stage_click = Some((now, position));
        if !self.ui.loaded {
            return;
        }
        if defer {
            let executor = cx.background_executor().clone();
            let player = self.playback_window();
            self.single_click = Some(cx.spawn(async move |_, cx| {
                executor.timer(SINGLE_CLICK_WAIT).await;
                let _ = player.update(cx, |v, w, cx| {
                    v.last_stage_click = None;
                    if v.ui.loaded
                        && v.ui.context.is_none()
                        && !v.has_playback_control_popup()
                        && !v.guest_blocks_player()
                        && v.quick_open.is_none()
                        && v.media_properties.is_none()
                        && !v.picker_open
                    {
                        v.mouse_action(single, position, w, cx);
                    }
                });
            }));
        } else {
            self.mouse_action(single, position, window, cx);
        }
    }

    pub(super) fn cancel_click(&mut self) {
        self.stage_press = None;
        self.last_stage_click = None;
        self.single_click = None;
    }

    pub(super) fn auxiliary_button(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.cancel_click();
        self.activity(cx);
        let action = self.ui.mouse.get(Gesture::button(event.button, 1));
        self.mouse_action(action, event.position, window, cx);
    }

    fn mouse_action(
        &mut self,
        action: MouseAction,
        pos: gpui::Point<gpui::Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            MouseAction::PlayPause if self.ui.loaded => self.toggle_playback(cx),
            MouseAction::Fullscreen => self.toggle_fullscreen(window, cx),
            MouseAction::Rewind if self.ui.loaded => self.skip(-5., cx),
            MouseAction::Advance if self.ui.loaded => self.skip(5., cx),
            // The menu does not fit the small window.
            MouseAction::Menu if self.floating.is_none() => self.send(
                "context",
                json!({"x": f32::from(pos.x), "y": f32::from(pos.y)}),
                cx,
            ),
            _ => {}
        }
    }

    pub(super) fn pointer_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.slider_drag.is_some() {
            if event.pressed_button == Some(MouseButton::Left) {
                self.move_slider(event.position.x, cx);
                cx.stop_propagation();
                return;
            }
            self.slider_drag = None;
            self.seek_preview = None;
            cx.notify();
        }
        if event.pressed_button == Some(MouseButton::Left)
            && self.drag_sidebar(
                f32::from(event.position.x),
                f32::from(window.viewport_size().width),
                cx,
            )
        {
            cx.stop_propagation();
            return;
        }
        if event.pressed_button.is_none() {
            self.finish_sidebar();
        }
        if event.pressed_button != Some(MouseButton::Left) {
            self.drag_origin = None;
            self.pan_from = None;
            return;
        }
        if self.stage_press.is_some_and(|p| {
            let delta = event.position - p;
            f32::from(delta.x).hypot(f32::from(delta.y)) >= DRAG_THRESHOLD
        }) {
            self.cancel_click();
        }
        if self.stage_press.is_none() && self.pan_picture(event.position, window, cx) {
            cx.stop_propagation();
            return;
        }
        if let Some(origin) = self.drag_origin {
            let delta = event.position - origin;
            let crossed = f32::from(delta.x).hypot(f32::from(delta.y)) >= DRAG_THRESHOLD;
            #[cfg(windows)]
            if self.move_wall_window(window, delta, crossed, cx) {
                cx.stop_propagation();
                return;
            }
            if crossed {
                self.drag_origin = None;
                self.last_stage_click = None;
                begin_native_move(window, event);
                cx.stop_propagation();
            }
        }
    }

    pub(super) fn wheel(
        &mut self,
        event: &ScrollEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.ui.context.is_some()
            || self.inline_settings()
            || self.ui.stream.is_some()
            || self.quick_open.is_some()
            || self.media_properties.is_some()
        {
            return;
        }
        let vertical = match event.delta {
            ScrollDelta::Lines(lines) | ScrollDelta::Pages(lines) => lines.y,
            ScrollDelta::Pixels(pixels) => f32::from(pixels.y),
        };
        if vertical != 0. {
            self.stay_hidden();
            let direction = f64::from(vertical.signum());
            if event.modifiers.control || event.modifiers.platform {
                self.zoom_picture(WHEEL_ZOOM * direction, Some(event.position), window, cx);
                cx.stop_propagation();
                return;
            }
            match self.ui.mouse.get(Gesture::Wheel) {
                MouseAction::Volume => self.change_volume(VOLUME_STEP * direction, cx),
                MouseAction::Seek if self.ui.loaded => self.skip(direction * 5., cx),
                _ => return,
            }
            cx.stop_propagation();
        }
    }

    /// A command from the keyboard or the wheel shows its own small sign and
    /// nothing else. The hand often nudges the mouse while it does so, and going
    /// fullscreen moves the window under a pointer that rests.
    pub(super) fn stay_hidden(&mut self) {
        self.hushed = (!self.chrome_visible).then(Instant::now);
    }

    pub(super) fn is_hushed(&self) -> bool {
        self.hushed.is_some_and(|at| at.elapsed() < HUSH)
    }

    /// A click never leaves the keyboard on a button of the player, or Space
    /// would press it again instead of starting the video. It also comes back
    /// when a click finds it nowhere.
    pub(super) fn return_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if on_button(window) || !self.focus.contains_focused(window, cx) {
            self.focus.focus(window, cx);
        }
    }

    fn shortcut_action(&self, event: &KeyDownEvent) -> Option<String> {
        let chord = shortcut_chord(&event.keystroke)?;
        self.ui.shortcut_owner(&chord).map(str::to_owned)
    }

    // A separate preferences window may be in front of a browser, stream
    // editor or plugin view in the player. Never dispatch its keys to those.
    fn settings_keyboard(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        if let Some((action, slot)) = self.ui.recording_shortcut.clone() {
            cx.stop_propagation();
            match key {
                "escape" => self.send("recordShortcut", Value::Null, cx),
                "delete" | "backspace" => self.change_key(&action, slot, None, cx),
                _ => {
                    if let Some(chord) = shortcut_chord(&event.keystroke) {
                        self.change_key(&action, slot, Some(chord), cx);
                    }
                }
            }
            return;
        }
        if self.player_field_key(event, window, cx) {
            cx.stop_propagation();
            return;
        }
        match key {
            "f" if event.keystroke.modifiers.control || event.keystroke.modifiers.platform => {
                self.focus_settings_search(window, cx)
            }
            "tab" => {
                step_focus(event, window, cx);
            }
            "escape" => {
                if !self.leave_settings_filter(window, cx) {
                    self.send("closeSettings", Value::Null, cx);
                    self.activity(cx);
                }
            }
            // Leave text, IME composition and AltGr to the focused control.
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    pub(super) fn keyboard(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = &event.keystroke.key;
        if self.package_review_open() {
            cx.stop_propagation();
            if key == "escape" {
                self.close_package_review(cx);
            }
            return;
        }
        if self.settings_in(window) {
            self.settings_keyboard(event, window, cx);
            return;
        }
        if self.media_properties.is_some() {
            cx.stop_propagation();
            match key.as_str() {
                "escape" => {
                    self.focus.focus(window, cx);
                    self.close_media_properties(cx)
                }
                "tab" => step_in_dialog(event.keystroke.modifiers.shift, window, cx),
                _ => {}
            }
            return;
        }
        if self.quick_open.is_none()
            && self.ui.context.is_none()
            && (self.player_field_key(event, window, cx)
                || self.bookmark_key(event, window, cx)
                || self.history_key(event, window, cx)
                || (self.ui.stream.is_none()
                    && self.has_inline_guest()
                    && self.guest_field_key(event, window, cx)))
        {
            cx.stop_propagation();
            return;
        }
        // GPUI on Windows calls TranslateMessage only for unhandled keys.
        // Let native text input (including IME, AltGr and key repeat) run without
        // falling through to a playback shortcut or modal key handler.
        if window
            .context_stack()
            .iter()
            .any(|c| c.contains(super::quick_open::address::TEXT_INPUT))
            && !matches!(key.as_str(), "enter" | "escape")
            && !(self.quick_open.is_some() && super::quick_open::browser_shortcut(event))
        {
            return;
        }
        if self.quick_open.is_some() {
            cx.stop_propagation();
            self.quick_open_key(event, window, cx);
            return;
        }
        if self.guest_blocks_player() {
            let action = self.shortcut_action(event);
            if self.wall_key(event, action.as_deref(), window, cx) {
                cx.stop_propagation();
                return;
            }
            // An empty wall leaves the original player visible and interactive.
            if !(self.empty_wall() || self.workspace_expanded())
                || !matches!(
                    action.as_deref(),
                    Some(
                        "volumeDown"
                            | "volumeUp"
                            | "seekBackward"
                            | "seekForward"
                            | "togglePlayback"
                            | "toggleFullscreen"
                    )
                )
            {
                if key == "f11" && !event.is_held {
                    self.toggle_fullscreen(window, cx);
                }
                if key == "escape" {
                    if !self.dock_workspace() {
                        self.plugins.view = None;
                    }
                    self.focus.focus(window, cx);
                    cx.notify();
                }
                cx.stop_propagation();
                return;
            }
        }
        if key == "escape" {
            // The button may be gone after this, the player must keep its keys.
            if on_button(window) {
                self.focus.focus(window, cx);
            }
            if self.ui.context.is_some() {
                self.send("closeContext", Value::Null, cx);
            } else if self.ui.stream.is_some() {
                self.send("closeNetworkStream", Value::Null, cx);
            } else if self.has_playback_control_popup() {
                self.close_playback_control_popup();
            } else if self.ui.panel.is_some() {
                self.send("closePanel", Value::Null, cx);
            } else if self.floating.is_some() {
                self.leave_picture_in_picture(cx);
            } else if !self.close_track_plugin(cx) && window.is_fullscreen() {
                self.toggle_fullscreen(window, cx);
            }
            self.stay_hidden();
            cx.notify();
            return;
        }
        if self.ui.context.is_some() || self.ui.stream.is_some() {
            let menu = self.ui.context.is_some();
            let back = match key.as_str() {
                "tab" => event.keystroke.modifiers.shift,
                "up" if menu => true,
                "down" if menu => false,
                _ => return,
            };
            step_in_dialog(back, window, cx);
            cx.stop_propagation();
            return;
        }
        // A button the keyboard stands on takes Enter and Space itself.
        if on_button(window) && matches!(key.as_str(), "enter" | "space") {
            return;
        }
        let Some(action) = self.shortcut_action(event) else {
            if key == "tab" {
                // Hidden controls appear first, the next press goes to them.
                if self.chrome_visible {
                    step_focus(event, window, cx);
                }
                self.keyboard_controls = true;
                self.activity(cx);
                cx.stop_propagation();
            }
            return;
        };
        cx.stop_propagation();
        if action.starts_with("plugin:") {
            if !event.is_held {
                self.invoke_plugin_shortcut(&action, cx);
            }
            return;
        }
        let repeating = matches!(
            action.as_str(),
            "volumeDown"
                | "volumeUp"
                | "seekBackward"
                | "seekForward"
                | "frameBackward"
                | "frameForward"
                | "speedDown"
                | "speedUp"
        ) || super::adjust::repeats(&action);
        if event.is_held && !repeating {
            return;
        }
        self.stay_hidden();
        if matches!(action.as_str(), "openMedia" | "togglePlaylist") {
            self.leave_picture_in_picture(cx);
        }
        match action.as_str() {
            "openMedia" => self.send("openMedia", Value::Null, cx),
            "togglePlayback" => self.toggle_playback(cx),
            "restart" => self.playback(PlaybackCommand::Restart, cx),
            "stopPlayback" if self.ui.media.is_some() => self.playback(PlaybackCommand::Stop, cx),
            "togglePlaylist" => self.send("togglePlaylist", Value::Null, cx),
            "seekBackward" => self.skip(-5., cx),
            "seekForward" => self.skip(5., cx),
            "frameBackward" => self.playback(PlaybackCommand::FrameBackward, cx),
            "frameForward" => self.playback(PlaybackCommand::FrameForward, cx),
            "speedDown" => self.change_speed(-SPEED_STEP, cx),
            "speedUp" => self.change_speed(SPEED_STEP, cx),
            "speedReset" => self.set_speed(1., cx),
            "volumeDown" => self.change_volume(-VOLUME_STEP, cx),
            "volumeUp" => self.change_volume(VOLUME_STEP, cx),
            "toggleFullscreen" => self.toggle_fullscreen(window, cx),
            #[cfg(windows)]
            "toggleFrameGeneration" | "toggleNeuralRendering" => {
                self.toggle_enhancement(&action, cx)
            }
            "performanceMonitor" => self.set_monitor(!self.monitor, cx),
            "fitWindowToVideo" => self.request_window_fit(cx),
            "toggleAlwaysOnTop" => self.toggle_topmost(window, cx),
            "openSettings" => self.send("openSettings", Value::Null, cx),
            _ => self.adjust_shortcut(&action, window, cx),
        }
    }

    pub(in crate::player) fn toggle_fullscreen(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.floating.is_some() {
            self.leave_picture_in_picture(cx);
            return;
        }
        // A focused switch in the sidebar disappears in immersive mode.
        // Keep Escape and F11 routed to the player after the panel unmounts.
        if self.has_inline_guest() {
            self.focus.focus(window, cx);
        }
        self.slider_drag = None;
        self.seek_preview = None;
        self.drag_origin = None;
        self.live_buttons.leave();
        window.toggle_fullscreen();
        self.stay_hidden();
        cx.notify();
    }

    #[cfg(windows)]
    pub(super) fn toggle_topmost(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Ok(hwnd) = hwnd(window) else { return };
        let enabled = !self.topmost;
        let insert_after = if enabled {
            HWND_TOPMOST
        } else {
            HWND_NOTOPMOST
        };
        let applied = unsafe {
            SetWindowPos(
                hwnd as _,
                insert_after,
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
            )
        };
        if applied != 0 {
            self.topmost = enabled;
            let label = self.ui.label(if enabled {
                "status.alwaysOnTopEnabled"
            } else {
                "status.alwaysOnTopDisabled"
            });
            self.show_indicator("pin", label, cx);
        }
    }

    #[cfg(unix)]
    pub(super) fn toggle_topmost(&mut self, window: &Window, cx: &mut Context<Self>) {
        if super::super::unix_window::set_above(window, !self.topmost).is_ok() {
            self.topmost = !self.topmost;
            let label = self.ui.label(if self.topmost {
                "status.alwaysOnTopEnabled"
            } else {
                "status.alwaysOnTopDisabled"
            });
            self.show_indicator("pin", label, cx);
        }
    }

    fn change_speed(&mut self, delta: f64, cx: &mut Context<Self>) {
        self.set_speed(
            crate::player::controller::stepped_speed(self.ui.speed, delta),
            cx,
        );
    }

    pub(super) fn set_speed(&mut self, speed: f64, cx: &mut Context<Self>) {
        self.send("speed", json!(speed), cx);
        self.show_indicator("speed", self.ui.speed_label.clone().into(), cx);
    }

    fn change_volume(&mut self, delta: f64, cx: &mut Context<Self>) {
        let next = (self.ui.volume + delta).clamp(0., 1.);
        self.send("volume", json!(next), cx);
        self.show_volume(cx);
    }
}

#[cfg(unix)]
fn begin_native_move(window: &Window, _: &MouseMoveEvent) {
    window.start_window_move();
}

#[cfg(windows)]
fn begin_native_move(window: &Window, event: &MouseMoveEvent) {
    let Ok(hwnd) = hwnd(window) else { return };
    let scale = window.scale_factor();
    let mut cursor = POINT {
        x: (f32::from(event.position.x) * scale).round() as i32,
        y: (f32::from(event.position.y) * scale).round() as i32,
    };
    unsafe {
        if ClientToScreen(hwnd as _, &mut cursor) == 0 {
            return;
        }
        // GPUI translates WM_NCLBUTTONDOWN back into a second mouse press.
        // A wall tile can consume that press before DefWindowProc starts moving.
        // Queue the move command itself so the native loop runs outside GPUI.
        ReleaseCapture();
        let packed = (u32::from(cursor.x as u16) | u32::from(cursor.y as u16) << 16) as isize;
        PostMessageW(
            hwnd as _,
            WM_SYSCOMMAND,
            (SC_MOVE | HTCAPTION) as usize,
            packed,
        );
    }
}

fn shortcut_chord(keystroke: &Keystroke) -> Option<String> {
    let raw = keystroke.key.as_str();
    let key = match raw {
        "alt" | "ctrl" | "control" | "meta" | "shift" | "win" => return None,
        " " | "space" => "Space".into(),
        "escape" => "Escape".into(),
        "left" => "ArrowLeft".into(),
        "right" => "ArrowRight".into(),
        "up" => "ArrowUp".into(),
        "down" => "ArrowDown".into(),
        "enter" => "Enter".into(),
        "backspace" => "Backspace".into(),
        "delete" => "Delete".into(),
        "tab" => "Tab".into(),
        "home" => "Home".into(),
        "end" => "End".into(),
        "pageup" => "PageUp".into(),
        "pagedown" => "PageDown".into(),
        _ if raw.len() == 1
            || raw
                .strip_prefix('f')
                .is_some_and(|rest| rest.parse::<u8>().is_ok()) =>
        {
            raw.to_ascii_uppercase()
        }
        _ => raw.to_owned(),
    };
    let modifiers = keystroke.modifiers;
    let mut parts = Vec::with_capacity(5);
    for (pressed, name) in [
        (modifiers.control, "Ctrl"),
        (modifiers.platform, "Meta"),
        (modifiers.alt, "Alt"),
        (modifiers.shift, "Shift"),
    ] {
        if pressed {
            parts.push(name);
        }
    }
    parts.push(&key);
    Some(parts.join("+"))
}
