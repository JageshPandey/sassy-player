mod media_paths;
use sassy_storage::playback_store;
mod player;
pub mod plugins;
#[cfg(windows)]
mod shell_preview;
#[cfg(unix)]
mod unix_package;
use sassy_updater as updater;

pub use player::run;
