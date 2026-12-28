# Video thumbnails for File Explorer

An optional add-on that picks a clear frame as the picture for a video file. It
uses the video decoders in Windows and does not open the player.

```powershell
cargo test --locked --release --manifest-path tools/windows-thumbnail-provider/Cargo.toml --target-dir target/windows-thumbnail-provider
```

To try it on one file:

```powershell
./target/windows-thumbnail-provider/release/thumbnail-probe.exe sample.mp4 out.bmp 256
```
