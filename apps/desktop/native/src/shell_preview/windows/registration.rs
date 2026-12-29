use crate::shell_preview::formats::{
    ShellPreviewFormat, ShellPreviewRegistrationSummary, filter_preview_formats,
    registration_summary,
};

use super::registry::{
    add_handler_if_missing, notify_shell_association_changed, write_reg_none, write_reg_string,
};
use super::{
    SASSY_PLAYER_CAPABILITIES_KEY, SASSY_PLAYER_REGISTERED_APP_NAME, format_icon, format_prog_id,
};
use super::{
    defaults::{DefaultApp, registration_status},
    open_default_apps_settings,
    picker::choose_default_format,
};

const THUMBNAIL_HANDLER_GUID: &str = "{e357fccd-a995-4576-b01f-234630154e96}";
const LEGACY_IMAGE_HANDLER_GUID: &str = "{BB2E617C-0920-11D1-9A0B-00C04FC2D6C1}";
const PROPERTY_THUMBNAIL_HANDLER_CLSID: &str = "{9DBD2C50-62AD-11D0-B806-00C04FD706EC}";

pub(crate) struct AssociationResult {
    pub(crate) changed: usize,
    pub(crate) pending: usize,
    pub(crate) open_error: Option<String>,
}

fn outstanding(
    formats: &[ShellPreviewFormat],
    lookup: impl Fn(&str) -> DefaultApp,
) -> Vec<ShellPreviewFormat> {
    formats
        .iter()
        .copied()
        .filter(|f| !matches!(lookup(f.extension), DefaultApp::SassyPlayer))
        .collect()
}

pub(crate) fn apply_default_formats(
    extensions: Vec<&'static str>,
) -> Result<AssociationResult, String> {
    let names: Vec<_> = extensions.into_iter().map(str::to_owned).collect();
    let formats = filter_preview_formats(&names)?;
    let requested = outstanding(&formats, registration_status);
    if !requested.is_empty() {
        let handler = sassy_handler_registration()?;
        register_sassy_handlers(&requested, &handler)?;
        for format in &requested {
            register_playback(format, &handler)?;
            // Only supply a file class for an unclaimed extension. Existing
            // classes and explicit user choices belong to Windows.
            if matches!(
                registration_status(format.extension),
                DefaultApp::Unassigned
            ) {
                add_handler_if_missing(
                    &format!(".{}", format.extension),
                    &format_prog_id(format.extension),
                )?;
            }
        }
        notify_shell_association_changed();
    }
    // Count effective associations, never registry writes. Even a previously
    // unclaimed type can require confirmation on this version of Windows.
    let pending = outstanding(&requested, registration_status);
    let open_error = match pending.as_slice() {
        [] => None,
        [format] => choose_default_format(format.extension).err(),
        _ => open_default_apps_settings().err(),
    };
    Ok(AssociationResult {
        changed: formats.len() - pending.len(),
        pending: pending.len(),
        open_error,
    })
}

/// For the setup, right after an installation.
pub(crate) fn make_default_player() -> Result<(), String> {
    let result = apply_default_formats(crate::media_paths::SUPPORTED_MEDIA_EXTENSIONS.to_vec())?;
    result.open_error.map_or(Ok(()), Err)
}

pub(in crate::shell_preview) fn register_shell_previews(
    formats: &[ShellPreviewFormat],
) -> Result<ShellPreviewRegistrationSummary, String> {
    let handler = sassy_handler_registration()?;
    register_sassy_handlers(formats, &handler)?;

    for format in formats {
        register_preview(format)?;
        register_playback(format, &handler)?;
    }

    notify_shell_association_changed();
    Ok(registration_summary(formats))
}

struct SassyPlayerHandlerRegistration {
    application_key: String,
    executable_name: String,
    executable: String,
    icon: String,
    command: String,
}

fn sassy_handler_registration() -> Result<SassyPlayerHandlerRegistration, String> {
    let executable_path = std::env::current_exe()
        .map_err(|error| format!("failed to resolve Sassy Player executable: {error}"))?;
    let executable_name = executable_path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "failed to resolve Sassy Player executable name".to_string())?;
    let executable = executable_path.to_string_lossy().to_string();
    let quoted_executable = format!("\"{executable}\"");

    Ok(SassyPlayerHandlerRegistration {
        application_key: format!("Software\\Classes\\Applications\\{executable_name}"),
        executable_name: executable_name.to_string(),
        icon: format!("{executable},0"),
        executable,
        command: format!("{quoted_executable} \"%1\""),
    })
}

fn register_sassy_handlers(
    formats: &[ShellPreviewFormat],
    handler: &SassyPlayerHandlerRegistration,
) -> Result<(), String> {
    write_reg_string(
        "Software\\Classes\\SassyPlayer.Media",
        "",
        "Sassy Player media file",
    )?;
    write_reg_string(
        "Software\\Classes\\SassyPlayer.Media\\DefaultIcon",
        "",
        &handler.icon,
    )?;
    write_reg_string("Software\\Classes\\SassyPlayer.Media\\shell", "", "open")?;
    write_reg_string(
        "Software\\Classes\\SassyPlayer.Media\\shell\\open",
        "",
        "Open with Sassy Player",
    )?;
    write_reg_string(
        "Software\\Classes\\SassyPlayer.Media\\shell\\open\\command",
        "",
        &handler.command,
    )?;
    write_reg_string(
        &handler.application_key,
        "FriendlyAppName",
        SASSY_PLAYER_REGISTERED_APP_NAME,
    )?;
    write_reg_string(&handler.application_key, "ApplicationIcon", &handler.icon)?;
    write_reg_string(
        &format!("{}\\shell\\open\\command", handler.application_key),
        "",
        &handler.command,
    )?;
    write_reg_string(
        SASSY_PLAYER_CAPABILITIES_KEY,
        "ApplicationName",
        SASSY_PLAYER_REGISTERED_APP_NAME,
    )?;
    write_reg_string(
        SASSY_PLAYER_CAPABILITIES_KEY,
        "ApplicationDescription",
        "High-performance media player",
    )?;
    write_reg_string(
        SASSY_PLAYER_CAPABILITIES_KEY,
        "ApplicationIcon",
        &handler.icon,
    )?;
    write_reg_string(
        "Software\\RegisteredApplications",
        SASSY_PLAYER_REGISTERED_APP_NAME,
        SASSY_PLAYER_CAPABILITIES_KEY,
    )?;

    for format in formats {
        write_reg_string(
            &format!("{}\\SupportedTypes", handler.application_key),
            &format!(".{}", format.extension),
            "",
        )?;
    }

    Ok(())
}

fn register_preview(format: &ShellPreviewFormat) -> Result<(), String> {
    let extension_key = format!("Software\\Classes\\.{}", format.extension);
    write_reg_string(
        &extension_key,
        "PerceivedType",
        format.kind.perceived_type(),
    )?;
    write_reg_string(&extension_key, "Content Type", format.mime)?;
    for guid in [THUMBNAIL_HANDLER_GUID, LEGACY_IMAGE_HANDLER_GUID] {
        add_handler_if_missing(
            &format!(r".{}\ShellEx\{guid}", format.extension),
            PROPERTY_THUMBNAIL_HANDLER_CLSID,
        )?;
    }
    Ok(())
}

/// The setup asks whether every file type gets an icon of its own.
fn own_icons() -> bool {
    !windows_registry::CURRENT_USER
        .open(r"Software\SassyPlayer\Files")
        .and_then(|key| key.get_u32("OwnIcons"))
        .is_ok_and(|value| value == 0)
}

fn register_playback(
    format: &ShellPreviewFormat,
    handler: &SassyPlayerHandlerRegistration,
) -> Result<(), String> {
    let class = format_prog_id(format.extension);
    let class_key = format!("Software\\Classes\\{class}");
    write_reg_string(
        &class_key,
        "",
        &format!("{} media file", format.extension.to_ascii_uppercase()),
    )?;
    if let Some(icon) = format_icon(format.extension) {
        // 0 is the icon of the player itself.
        let icon = if own_icons() {
            icon.to_string()
        } else {
            "0".into()
        };
        let sign = if icon == "0" { "" } else { "-" };
        write_reg_string(
            &format!("{class_key}\\DefaultIcon"),
            "",
            &format!("{},{sign}{icon}", handler.executable),
        )?;
    }
    write_reg_string(&format!("{class_key}\\shell"), "", "open")?;
    write_reg_string(
        &format!("{class_key}\\shell\\open"),
        "",
        "Open with Sassy Player",
    )?;
    write_reg_string(
        &format!("{class_key}\\shell\\open\\command"),
        "",
        &handler.command,
    )?;
    let extension_key = format!("Software\\Classes\\.{}", format.extension);
    write_reg_none(&format!("{extension_key}\\OpenWithProgids"), &class)?;
    write_reg_string(
        &format!("{extension_key}\\OpenWithList\\{}", handler.executable_name),
        "",
        "",
    )?;
    write_reg_string(
        &format!("{SASSY_PLAYER_CAPABILITIES_KEY}\\FileAssociations"),
        &format!(".{}", format.extension),
        &class,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_unresolved_selected_types_reach_settings() {
        let formats =
            filter_preview_formats(&["mp4".into(), "wav".into(), "mkv".into(), ".MP4".into()])
                .unwrap();
        let requested = outstanding(&formats, |ext| match ext {
            "wav" => DefaultApp::SassyPlayer,
            "mp4" => DefaultApp::Other(None),
            "mkv" => DefaultApp::Unassigned,
            _ => panic!("unselected type"),
        });
        assert_eq!(requested.len(), 2);
        let remaining = outstanding(&requested, |ext| match ext {
            "mkv" => DefaultApp::SassyPlayer,
            "mp4" => DefaultApp::Unknown,
            _ => panic!("already handled"),
        });
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].extension, "mp4");
    }

    #[test]
    fn bad_requests_are_rejected_before_shell_access() {
        assert!(apply_default_formats(vec![]).is_err());
        assert!(apply_default_formats(vec!["mp4", r"\\"]).is_err());
        assert!(apply_default_formats(vec!["mp4", "exe"]).is_err());
    }
}
