# Plugins

Plugins add features. Sassy Player comes with none, and works fully without them. There is no
public plugin shop yet, so the player hides its shop and "Browse themes" until one exists.

## Install

1. Get a plugin file. It ends with `.sassyplugin`.
2. Open **Settings > Plugins** and pick the file.
3. Read what the plugin may do. Then install it.

Only install plugins from people you trust.

## Make one

```powershell
rustup target add wasm32-unknown-unknown
cargo build --locked -p sassy-plugin
./target/debug/sassy-plugin.exe new example.stream example-stream
./target/debug/sassy-plugin.exe build example-stream
./target/debug/sassy-plugin.exe test example-stream
./target/debug/sassy-plugin.exe package example-stream example-stream-release
```

Edit `manifest.json` to set the name, buttons and permissions. Ask only for the
permissions you need. See `tools/plugin-cli/examples` for working samples.

More: [SDK](../crates/sassy-plugin-sdk/README.md) and
[command line tool](../tools/plugin-cli/README.md).
