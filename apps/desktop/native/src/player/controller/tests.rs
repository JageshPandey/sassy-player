use std::fs;

use serde_json::json;

use super::*;

const PUBLIC_STREAM: &str = "https://example.com/public.m3u8";
const PRIVATE_STREAM: &str = "https://example.com/private.m3u8";

fn test_controller(directory: &Path) -> Result<Controller> {
    let mut preferences = Preferences::new(directory.join("sassy-settings.redb"));
    preferences.set(preferences::SHORTCUTS, Some("{}".into()));
    preferences.flush()?;
    Ok(Controller::with_storage(directory.to_owned(), Vec::new()))
}

#[test]
fn mouse_and_idle_preferences_are_independent_of_keyboard_shortcuts() -> Result<()> {
    use crate::player::interaction::{Gesture, MouseAction, MouseBindings};
    let profile = tempfile::tempdir()?;
    let mut c = test_controller(profile.path())?;
    let keyboard = c.ui.shortcut_bindings.clone();
    assert_eq!(c.ui.hide_delay, 2);
    assert_eq!(c.ui.mouse.get(Gesture::Single), MouseAction::PlayPause);
    assert_eq!(c.ui.mouse.get(Gesture::Double), MouseAction::Fullscreen);
    assert_eq!(c.ui.mouse.get(Gesture::Right), MouseAction::Menu);
    assert_eq!(c.ui.mouse.get(Gesture::Middle), MouseAction::Fullscreen);
    c.action("assignMouse", json!(["single", "fullscreen"]))?;
    c.action("assignMouse", json!(["double", "playPause"]))?;
    c.action("assignMouse", json!(["wheel", "seek"]))?;
    c.action("assignMouse", json!(["single", "volume"]))?;
    c.action("assignMouse", json!(["wheel", "playPause"]))?;
    c.action("controlsIdle", json!(0))?;
    c.action("controlsIdle", json!(999))?;
    assert_eq!(c.ui.shortcut_bindings, keyboard);
    drop(c);
    let mut c = test_controller(profile.path())?;
    assert_eq!(c.ui.mouse.get(Gesture::Single), MouseAction::Fullscreen);
    assert_eq!(c.ui.mouse.get(Gesture::Double), MouseAction::PlayPause);
    assert_eq!(c.ui.mouse.get(Gesture::Wheel), MouseAction::Seek);
    assert_eq!(c.ui.hide_delay, 0);
    c.action("resetShortcuts", Value::Null)?;
    drop(c);
    let c = test_controller(profile.path())?;
    assert_eq!(c.ui.mouse, MouseBindings::default());
    assert_eq!(c.ui.hide_delay, 0);
    Ok(())
}

#[cfg(windows)]
#[test]
fn initial_video_clock_releases_on_present_timeout_or_audio_and_respects_pause() -> Result<()> {
    let profile = tempfile::tempdir()?;
    let mut player = test_controller(profile.path())?;
    let mpv = Arc::new(Mpv::with_initializer(|init| {
        init.set_option("vo", "null")?;
        init.set_option("ao", "null")
    })?);
    player.current = Some(Media::local("movie.mp4".to_owned()));
    player.mpv = Some(mpv.clone());
    player.ui.loaded = true;

    player.prepare_first_frame(&mpv)?;
    assert!(mpv.get_property::<bool>("pause")? && player.needs_poll());
    player.release_startup_clock();
    assert!(!mpv.get_property::<bool>("pause")?);

    player.prepare_first_frame(&mpv)?;
    player.execute(PlaybackCommand::TogglePlayback)?;
    player.release_startup_clock();
    assert!(mpv.get_property::<bool>("pause")?);
    player.prepare_first_frame(&mpv)?;
    player.execute(PlaybackCommand::SetPaused(true))?;
    player.release_startup_clock();
    assert!(mpv.get_property::<bool>("pause")?);

    player.prepare_first_frame(&mpv)?;
    player.ui.loaded = false;
    player.refresh(player.first_frame_deadline.unwrap())?;
    assert!(!mpv.get_property::<bool>("pause")?);
    player.prepare_first_frame(&mpv)?;
    player.ui.audio_only = true;
    player.refresh(Instant::now())?;
    assert!(!mpv.get_property::<bool>("pause")?);
    player.prepare_first_frame(&mpv)?;
    player.execute(PlaybackCommand::Stop)?;
    assert!(player.first_frame_deadline.is_none());
    player.detach_playback_core();
    player.current = Some(Media::stream(PUBLIC_STREAM.into(), "Live".into()));
    player.prepare_first_frame(&mpv)?;
    assert!(player.first_frame_deadline.is_none());
    Ok(())
}

#[test]
fn pending_history_resumes_immediately_and_cannot_refill_a_cleared_list() -> Result<()> {
    let profile = tempfile::tempdir()?;
    let mut controller = test_controller(profile.path())?;
    let movie = profile.path().join("saved.mp4");
    fs::write(&movie, [])?;
    let paths = vec![movie.to_string_lossy().into_owned()];
    controller.execute(PlaybackCommand::Open(paths.clone()))?;
    controller.ui.loaded = true;
    controller.ui.duration = 100.;
    controller.ui.position = 14.;
    controller.persist_history();
    let before = controller.plugin_history();
    controller.ui.position = 46.;
    controller.execute(PlaybackCommand::Open(paths))?;
    assert_eq!(before[0].position, 14.);
    assert_eq!(controller.pending_resume, Some(46.));
    assert_eq!(controller.ui.history[0].position, 46.);
    controller.ui.loaded = true;
    controller.ui.duration = 100.;
    controller.ui.position = 48.;
    controller.persist_history();
    controller.action("clearHistory", Value::Null)?;
    assert!(controller.plugin_history().is_empty());
    drop(controller);
    let restored = test_controller(profile.path())?;
    assert!(restored.ui.history.is_empty());
    Ok(())
}

#[test]
fn late_subtitle_discovery_keeps_manual_selection_and_cancels_on_stop() -> Result<()> {
    let profile = tempfile::tempdir()?;
    let file = profile.path().join("scene.y4m");
    let mut data = b"YUV4MPEG2 W16 H16 F5:1 Ip A1:1 C420jpeg\n".to_vec();
    for _ in 0..40 {
        data.extend_from_slice(b"FRAME\n");
        data.extend([80; 384]);
    }
    fs::write(&file, data)?;
    let mut controller = Controller::with_storage(profile.path().into(), vec![file]);
    let mpv = Arc::new(Mpv::with_initializer(|init| {
        init.set_option("vo", "null")?;
        init.set_option("ao", "null")?;
        init.set_option("sub-auto", "no")?;
        init.set_option("keep-open", true)
    })?);
    controller.attach_playback_core(mpv.clone())?;
    let deadline = Instant::now() + Duration::from_secs(5);
    while !controller.ui.loaded || controller.subtitles_pending() {
        controller.refresh(Instant::now())?;
        anyhow::ensure!(Instant::now() < deadline, "media load timeout");
        std::thread::sleep(Duration::from_millis(5));
    }
    controller.execute(PlaybackCommand::SetPaused(true))?;
    let path = controller.current.as_ref().unwrap().source.clone();
    fs::write(
        profile.path().join("scene-es.srt"),
        b"1\n00:00:00,000 --> 00:00:02,000\nHello\n",
    )?;
    controller
        .sidecars
        .request(controller.media_generation(), path.clone(), None);
    controller.select_track("subtitle", None)?;
    assert!(controller.subtitles_pending() && controller.needs_poll());
    while controller.subtitles_pending() {
        controller.refresh(Instant::now())?;
        anyhow::ensure!(Instant::now() < deadline, "subtitle discovery timeout");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(controller.sidecar_tracks.len(), 1);
    assert!(
        !controller
            .ui
            .tracks
            .iter()
            .any(|t| t.kind == "sub" && t.selected)
    );
    controller
        .sidecars
        .request(controller.media_generation(), path, None);
    controller.execute(PlaybackCommand::Stop)?;
    assert!(!controller.subtitles_pending());
    assert!(!controller.subtitle_selected());
    Ok(())
}

#[test]
fn snapshot_does_not_flush_pending_settings() -> Result<()> {
    let profile = tempfile::tempdir()?;
    let mut controller = test_controller(profile.path())?;
    controller.action("incognito", json!(true))?;
    controller.settings_due = Some(Instant::now());
    assert!(controller.browser_cache_directory().is_none());
    assert!(controller.snapshot().incognito);
    assert!(controller.settings_due.is_some());
    controller.poll();
    assert!(controller.settings_due.is_none());
    Ok(())
}

#[test]
fn snapshots_share_lists_and_keep_previous_selection_and_bindings() -> Result<()> {
    let profile = tempfile::tempdir()?;
    let mut controller = test_controller(profile.path())?;
    let paths: Vec<_> = ["a.mp4", "b.mp4", "c.mp4"]
        .map(|name| profile.path().join(name))
        .into();
    for path in &paths {
        fs::write(path, [])?;
    }
    let paths: Vec<_> = paths
        .into_iter()
        .map(|path| path.to_string_lossy().into_owned())
        .collect();
    controller.execute(PlaybackCommand::Open(paths[..2].to_vec()))?;
    assert_eq!(
        controller.playlist_path(false, 1),
        Some(Path::new(&paths[1]))
    );
    assert!(controller.playlist_path(false, 2).is_none());
    let first = controller.snapshot();
    controller.execute(PlaybackCommand::Next)?;
    let second = controller.snapshot();
    assert!(Arc::ptr_eq(&first.queue, &second.queue));
    assert!(Arc::ptr_eq(
        &first.shortcut_bindings,
        &second.shortcut_bindings
    ));
    assert!(Arc::ptr_eq(&first.shortcut_rows, &second.shortcut_rows));
    assert_eq!(first.queue_index, Some(0));
    assert_eq!(second.queue_index, Some(1));
    assert!(!second.queued_next);
    controller.action("loop", json!("all"))?;
    assert!(controller.ui.queued_next);
    controller.execute(PlaybackCommand::Next)?;
    assert_eq!(controller.snapshot().queue_index, Some(0));
    controller.execute(PlaybackCommand::Append(paths))?;
    assert_eq!(controller.ui.queue.len(), 3);
    assert_eq!(first.queue.len(), 2);
    assert_eq!(controller.ui.queue_index, Some(0));
    let (action, old) = first.shortcut_bindings.first_key_value().unwrap();
    controller.action("setShortcuts", json!([action, ["ctrl-alt-k"]]))?;
    assert_eq!(first.shortcut_bindings.get(action), Some(old));
    assert_eq!(controller.ui.shortcut_bindings[action], "ctrl-alt-k");
    Ok(())
}

#[test]
fn failed_startup_can_retry_the_queued_file() -> Result<()> {
    let profile = tempfile::tempdir()?;
    let path = profile.path().join("retry.mp4");
    fs::write(&path, [])?;
    let mut controller = Controller::with_storage(profile.path().into(), vec![path]);
    assert!(controller.awaiting_playback_core());
    controller.playback_core_failed(anyhow::anyhow!("startup failed"));
    let failed = controller.snapshot();
    assert!(!failed.loading && !failed.loaded && failed.media.is_none());
    assert_eq!(failed.error.as_deref(), Some("startup failed"));
    assert!(!controller.awaiting_playback_core());
    controller.execute(PlaybackCommand::Restart)?;
    assert!(controller.awaiting_playback_core());
    assert!(controller.snapshot().error.is_none());
    Ok(())
}

#[test]
fn headless_session_switches_seeks_stops_and_reopens() -> Result<()> {
    fn attach(controller: &mut Controller) -> Result<()> {
        let mpv = Mpv::with_initializer(|init| {
            init.set_option("vo", "null")?;
            init.set_option("ao", "null")?;
            init.set_option("keep-open", true)
        })?;
        controller.attach_playback_core(Arc::new(mpv))
    }
    fn wait_until(controller: &mut Controller, ready: impl Fn(&Controller) -> bool) -> Result<()> {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            controller.refresh(Instant::now())?;
            if ready(controller) {
                return Ok(());
            }
            anyhow::ensure!(
                Instant::now() < deadline,
                "Playback timed out at index {:?}, loaded={}, playing={}, advancing={}, time={}/{}, EOF={}, error={:?}",
                controller.ui.queue_index,
                controller.ui.loaded,
                controller.ui.playing,
                controller.ui.advancing,
                controller.ui.position,
                controller.ui.duration,
                controller.session.ended(),
                controller.ui.error
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    let profile = tempfile::tempdir()?;
    let mut data = b"YUV4MPEG2 W16 H16 F5:1 Ip A1:1 C420jpeg\n".to_vec();
    for _ in 0..50 {
        data.extend_from_slice(b"FRAME\n");
        data.extend([80; 384]);
    }
    let a = profile.path().join("a.y4m");
    let b = profile.path().join("b.y4m");
    fs::write(&a, &data)?;
    fs::write(&b, data)?;
    let mut controller = Controller::with_storage(profile.path().into(), vec![a, b.clone()]);
    attach(&mut controller)?;
    wait_until(&mut controller, |c| c.ui.loaded && c.ui.duration > 0.)?;
    let before = controller.snapshot();
    assert!(!before.tracks.is_empty());
    assert!(Arc::ptr_eq(&before.tracks, &controller.snapshot().tracks));
    controller.execute(PlaybackCommand::SeekTo(4.))?;
    controller.execute(PlaybackCommand::Next)?;
    controller.execute(PlaybackCommand::Previous)?;
    controller.execute(PlaybackCommand::Select(1))?;
    wait_until(&mut controller, |c| c.ui.loaded && c.ui.position > 0.)?;
    assert!(!controller.session.seeking());
    assert_eq!(controller.ui.queue_index, Some(1));
    let path = controller
        .mpv
        .as_ref()
        .unwrap()
        .get_property::<String>("path")?;
    assert!(media::same_local_path(Path::new(&path), &b));
    controller.execute(PlaybackCommand::TogglePlayback)?;
    wait_until(&mut controller, |c| !c.ui.playing)?;
    let paused_at = controller.ui.position;
    controller.execute(PlaybackCommand::FrameForward)?;
    wait_until(&mut controller, |c| {
        !c.ui.playing && c.ui.position > paused_at
    })?;
    controller.execute(PlaybackCommand::TogglePlayback)?;
    wait_until(&mut controller, |c| c.ui.advancing)?;
    controller.action("loop", json!("all"))?;
    controller.execute(PlaybackCommand::SeekTo(9.6))?;
    wait_until(&mut controller, |c| {
        c.ui.loaded && c.ui.queue_index == Some(0) && c.ui.advancing
    })?;
    controller.action("loop", json!("off"))?;
    controller.execute(PlaybackCommand::Previous)?;
    assert_eq!(controller.ui.queue_index, Some(0));
    controller.execute(PlaybackCommand::Next)?;
    wait_until(&mut controller, |c| {
        c.ui.loaded && c.ui.queue_index == Some(1)
    })?;
    controller.execute(PlaybackCommand::Stop)?;
    assert!(controller.should_release_playback_core());
    controller.detach_playback_core();
    assert!(controller.snapshot().media.is_none());
    controller.execute(PlaybackCommand::Restart)?;
    attach(&mut controller)?;
    wait_until(&mut controller, |c| c.ui.loaded && c.ui.advancing)?;
    assert_eq!(controller.ui.queue_index, Some(1));
    Ok(())
}

#[cfg(windows)]
#[test]
fn frame_generation_resolution_defaults_to_original_and_survives_restart() -> Result<()> {
    let profile = tempfile::tempdir()?;
    let mut controller = test_controller(profile.path())?;
    assert_eq!(
        controller.frame_generation_resolution(),
        FrameGenerationResolution::Original
    );

    controller.set_frame_generation_resolution(FrameGenerationResolution::P1080);
    drop(controller);

    let restored = Controller::with_storage(profile.path().to_owned(), Vec::new());
    assert_eq!(
        restored.frame_generation_resolution(),
        FrameGenerationResolution::P1080
    );
    Ok(())
}

#[test]
fn plugin_playback_control_preferences_survive_restart_independently() -> Result<()> {
    let profile = tempfile::tempdir()?;
    let mut controller = test_controller(profile.path())?;
    let hidden = "dev.sassyplayer.xefg";
    let shown = "dev.sassyplayer.capture.tools";
    assert!(controller.plugin_playback_control_visible(hidden, true));
    assert!(!controller.plugin_playback_control_visible(shown, false));

    controller.set_plugin_playback_control_visible(hidden, false);
    controller.set_plugin_playback_control_visible(shown, true);
    drop(controller);

    let restored = Controller::with_storage(profile.path().to_owned(), Vec::new());
    assert!(!restored.plugin_playback_control_visible(hidden, true));
    assert!(restored.plugin_playback_control_visible(shown, false));
    assert!(restored.plugin_enabled(hidden, true));
    assert!(!restored.plugin_enabled(shown, false));
    Ok(())
}

#[test]
fn playback_bar_reset_restores_native_and_plugin_defaults_across_restarts() -> Result<()> {
    use crate::player::toolbar::NativePlaybackControl;

    let profile = tempfile::tempdir()?;
    let mut controller = test_controller(profile.path())?;
    let control = NativePlaybackControl::Tracks;
    let plugin = "dev.sassyplayer.capture.tools";
    assert!(controller.native_playback_control_visible(control));

    controller.action("toggleNativePlaybackControl", json!(control.action()))?;
    controller.set_plugin_playback_control_visible(plugin, false);
    controller.set_plugin_enabled(plugin, false);
    drop(controller);

    let mut restored = Controller::with_storage(profile.path().to_owned(), Vec::new());
    assert!(!restored.native_playback_control_visible(control));
    assert!(!restored.plugin_playback_control_visible(plugin, true));
    restored.action("resetPlaybackBar", Value::Null)?;
    drop(restored);

    let restored = Controller::with_storage(profile.path().to_owned(), Vec::new());
    assert!(restored.native_playback_control_visible(control));
    assert!(restored.plugin_playback_control_visible(plugin, true));
    assert!(!restored.plugin_enabled(plugin, true));
    Ok(())
}

#[test]
fn native_capture_and_typography_preferences_survive_restart() -> Result<()> {
    use sassy_plugin_sdk::{
        ImageFormat, RecordingAcceleration, RecordingCodec, RecordingEncoding, RecordingFormat,
        SubtitleStyleSetting,
    };

    let profile = tempfile::tempdir()?;
    let mut controller = test_controller(profile.path())?;
    let directory = profile.path().join("captures");
    let mut options = controller.capture_options().clone();
    assert_eq!(options.image_format, ImageFormat::Png);
    assert_eq!(options.recording_format, RecordingFormat::Mkv);
    assert_eq!(options.encoding, RecordingEncoding::default());
    assert!(options.directory.is_none());
    options.image_format = ImageFormat::Webp;
    options.recording_format = RecordingFormat::Mp4;
    options.encoding = RecordingEncoding {
        codec: RecordingCodec::Hevc,
        acceleration: RecordingAcceleration::Hardware,
    };
    options.directory = Some(directory.clone());
    options.reveal = true;
    controller.set_capture_options(options)?;
    controller.set_subtitle_style(SubtitleStyleSetting::FontSize { value: 56. })?;
    drop(controller);

    let mut controller = Controller::with_storage(profile.path().to_owned(), Vec::new());
    let restored = controller.capture_options();
    assert_eq!(restored.output_directory()?, directory);
    assert_eq!(restored.image_format, ImageFormat::Webp);
    assert_eq!(restored.recording_format, RecordingFormat::Mp4);
    assert_eq!(restored.encoding.codec, RecordingCodec::Hevc);
    assert_eq!(
        restored.encoding.acceleration,
        RecordingAcceleration::Hardware
    );
    assert!(restored.reveal);
    assert_eq!(controller.subtitle_style().font_size, 56.);
    let mut expected = SubtitleStyle::default();
    expected.set(SubtitleStyleSetting::FontSize { value: 56. })?;
    assert_eq!(controller.subtitle_style(), &expected);
    controller.reset_subtitle_style()?;
    drop(controller);

    let controller = Controller::with_storage(profile.path().to_owned(), Vec::new());
    assert_eq!(controller.subtitle_style(), &SubtitleStyle::default());
    Ok(())
}

#[cfg(windows)]
#[test]
fn each_effect_restores_its_own_physical_gpu() -> Result<()> {
    let profile = tempfile::tempdir()?;
    let mut controller = test_controller(profile.path())?;
    controller.set_compute_gpu(VideoEffect::NeuralRendering, Some(ComputeGpuId([7; 16])));
    controller.set_compute_gpu(VideoEffect::FrameGeneration, Some(ComputeGpuId([1; 16])));
    drop(controller);

    let mut restored = Controller::with_storage(profile.path().to_owned(), Vec::new());
    assert_eq!(
        restored.compute_gpus().neural_rendering,
        Some(ComputeGpuId([7; 16]))
    );
    assert_eq!(
        restored.compute_gpus().frame_generation,
        Some(ComputeGpuId([1; 16]))
    );
    restored.set_compute_gpu(VideoEffect::FrameGeneration, None);
    drop(restored);
    let restored = Controller::with_storage(profile.path().to_owned(), Vec::new());
    assert_eq!(
        restored.compute_gpus().neural_rendering,
        Some(ComputeGpuId([7; 16]))
    );
    assert_eq!(restored.compute_gpus().frame_generation, None);
    Ok(())
}

#[cfg(windows)]
#[test]
fn neural_rendering_parameters_are_clamped_and_restored() -> Result<()> {
    let profile = tempfile::tempdir()?;
    let mut controller = test_controller(profile.path())?;
    assert_eq!(controller.neural_rendering_parameters().strength, 75);
    assert_eq!(controller.neural_rendering_parameters().detail, 100);

    controller.set_neural_rendering_parameters(NeuralRenderingParameters {
        strength: 120,
        detail: 48,
        tone: 72,
        skin_detail: 65,
        skin_mask: true,
        style: crate::player::video::NeuralRenderingStyle::Cinema,
        max_fps: 24,
    });
    drop(controller);

    let restored = Controller::with_storage(profile.path().to_owned(), Vec::new());
    assert_eq!(restored.neural_rendering_parameters().strength, 100);
    assert_eq!(restored.neural_rendering_parameters().detail, 48);
    assert_eq!(restored.neural_rendering_parameters().tone, 72);
    assert_eq!(restored.neural_rendering_parameters().skin_detail, 65);
    assert!(restored.neural_rendering_parameters().skin_mask);
    assert_eq!(
        restored.neural_rendering_parameters().style,
        crate::player::video::NeuralRenderingStyle::Cinema
    );
    assert_eq!(restored.neural_rendering_parameters().max_fps, 24);
    let legacy: NeuralRenderingParameters = serde_json::from_str(r#"{"strength":80,"detail":52}"#)?;
    assert_eq!(
        legacy,
        NeuralRenderingParameters {
            strength: 80,
            detail: 52,
            ..NeuralRenderingParameters::default()
        }
    );
    Ok(())
}

#[test]
fn incognito_keeps_saved_history_visible_and_skips_new_streams() -> Result<()> {
    let profile = tempfile::tempdir()?;
    let directory = profile.path();
    let file = directory.join("previous.mp4");
    fs::write(&file, [])?;
    let mut controller = test_controller(directory)?;
    controller.execute(PlaybackCommand::Open(vec![
        file.to_string_lossy().into_owned(),
    ]))?;
    controller.ui.loaded = true;
    controller.ui.position = 20.;
    controller.ui.duration = 100.;
    controller.action("stopPlayback", Value::Null)?;
    controller.action("submitStream", json!(PUBLIC_STREAM))?;
    assert!(controller.playlist_path(false, 0).is_none());
    assert_eq!(controller.playlist_path(true, 0), Some(file.as_path()));
    controller.action("stopPlayback", Value::Null)?;

    controller.action("openNetworkStream", Value::Null)?;
    assert_eq!(controller.ui.history[0].name, "previous.mp4");
    assert_eq!(controller.ui.stream.as_ref().unwrap().history.len(), 1);
    controller.action("incognito", json!(true))?;
    assert_eq!(controller.snapshot().history[0].position, 20.);
    assert_eq!(controller.ui.stream.as_ref().unwrap().history.len(), 1);
    controller.action("historyItem", json!(0))?;
    assert_eq!(controller.current.as_ref().unwrap().name, "previous.mp4");
    assert_eq!(controller.pending_resume, Some(0.));
    controller.action("streamHistoryItem", json!(0))?;
    assert_eq!(controller.current.as_ref().unwrap().source, PUBLIC_STREAM);
    controller.action("submitStream", json!(PRIVATE_STREAM))?;
    drop(controller);

    let mut controller = Controller::with_storage(directory.to_owned(), Vec::new());
    assert!(controller.ui.incognito);
    assert_eq!(controller.ui.history.len(), 1);
    assert_eq!(controller.ui.history[0].name, "previous.mp4");
    controller.action("openNetworkStream", Value::Null)?;
    assert_eq!(controller.ui.stream.as_ref().unwrap().history.len(), 1);
    assert_eq!(controller.stream_history[0].url, PUBLIC_STREAM);
    Ok(())
}

#[test]
fn leaving_incognito_does_not_record_the_current_playback() -> Result<()> {
    let profile = tempfile::tempdir()?;
    let directory = profile.path();
    let public = directory.join("public.mp4");
    let private = directory.join("private.mp4");
    fs::write(&public, [])?;
    fs::write(&private, [])?;
    let mut controller = test_controller(directory)?;
    controller.execute(PlaybackCommand::Open(vec![
        public.to_string_lossy().into_owned(),
    ]))?;
    controller.ui.loaded = true;
    controller.ui.position = 20.;
    controller.ui.duration = 100.;
    controller.persist_history();

    controller.action("incognito", json!(true))?;
    controller.ui.position = 70.;
    controller.action("incognito", json!(false))?;
    controller.action("stopPlayback", Value::Null)?;
    assert_eq!(controller.ui.history[0].position, 20.);

    controller.action("incognito", json!(true))?;
    controller.execute(PlaybackCommand::Open(vec![
        public.to_string_lossy().into_owned(),
    ]))?;
    assert_eq!(controller.pending_resume, Some(0.));
    controller.execute(PlaybackCommand::Open(vec![
        private.to_string_lossy().into_owned(),
    ]))?;
    controller.ui.loaded = true;
    controller.ui.position = 60.;
    controller.ui.duration = 100.;
    controller.persist_history();
    assert_eq!(controller.ui.history.len(), 1);
    controller.action("incognito", json!(false))?;
    drop(controller);

    let mut controller = Controller::with_storage(directory.to_owned(), Vec::new());
    assert_eq!(controller.ui.history.len(), 1);
    assert_eq!(controller.ui.history[0].position, 20.);
    controller.execute(PlaybackCommand::Open(vec![
        public.to_string_lossy().into_owned(),
    ]))?;
    controller.ui.loaded = true;
    controller.ui.position = 40.;
    controller.ui.duration = 100.;
    controller.action("stopPlayback", Value::Null)?;
    assert_eq!(controller.ui.history[0].position, 40.);
    Ok(())
}

#[test]
fn private_browser_restores_only_the_explicit_folder_across_restarts() -> Result<()> {
    let profile = tempfile::tempdir()?;
    let folder = profile.path().join("Dossier é");
    std::fs::create_dir(&folder)?;
    {
        let mut controller = test_controller(profile.path())?;
        controller.action("incognito", json!(true))?;
        controller.remember_media_directory(&folder);
        controller.remember_playback_directory(&profile.path().join("private media"));
        assert!(controller.browser_cache_directory().is_none());
    }
    let controller = test_controller(profile.path())?;
    assert!(controller.ui.incognito);
    assert_eq!(controller.media_browser_directory(), Some(folder));
    assert!(controller.history.is_empty());
    assert!(controller.browser_cache_directory().is_none());
    Ok(())
}

#[test]
fn private_playback_keeps_explicit_app_and_plugin_preferences() -> Result<()> {
    let profile = tempfile::tempdir()?;
    let mut controller = test_controller(profile.path())?;
    controller.save_plugin_preference("one@digest", "saved".into());
    assert!(controller.plugin_preference("one@other").is_none());
    assert!(controller.plugin_preference("two@digest").is_none());
    controller.action("incognito", json!(true))?;
    controller.action("quietKeyboard", json!(true))?;
    assert!(controller.ui.timeline_preview);
    controller.action("timelinePreview", json!(false))?;
    controller.action("timelinePreviewSize", json!("large"))?;
    controller.action("timelinePreviewSize", json!("huge"))?;
    controller.save_plugin_preference("one@digest", "chosen".into());
    controller.set_subtitle_style(SubtitleStyleSetting::LineSpacing { value: -3.4 })?;
    controller.save_plugin_preference("settings:demo", r#"{"family":"Nirmala UI"}"#.into());
    drop(controller);
    let controller = test_controller(profile.path())?;
    assert_eq!(
        controller.plugin_preference("one@digest").as_deref(),
        Some("chosen")
    );
    assert!(controller.ui.incognito && controller.ui.quiet_keyboard);
    assert!(!controller.ui.timeline_preview);
    assert_eq!(controller.ui.timeline_preview_size.id(), "large");
    assert_eq!(controller.subtitle_style.line_spacing, -3.4);
    assert_eq!(
        controller.plugin_preference("settings:demo").as_deref(),
        Some(r#"{"family":"Nirmala UI"}"#)
    );
    assert!(controller.plugin_preference("two@digest").is_none());
    Ok(())
}

#[cfg(windows)]
#[test]
fn picture_preferences_commit_and_reset() -> Result<()> {
    let profile = tempfile::tempdir()?;
    let mut controller = test_controller(profile.path())?;
    let mut pic = controller.picture;
    pic.levels[1] = 23;
    pic.sdr_only = true;
    controller.adjust_picture(pic)?;
    drop(controller);
    let mut restored = test_controller(profile.path())?;
    assert_eq!(restored.picture, pic);
    restored.adjust_picture(Default::default())?;
    drop(restored);
    assert_eq!(test_controller(profile.path())?.picture, Default::default());
    Ok(())
}

#[test]
fn control_denies_stopped_private_queue_until_replacement() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut controller = test_controller(dir.path())?;
    controller.action("incognito", json!(true))?;
    controller.open_stream(PRIVATE_STREAM)?;
    let private = controller.media_generation();
    controller.execute(PlaybackCommand::Stop)?;
    controller.action("incognito", json!(false))?;
    assert!(controller.control_blocked());
    assert!(controller.queue_paths().is_empty());
    controller.open_stream(PUBLIC_STREAM)?;
    assert!(!controller.control_blocked());
    assert_ne!(private, controller.media_generation());
    Ok(())
}

#[test]
fn context_menu_is_compact_configurable_and_independent_of_playback_bar() -> Result<()> {
    let profile = tempfile::tempdir()?;
    let mut c = test_controller(profile.path())?;
    let plugin = "plugin:example.inspector:inspect";
    let menu = |controller: &mut Controller| -> Result<Vec<String>> {
        controller.action("context", json!({"x":1,"y":2}))?;
        let items = &controller.ui.context.as_ref().unwrap().items;
        assert!(!items.first().unwrap().divider && !items.last().unwrap().divider);
        assert!(
            !items
                .windows(2)
                .any(|pair| pair[0].divider && pair[1].divider)
        );
        Ok(items
            .iter()
            .filter(|i| !i.divider)
            .map(|i| i.id.clone())
            .collect())
    };
    let defaults = menu(&mut c)?;
    assert_eq!(
        defaults,
        [
            "openMedia",
            "openNetworkStream",
            "togglePlaylist",
            "cycleLoop",
            "toggleEqualizer",
            "toggleFullscreen",
            "toggleAlwaysOnTop",
            "openSettings"
        ]
    );
    c.current = Some(Media::local("movie.mp4".to_owned()));
    c.ui.loaded = true;
    c.ui.video_aspect_ratio = Some(16. / 9.);
    assert_eq!(
        menu(&mut c)?,
        [
            "openMedia",
            "openNetworkStream",
            "togglePlaylist",
            "cycleLoop",
            "toggleEqualizer",
            "openFileLocation",
            "mediaProperties",
            "takeScreenshot",
            "toggleView",
            "fitWindowToVideo",
            "toggleFullscreen",
            "pictureInPicture",
            "toggleAlwaysOnTop",
            "openSettings"
        ]
    );
    c.current = None;
    c.ui.loaded = false;
    c.ui.video_aspect_ratio = None;
    c.ui.menu =
        super::super::menu::Preferences::restore(Some(r#"["togglePlaylist","toggleFullscreen"]"#));
    assert_eq!(menu(&mut c)?, defaults);
    assert!(!c.ui.menu.visible(plugin));
    for id in [
        "openMedia",
        "openNetworkStream",
        "openSettings",
        "togglePlayback",
        "togglePlaylist",
        "cycleLoop",
        "toggleEqualizer",
        "toggleFullscreen",
        plugin,
    ] {
        c.action("toggleMenuItem", json!(id))?;
    }
    c.ui.playing = true;
    assert_eq!(
        menu(&mut c)?,
        ["togglePlayback", "toggleAlwaysOnTop", "openSettings"]
    );
    assert_eq!(
        c.ui.context.as_ref().unwrap().items[0].icon.as_deref(),
        Some("pause")
    );
    drop(c);
    let mut restored = Controller::with_storage(profile.path().to_owned(), Vec::new());
    assert!(restored.ui.menu.visible(plugin));
    assert!(!restored.ui.menu.visible("togglePlaylist"));
    assert!(!restored.ui.menu.visible("toggleFullscreen"));
    assert!(restored.ui.menu.visible("togglePlayback"));
    restored.action("resetPlaybackBar", Value::Null)?;
    assert!(!restored.ui.menu.visible("openMedia"));
    restored.action("resetMenu", Value::Null)?;
    drop(restored);
    let mut restored = Controller::with_storage(profile.path().to_owned(), Vec::new());
    assert!(!restored.ui.menu.visible(plugin));
    assert_eq!(menu(&mut restored)?, defaults);
    Ok(())
}

#[test]
fn the_menu_shows_and_changes_the_loop_mode_and_stays_open() -> Result<()> {
    let profile = tempfile::tempdir()?;
    let mut c = test_controller(profile.path())?;
    c.action("loop", json!("off"))?;
    c.action("context", json!({"x":1,"y":2}))?;
    let shown = |c: &Controller| {
        let menu = c.ui.context.as_ref().unwrap();
        let item = menu.items.iter().find(|i| i.id == "cycleLoop").unwrap();
        (c.ui.loop_mode.clone(), item.shortcut.clone().unwrap())
    };
    for (mode, name) in [("one", "This video"), ("all", "Playlist"), ("off", "Off")] {
        c.action("contextItem", json!("cycleLoop"))?;
        assert_eq!(shown(&c), (mode.to_owned(), name.to_owned()));
    }
    Ok(())
}

#[test]
fn an_action_can_have_several_keys_and_a_key_has_one_action() -> Result<()> {
    let profile = tempfile::tempdir()?;
    let open = || Controller::with_storage(profile.path().to_owned(), Vec::new());
    let mut c = open();
    assert_eq!(
        c.ui.shortcut_keys("toggleFullscreen"),
        ["F", "Enter", "F11"]
    );
    assert_eq!(c.ui.shortcut_owner("K"), Some("togglePlayback"));
    c.action("setShortcuts", json!(["restart", ["R", "K", "F", "K"]]))?;
    assert_eq!(c.ui.shortcut_keys("restart"), ["R", "K", "F"]);
    // The next key moves up when an action loses its first one.
    assert_eq!(c.ui.shortcut_keys("toggleFullscreen"), ["Enter", "F11"]);
    assert_eq!(c.ui.shortcut_keys("togglePlayback"), ["Space"]);
    c.action("setShortcuts", json!(["openMedia", []]))?;
    drop(c);
    let mut c = open();
    assert_eq!(c.ui.shortcut_keys("restart"), ["R", "K", "F"]);
    assert_eq!(c.ui.shortcut_keys("toggleFullscreen"), ["Enter", "F11"]);
    assert!(c.ui.shortcut_keys("openMedia").is_empty());
    assert_eq!(c.ui.shortcut_owner("Ctrl+O"), None);
    c.action("resetShortcuts", Value::Null)?;
    drop(c);
    let c = open();
    for row in c.ui.shortcut_rows.iter() {
        assert_eq!(row.keys, Controller::default_shortcuts(&row.id));
    }
    Ok(())
}

#[test]
fn the_equalizer_is_saved_and_can_be_opened_from_the_menu() -> Result<()> {
    use crate::player::ui_state::MediaPanel;
    let profile = tempfile::tempdir()?;
    let mut c = test_controller(profile.path())?;
    assert!(!c.sound().enabled);
    c.action("contextItem", json!("toggleEqualizer"))?;
    assert_eq!(c.ui.panel, Some(MediaPanel::Equalizer));
    c.action("openEqualizer", Value::Null)?;
    assert_eq!(c.ui.panel, Some(MediaPanel::Equalizer));
    c.action("soundPreset", json!("bass"))?;
    c.action("soundBand", json!([9, 3.]))?;
    // Unknown bands and values change nothing.
    let sound = c.sound();
    c.action("soundBand", json!([99, 3.]))?;
    c.action("soundPreset", json!("nothing"))?;
    assert_eq!(c.sound(), sound);
    c.flush_settings();
    drop(c);
    let c = test_controller(profile.path())?;
    assert_eq!(c.sound(), sound);
    assert_eq!((c.sound().gains[0], c.sound().gains[9]), (6., 3.));
    Ok(())
}

#[test]
fn settings_always_open_on_the_first_page() -> Result<()> {
    let profile = tempfile::tempdir()?;
    let mut c = test_controller(profile.path())?;
    c.action("openSettings", Value::Null)?;
    c.action("settingsSection", json!("storage"))?;
    // Asking again while the window is open keeps the page.
    c.action("openSettings", Value::Null)?;
    assert_eq!(c.ui.settings.as_deref(), Some("storage"));
    c.action("closeSettings", Value::Null)?;
    c.action("openSettings", Value::Null)?;
    assert_eq!(c.ui.settings.as_deref(), Some("appearance"));
    Ok(())
}

fn drain_folder(controller: &mut Controller) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(5);
    while controller.folder.pending() {
        controller.refresh(Instant::now())?;
        anyhow::ensure!(Instant::now() < deadline, "folder scan timeout");
        std::thread::sleep(Duration::from_millis(5));
    }
    Ok(())
}

#[test]
fn a_single_file_queues_its_folder_but_an_explicit_queue_is_kept() -> Result<()> {
    let profile = tempfile::tempdir()?;
    let folder = tempfile::tempdir()?;
    let path = |name: &str| folder.path().join(name).to_string_lossy().into_owned();
    for name in ["ep 10.mp4", "ep 2.mp4", "ep 1.mp4", "theme.mp3"] {
        fs::write(path(name), [])?;
    }
    let mut c = test_controller(profile.path())?;
    let names = |c: &Controller| {
        c.ui.queue
            .iter()
            .map(|i| i.name.clone())
            .collect::<Vec<_>>()
    };
    c.execute(PlaybackCommand::Open(vec![path("ep 2.mp4")]))?;
    let generation = c.media_generation();
    c.follow_folder(None);
    assert_eq!(names(&c), ["ep 2.mp4"]);
    drain_folder(&mut c)?;
    assert_eq!(names(&c), ["ep 1.mp4", "ep 2.mp4", "ep 10.mp4"]);
    // Playback itself is never reloaded or interrupted.
    assert_eq!(c.media_generation(), generation);
    assert_eq!(c.ui.queue_index, Some(1));
    assert!(c.ui.queued_previous && c.ui.queued_next && !c.ui.playlist);
    c.execute(PlaybackCommand::Next)?;
    assert_eq!(c.current.as_ref().unwrap().name, "ep 10.mp4");

    let chosen = vec![path("ep 10.mp4"), path("ep 1.mp4")];
    c.execute(PlaybackCommand::Open(chosen))?;
    c.follow_folder(None);
    assert!(!c.folder.pending());
    // Files added while the scan runs win over its result.
    c.execute(PlaybackCommand::Open(vec![path("ep 2.mp4")]))?;
    c.follow_folder(None);
    c.execute(PlaybackCommand::Append(vec![path("theme.mp3")]))?;
    drain_folder(&mut c)?;
    assert_eq!(names(&c), ["ep 2.mp4", "theme.mp3"]);
    Ok(())
}

#[test]
fn unusable_files_explain_the_problem_without_stopping_playback() -> Result<()> {
    let profile = tempfile::tempdir()?;
    let missing = profile
        .path()
        .join("gone.mp4")
        .to_string_lossy()
        .into_owned();
    let mut c = test_controller(profile.path())?;
    c.action("language", json!("en-US"))?;
    c.execute(PlaybackCommand::Open(vec![missing.clone()]))?;
    assert!(
        c.ui.error
            .as_ref()
            .unwrap()
            .contains("“gone.mp4” could not be found")
    );
    assert!(c.notice_until.is_none());

    c.current = Some(Media::local("movie.mp4".to_owned()));
    c.execute(PlaybackCommand::Open(vec![missing]))?;
    assert!(c.current.is_some() && c.needs_poll());
    let due = c.notice_until.unwrap();
    c.refresh(due)?;
    assert!(c.ui.error.is_none() && c.notice_until.is_none());
    c.report_unplayable(Some(Media::stream(
        "https://example.com/a".into(),
        "a".into(),
    )));
    assert!(c.ui.error.as_ref().unwrap().contains("stream"));
    Ok(())
}

#[test]
fn speed_steps_stay_exact_and_inside_the_supported_range() {
    let mut speed = 1.;
    for _ in 0..7 {
        speed = stepped_speed(speed, 0.05);
    }
    assert_eq!((speed, ui::speed_label(speed)), (1.35, "1.35x".to_owned()));
    assert_eq!(stepped_speed(1.33, 0.1), 1.45);
    assert_eq!(stepped_speed(3.95, 0.1), 4.);
    assert_eq!(stepped_speed(0.3, -0.1), 0.25);
}

#[test]
fn subtitles_rise_only_as_far_as_the_controls_require() -> Result<()> {
    let profile = tempfile::tempdir()?;
    let mut c = test_controller(profile.path())?;
    let mpv = Arc::new(Mpv::with_initializer(|init| init.set_option("vo", "null"))?);
    c.mpv = Some(mpv.clone());
    let position = || mpv.get_property::<f64>("sub-pos").unwrap();
    c.lift_subtitles(20.);
    assert_eq!(position(), 80.);
    c.set_subtitle_style(SubtitleStyleSetting::Position { value: 95. })?;
    assert_eq!(position(), 78.75);
    c.set_subtitle_style(SubtitleStyleSetting::Position { value: 40. })?;
    assert_eq!(position(), 40.);
    c.reset_subtitle_style()?;
    c.lift_subtitles(0.);
    assert_eq!(position(), 100.);
    Ok(())
}

#[test]
fn sections_are_marked_with_two_keys_saved_and_undone() -> Result<()> {
    use crate::playback_store::Section;
    let profile = tempfile::tempdir()?;
    let mut c = test_controller(profile.path())?;
    let video = profile.path().join("a.mp4");
    std::fs::write(&video, b"video")?;
    c.current = Some(Media::local(video.to_string_lossy().into_owned()));
    c.ui.loaded = true;
    c.ui.duration = 100.;
    let mark = |c: &mut Controller, start: f64, end: f64| -> Result<()> {
        c.ui.position = start;
        c.action("loopStart", Value::Null)?;
        c.ui.position = end;
        c.action("loopEnd", Value::Null)
    };
    let part = |start, end| Section { start, end };
    mark(&mut c, 40., 50.)?;
    assert!(c.ui.section_loop, "the first one repeats at once");
    // Nothing jumps while a section is being marked.
    c.action("loopStart", Value::Null)?;
    assert!(!c.sections_active());
    c.action("undoSection", Value::Null)?;
    assert!(c.sections_active());
    // A paused loop collects more sections without starting.
    c.action("toggleSections", Value::Null)?;
    mark(&mut c, 10., 20.)?;
    assert_eq!(*c.ui.sections, [part(10., 20.), part(40., 50.)]);
    assert!(!c.ui.section_loop);
    c.action("moveSection", json!([0, "end", 0.5]))?;
    c.action("moveSection", json!([0, "start", -50.]))?;
    assert_eq!(c.ui.sections[0], part(0., 20.5));
    c.action("moveSection", json!([0, "end", 500.]))?;
    assert_eq!(c.ui.sections[0].end, 40., "sections never overlap");
    let source = c.marks_source().unwrap();
    assert_eq!(
        c.store()?
            .sections(&source)
            .map_err(anyhow::Error::msg)?
            .len(),
        2
    );
    c.action("clearLoop", Value::Null)?;
    assert!(c.ui.sections.is_empty() && !c.ui.section_loop);
    c.action("undoSection", Value::Null)?;
    assert_eq!(c.ui.sections.len(), 2);
    // They are back the next time, but the video plays as usual.
    c.forget_sections();
    c.read_sections()?;
    assert_eq!(c.ui.sections.len(), 2);
    assert!(!c.sections_active());
    Ok(())
}

#[test]
fn the_familiar_keys_never_change() {
    let keys = preferences::default_chords();
    for (action, key) in [
        ("togglePlayback", "Space"),
        ("toggleFullscreen", "F"),
        ("loopStart", "I"),
        ("loopEnd", "O"),
        ("clearLoop", "Alt+X"),
        ("skipBack", "J"),
        ("skipAhead", "L"),
        ("resetView", "Shift+Z"),
        ("toggleMute", "M"),
        ("speedReset", "Z"),
    ] {
        assert_eq!(keys.get(action).map(String::as_str), Some(key));
    }
    // Page Up and Page Down stay; the arrows are a second way.
    assert_eq!(keys["previousItem"], "PageUp");
    assert_eq!(keys["nextItem"], "PageDown");
    let extras = preferences::default_extras();
    assert_eq!(extras["previousItem"], ["Alt+ArrowLeft"]);
    assert_eq!(extras["nextItem"], ["Alt+ArrowRight"]);
    let all: Vec<_> = keys.values().chain(extras.values().flatten()).collect();
    let different: std::collections::HashSet<_> = all.iter().collect();
    assert_eq!(different.len(), all.len(), "one key does one thing");
}
