# Build

## You need

- Windows 10 or 11, 64-bit
- Rust, installed with rustup (the right version is picked for you)
- Visual Studio Build Tools with "Desktop development with C++"

## Build and run

Open PowerShell in the project folder.

```powershell
./apps/desktop/scripts/restore-windows-mpv.ps1
$env:PATH = "$(Resolve-Path vendor/native/mpv/windows-x64);$env:PATH"
cargo build --locked --release --config apps/desktop/scripts/windows-release.toml -p sassy-player --bin sassy-player
./target/release/sassy-player.exe
```

The first line downloads the video engine and checks it. You need it only once.

## Make an installer

Install NSIS, then run:

```powershell
./apps/desktop/scripts/build-windows.ps1
```

The setup file goes to `target/release/bundle/nsis/`.

It has two parts. The window people see is in `tools/windows-setup`. It carries the
NSIS setup from `apps/desktop/scripts/sassy-windows.nsi` and runs it silently. With
`/S` the setup file opens no window.

To work on the look without installing anything, run the window on its own. It only
pretends to install:

```powershell
cargo run -p sassy-setup
```

Its words are in `tools/windows-setup/text/en-US.json`.

To publish a new version, see [Send an update](updates.md).

## Change the icons

The logo and the icon of every file type come from one script:

```powershell
python apps/desktop/scripts/make-icons.py
```

It needs `Pillow` and `numpy`.

## Windows only

This version is made and tested for Windows 10 and 11, 64-bit. Some code for Mac and
Linux is still in the project, but nobody has tested it. There are no packages for
them.
