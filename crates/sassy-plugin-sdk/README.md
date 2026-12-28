# Plugin SDK

Use this crate to write a Sassy Player plugin in Rust.

A plugin has a manifest file. The manifest lists the plugin's name, buttons and
permissions. Simple plugins need only that. Add a small WebAssembly file when
the plugin must make a choice.

```rust
use sassy_plugin_sdk::{PlaybackContext, export_plugin};

fn invoke(action: u32, state: PlaybackContext) -> Option<u32> {
    match action {
        0 if state.loaded => Some(0),
        _ => None,
    }
}

export_plugin!(invoke);
```

The function gets the number of the button that was pressed and returns the
action to run. Return `None` to do nothing. The player checks permissions before
it runs anything.

Limits: no imports, 256 KiB file, 4 MiB memory.

Build the sample:

```powershell
rustup target add wasm32-unknown-unknown
cargo build --locked --release -p sassy-plugin-sdk --no-default-features --target wasm32-unknown-unknown --example smart_capture
```
