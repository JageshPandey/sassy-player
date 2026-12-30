<div align="center">

<img src="apps/desktop/native/icons/128x128@2x.png" width="112" alt="Sassy Player logo">

# Sassy Player

**The fast, beautiful, open source video player for Windows. Built with Rust.**

Opens almost any video. Stays out of your way. Keeps your data on your computer.

[![Download](https://img.shields.io/github/v/release/JageshPandey/sassy-player?label=Download&color=FF2929&style=for-the-badge)](https://github.com/JageshPandey/sassy-player/releases/latest)

[![CI](https://github.com/JageshPandey/sassy-player/actions/workflows/ci.yml/badge.svg)](https://github.com/JageshPandey/sassy-player/actions/workflows/ci.yml)
[![License: GPL-3.0](https://img.shields.io/badge/License-GPL--3.0-FF2929)](LICENSE)
![Built with Rust](https://img.shields.io/badge/Built_with-Rust-FF2929?logo=rust)
![Windows 10 and 11](https://img.shields.io/badge/Windows-10_and_11-FF2929)
![Made in India](https://img.shields.io/badge/Made_in-India-FF2929)

[Download](#download) · [Features](#features) · [Speed](#speed) · [Shortcuts](#shortcuts) · [Build it](#build-it-yourself)

<img src="docs/images/player.jpg" alt="Sassy Player playing a video, with the control bar at the bottom">

</div>

## Why Sassy Player?

Most video players are either powerful and ugly, or pretty and weak. Sassy Player is
made to be the best open source video player built with Rust: strong inside, simple
outside.

- **Fast.** A native Rust app. There is no web page inside.
- **Plays almost everything.** 88 file types, with no extra codecs to install.
- **Clean.** The controls fade in when you need them and leave when you don't.
- **Keyboard first.** Every main action has a key, and you can change them all.
- **Private.** No account, no ads, no tracking.
- **Free and open source.** Forever.

## Download

1. Get the **setup.exe** file from the
   [latest release](https://github.com/JageshPandey/sassy-player/releases/latest).
2. Open it and press **Install**.
3. Drop a video on the window, or press `Ctrl+O`.

Works on Windows 10 and 11, 64-bit.

> **Windows shows a blue warning?** The installer does not have a paid Microsoft
> certificate yet. Click **More info**, then **Run anyway**. You can compare the file
> with the `.sha256` file on the release page.

New versions arrive by themselves. The app downloads them quietly, tells you in a few lines
what is new, and installs them when you close it. Every update is signed, and the app refuses anything that is not.

## Screenshots

| | |
| --- | --- |
| ![Preview picture above the seek bar](docs/images/seek-preview.jpg) | ![Small floating window with its own controls](docs/images/mini-player.jpg) |
| **Seek preview.** Point at the bar and see the moment before you jump. | **Floating window.** Keep watching while you work. |
| ![Subtitle menu](docs/images/subtitles.jpg) | ![Settings window](docs/images/settings.jpg) |
| **Subtitles.** Change size, position and timing while you watch. | **Settings.** Clear groups, a search box and themes. |
| ![Equalizer with ten points over a video](docs/images/equalizer.jpg) | ![List of shortcuts in the settings](docs/images/shortcuts.jpg) |
| **Equalizer.** Shape the sound, or pick a ready-made style. | **Shortcuts.** Every key on one page, and you can change them all. |
| ![Playlist next to a video](docs/images/playlist.jpg) | ![Setup window](docs/images/setup.jpg) |
| **Playlist.** Drop many videos and move through them. | **Setup.** One click, and it is showtime. |

## Features

**Watch**
- Remembers where you stopped in every video
- Preview pictures on the seek bar, in four sizes
- 10 seconds back and forward, frame by frame, and speed control
- Bookmarks
- Section loop: mark several parts of a video, and they play one after another, again and again
- Playlists, folders and next episode
- Network streams: HTTP, RTSP and RTMP

**Picture**
- Uses your graphics card for smooth playback
- HDR10, HLG and Dolby Vision, with tone mapping for normal screens
- Brightness, contrast, colors, sharpness, zoom, rotation and shape
- One-key screenshots

**Sound and subtitles**
- Equalizer with ten bands, ready-made sound styles and live bars
- Dolby Atmos and DTS:X to a TV, soundbar or receiver over HDMI
- Switch audio tracks and fix the sound delay
- Load subtitle files, and change their size, position and timing

**Made for Windows**
- Small floating window that keeps the shape of the video
- Preview pictures and an own icon for every file type in File Explorer
- Can be your default video player

**Yours**
- Change every shortcut and mouse button
- Themes, accent colors, and your choice of buttons on the player bar
- Incognito mode that saves nothing
- Sleep timer
- Optional: let an AI assistant on your computer control the player. It is off until
  you turn it on.

## Design

The video is the star, so the interface is quiet.

- White icons on the video, with no boxes around them. They turn red when you point at
  them.
- The bar sits at the bottom edge, and the picture fades softly behind it.
- Thin black glass shows what you just did: play, skip or volume.
- Click to play or pause. Double click for full screen. Scroll for volume.

## Speed

Measured on a normal laptop (Intel i7-12700H, Windows 11):

| What | Time |
| --- | --- |
| The window opens | about 0.15 seconds |
| Jump to the next video, first time | 0.1 to 0.2 seconds |
| Go back to a video you just watched | about 0.1 seconds |

How: the window opens first, while the video engine loads in the background. Finished
preview pictures stay in memory, so moving along the seek bar feels instant. Your
numbers will differ with your computer and your files. You can
[run the speed tests](tools/benchmarks/README.md) yourself.

## Shortcuts

| Key | Action |
| --- | --- |
| `Space` or `K` | Play or pause |
| `J` / `L` | Back or forward 10 seconds |
| `Left` / `Right` | Back or forward 5 seconds |
| `,` / `.` | One frame back or forward |
| `Up` / `Down` or mouse wheel | Volume |
| `M` | Mute |
| `F` or double click | Full screen |
| `PageUp` / `PageDown` | Previous or next video |
| `X` / `C` / `Z` | Slower, faster, normal speed |
| `S` | Next subtitle |
| `;` / `'` | Subtitle earlier or later |
| `Ctrl+P` | Small floating window |
| `Ctrl+E` | Screenshot |
| `Ctrl+B` | Add a bookmark |
| `Ctrl+O` | Open a file |

[See all shortcuts](docs/shortcuts.md)

## Build it yourself

You need Windows, Rust and the Visual Studio C++ build tools.

```powershell
git clone https://github.com/JageshPandey/sassy-player.git
cd sassy-player
./apps/desktop/scripts/restore-windows-mpv.ps1
$env:PATH = "$(Resolve-Path vendor/native/mpv/windows-x64);$env:PATH"
cargo run --release -p sassy-player --bin sassy-player
```

| Guide | What is inside |
| --- | --- |
| [Handbook](docs/handbook.md) | Start here: everything about running this project |
| [Install and remove](docs/install.md) | Where the app goes, and why |
| [Build](docs/build.md) | Build the app and the installer |
| [How it works](docs/how-it-works.md) | The parts of the app and its folders |
| [Test](docs/testing.md) | Checks to run before a change |
| [Send an update](docs/updates.md) | Publish a new version |
| [Plugins](docs/plugins.md) | Add your own features |
| [Help improve it](CONTRIBUTING.md) | Report bugs and share ideas |

It is made with [Rust](https://www.rust-lang.org), [GPUI](https://www.gpui.rs) for the
window and [libmpv](https://mpv.io) for video and sound.

## Questions

**Is it free?** Yes. There are no ads and no paid version.

**Does it work on Mac or Linux?** Not yet. This version is made and tested for Windows.

**What does it send over the internet?** It asks GitHub if a new version exists.
Otherwise it goes online only for things you open or turn on, like a video link.

**Do I need codecs?** No. Everything is inside.

## Support the project

If you like Sassy Player, **give it a star**. It helps other people find it. Found a
bug or have an idea? [Open an issue](https://github.com/JageshPandey/sassy-player/issues).

## License

Sassy Player is free software under [GPL-3.0](LICENSE). It includes open source work by
others, credited in [NOTICE](NOTICE).

<div align="center">

Made with love in India by **Jagesh Pandey**

</div>
