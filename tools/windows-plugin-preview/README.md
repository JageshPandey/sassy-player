# Plugin preview for File Explorer

Shows the name, version, author and permissions of an `.sassyplugin` file in the
File Explorer preview pane (`Alt+P`).

It only reads text from the file. It does not run plugin code, save files or use
the internet.

```powershell
cargo test --locked --release --manifest-path tools/windows-plugin-preview/Cargo.toml --target-dir target/windows-plugin-preview
./apps/desktop/scripts/test-windows-plugin-shell.ps1
```
