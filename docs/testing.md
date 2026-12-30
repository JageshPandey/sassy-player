# Test

## Automatic checks

Run these from the project folder. All must pass.

```powershell
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
node apps/desktop/scripts/verify-release.mjs
python -X utf8 apps/desktop/scripts/verify-locales.py
git diff --check
```

`libmpv-2.dll` must be on your `PATH`. See [Build](build.md).

## Test profile

To test without touching your own settings, set this first. Use any short name.

```powershell
$env:SASSY_PLAYER_WINDOWS_SMOKE_PROFILE = "my-test"
```

## Check by hand

- Open a video by drop, by `Ctrl+O` and by double click.
- Click the video to pause and play. Double click for full screen. The video
  must keep playing after a double click.
- Play, pause, seek, and use the two 10-second buttons.
- Point at the seek bar. The preview must follow the mouse.
- Stop moving the mouse. The controls must hide after 2 seconds.
- Press `Ctrl+P` and drag every edge and corner of the small window. The
  picture must keep its shape, with no black bars.
- Turn the mouse wheel. Only the volume message appears at the top.
- Let the controls hide, then use shortcuts, in a window and in full screen. The title bar and the
  controls stay hidden. They come back when the mouse moves.
- Click a playlist entry, close the playlist and press a shortcut. It must still work.
- Rest the mouse on the speaker. The line slides out sideways, also in the small
  window.
- Press `K` twice. The video pauses and plays. Press `Up` and `Down` for volume.
- Choose a light theme. Settings turns light. The player stays black.
- Pause, play and skip with a Bluetooth headset or the media keys, also while
  another app is in front. The Windows media popup must show the same state.
- Play a video in Incognito mode. The media popup must not show its name.
- Switch off a Bluetooth headset while it plays the sound. The video must pause.
- Press `E` and pull a point of the equalizer. The sound changes at once, and the bars move.
- Mark three sections with `I` and `O`. They play in order, then start again. Close the app and
  open the video: the sections are on the seek bar, and the loop is off.
- Play an HDR10, an HLG and a Dolby Vision video. No picture may look gray, pink or green.
- Run `cargo run -p sassy-setup` with `SASSY_SETUP_FRESH=1`. It shows the setup window for a new
  computer and installs nothing.
- Press `F` twice, `,`, `.`, `;` and `'`.
- Change the subtitle size and position. Restart. They must be kept.
- Zoom in, then press `Shift+Z`. The picture returns to normal.
- Make the window narrow, wide and full screen. Nothing may overlap.
- Close the app and open the same video. It must continue where you stopped.
- Turn on Incognito mode. Nothing new may appear in history.
- Try a broken file. The app must show a message, not crash.
