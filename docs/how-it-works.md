# How it works

Sassy Player is written in Rust. It has no web page inside.

- **GPUI** draws the window and buttons.
- **libmpv** plays the video and sound. It is the only player engine.
- **redb** saves settings and history on your computer.

## Folders

| Folder | What is inside |
| --- | --- |
| `apps/desktop/native` | The app |
| `apps/desktop/native/src/player` | Window, controls, settings, history |
| `apps/desktop/native/src/player/locale` | App text |
| `apps/desktop/scripts` | Build, installer and check scripts |
| `crates/sassy-backend-mpv` | Link to libmpv |
| `crates/sassy-renderer` | Puts video frames on screen |
| `crates/sassy-storage` | Saved data |
| `crates/sassy-media*` | File lists, media info, subtitles |
| `crates/sassy-plugin-*` | Plugin support |
| `crates/sassy-control` | Lets an AI helper control the player, if you allow it |
| `tools` | Extra tools for developers |

## Where data is saved

`%APPDATA%\dev.sassyplayer.app`

Delete this folder to reset the app. Close the app first. For every other folder, see
[Install and remove](install.md).

## Starting fast

The video engine is a 125 MB file. The app opens its window first and loads the
engine in the background. If the file is missing, the app says so.

## Updates

The app asks GitHub if a newer version exists. Before it installs one, it checks the
signature, the name, the size and the SHA-256 of the file. The private key is only on the
developer's computer. See [Send an update](updates.md).

## Seek preview

A second, silent video engine makes the small pictures. It loads a rough set
of pictures first, then the ones around your mouse. Finished pictures stay in
memory, so going back is instant.

## Small floating window

Windows asks the app about every new size while you drag an edge. The app
answers with the nearest size that has the shape of the video, and draws at
once. So there are no black bars and no late picture.

## Names that stay the same

Plugins find the app by fixed names that start with `sassyplayer_` and
`dev.sassyplayer.`. Changing them would break every existing plugin, so they
stay in the code. Users do not see them.
