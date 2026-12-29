# Rules for working on this project

- Use Rust, GPUI and libmpv. Do not add a web view or a second player engine.
- Reuse the theme and controls in `apps/desktop/native/src/player`.
- Put app text in `player/locale/en-US.json`. Use simple English.
- Keep saved data safe. Do not rename storage keys. Close the database quickly.
- Incognito mode must never write history.
- Keep plugin names that start with `sassyplayer_` and `dev.sassyplayer.`. Plugins find the app by them.
- Do not ship plugins with the app.
- Do not log private paths, links or passwords.
- Add a test when you fix a bug.
- Run every check in [docs/testing.md](docs/testing.md) before you finish.
- Test window, video and shortcut changes in the real app.
- Never add the private update key to the project. See [docs/updates.md](docs/updates.md).
- The version is in `Cargo.toml`. Each version needs `docs/releases/v<version>.md`.
