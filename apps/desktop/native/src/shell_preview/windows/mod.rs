#[cfg(windows)]
mod defaults;
#[cfg(windows)]
mod picker;
#[cfg(windows)]
pub(crate) use registration::{AssociationResult, apply_default_formats, make_default_player};
#[cfg(windows)]
mod play_verb;
#[cfg(windows)]
pub(crate) use play_verb::{play_verb_enabled, set_play_verb_enabled};
#[cfg(windows)]
mod registration;
#[cfg(windows)]
mod registry;
#[cfg(windows)]
mod settings;

#[cfg(not(windows))]
use super::formats::{ShellPreviewFormat, ShellPreviewRegistrationSummary};

#[cfg(windows)]
pub(crate) use defaults::{ShellPreviewDefaultStatus, shell_preview_default_status};
#[cfg(windows)]
pub(super) use registration::register_shell_previews;
#[cfg(windows)]
pub(super) use settings::open_default_apps_settings;

#[cfg(windows)]
const SASSY_PLAYER_PROG_ID: &str = "SassyPlayer.Media";
/// `build.rs` puts one icon per media extension in the program, from this number on.
#[cfg(windows)]
const FIRST_FORMAT_ICON: usize = 101;

/// The Windows file class of one extension, which carries its own icon.
/// `build-windows.ps1` writes the same names. Windows allows no hyphens here.
#[cfg(windows)]
fn format_prog_id(extension: &str) -> String {
    format!("{SASSY_PLAYER_PROG_ID}.{}", extension.replace('-', ""))
}

#[cfg(windows)]
fn format_icon(extension: &str) -> Option<usize> {
    crate::media_paths::SUPPORTED_MEDIA_EXTENSIONS
        .iter()
        .position(|known| *known == extension)
        .map(|index| FIRST_FORMAT_ICON + index)
}
#[cfg(windows)]
const SASSY_PLAYER_REGISTERED_APP_NAME: &str = "Sassy Player";
#[cfg(windows)]
const SASSY_PLAYER_CAPABILITIES_KEY: &str = "Software\\SassyPlayer\\Capabilities";

#[cfg(not(windows))]
pub(super) fn register_shell_previews(
    _formats: &[ShellPreviewFormat],
) -> Result<ShellPreviewRegistrationSummary, String> {
    Err("Explorer preview registration is only available on Windows".to_string())
}

#[cfg(not(windows))]
pub(super) fn open_default_apps_settings() -> Result<(), String> {
    Err("Windows default apps settings are only available on Windows".to_string())
}

#[cfg(windows)]
fn wide_null(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}
