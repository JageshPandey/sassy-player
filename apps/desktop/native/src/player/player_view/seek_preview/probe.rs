//! Opt-in Windows integration check for real pointer events and D3D11 playback.
use std::time::{Duration, Instant};

use gpui::{MouseMoveEvent, PlatformInput, point};
use sassy_core::PlaybackCommand;

use super::*;

pub(in crate::player::player_view) async fn run(
    window: gpui::WindowHandle<PlayerView>,
    cx: &mut gpui::AsyncApp,
) -> anyhow::Result<()> {
    let executor = cx.background_executor().clone();
    let wait = |ms| executor.timer(Duration::from_millis(ms));
    let main = window.update(cx, |v, w, cx| {
        if v.ui.playing {
            v.playback(PlaybackCommand::TogglePlayback, cx);
        }
        // Keep the transport mounted on an inactive test window.
        v.seek_preview = Some(v.ui.position);
        v.activity(cx);
        cx.notify();
        w.window_handle()
    })?;
    wait(520).await;
    let pointer = |cx: &mut gpui::AsyncApp, position| {
        main.update(cx, |_, w, cx| {
            w.dispatch_event(
                PlatformInput::MouseMove(MouseMoveEvent {
                    position,
                    pressed_button: None,
                    modifiers: Default::default(),
                }),
                cx,
            );
        })
    };
    let (center, before) = window.update(cx, |v, w, _| {
        let size = w.viewport_size();
        let compact = v.playback_toolbar_layout(size.width).compact;
        (
            point(
                size.width / 2.,
                size.height - px(if compact { 71. } else { 83. }),
            ),
            v.ui.position,
        )
    })?;
    let entered = Instant::now();
    pointer(cx, center)?;
    let shown = |v: &PlayerView| {
        v.timeline_preview
            .scrub
            .as_ref()
            .and_then(|s| s.shown.as_ref())
            .map(|(at, _)| *at)
    };
    while window.update(cx, |v, _, _| shown(v))?.is_none() {
        anyhow::ensure!(
            entered.elapsed() < Duration::from_secs(3),
            "rail missed at {center:?}"
        );
        wait(4).await;
    }
    eprintln!("preview from pointer entry {:?}", entered.elapsed());
    let mut pictures = std::collections::BTreeSet::new();
    let sweep = Instant::now();
    for step in 0..120 {
        pointer(cx, point(center.x - px(step as f32), center.y))?;
        wait(12).await;
        pictures.extend(window.update(cx, |v, _, _| shown(v))?);
    }
    eprintln!(
        "preview sweep {} pictures for 120 positions in {:?}",
        pictures.len(),
        sweep.elapsed()
    );
    anyhow::ensure!(
        pictures.len() > 20,
        "the preview did not follow the pointer"
    );
    window.update(cx, |v, _, _| {
        assert!((v.ui.position - before).abs() < 0.15, "playback moved");
    })?;
    pointer(cx, point(center.x, px(30.)))?;
    window.update(cx, |v, _, cx| {
        assert!(!v.seek_preview_open());
        v.send("timelinePreview", serde_json::json!(false), cx);
        assert!(v.timeline_preview.scrub.is_none());
        v.send("timelinePreview", serde_json::json!(true), cx);
    })?;
    Ok(())
}
