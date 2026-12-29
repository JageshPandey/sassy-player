use super::{InstallResult, SmokeAction, UpdateSmoke};
use crate::updater::{self, DownloadedUpdate, Target, Update};
use anyhow::{Context, Result, ensure};
use std::{
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    path::PathBuf,
    process::{Child, Command},
    ptr::null_mut,
};
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, RRF_RT_REG_SZ, RRF_SUBKEY_WOW6464KEY, RegGetValueW,
};
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\SassyPlayer";
const PLAYER_EXE: &str = "sassy-player.exe";

pub(in crate::player) fn check() -> Result<Option<Update>> {
    installed_executable()?;
    updater::check(Target::WindowsNsis)
}

pub(in crate::player) fn download(
    update: &Update,
    progress: impl FnMut(u64),
) -> Result<DownloadedUpdate> {
    let data = std::env::var_os("LOCALAPPDATA").context("Windows local app data is unavailable")?;
    updater::download_with_progress(
        update,
        &PathBuf::from(data).join("Sassy Player").join("updates"),
        progress,
    )
}

/// Only a folder of the own account can be updated without a question from
/// Windows. Program Files needs an administrator.
pub(in crate::player) fn needs_permission() -> bool {
    installed_executable().is_ok_and(|folder| !writable(&folder))
}

fn writable(folder: &std::path::Path) -> bool {
    tempfile::Builder::new()
        .prefix(".sassy-update-")
        .tempfile_in(folder)
        .is_ok()
}

/// Installs after the player closed. The setup never closes another window of
/// the player, and gives up when one is still open.
pub(in crate::player) fn install_on_close(installer: &DownloadedUpdate) -> Result<()> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SHUTTINGDOWN};
    // Windows would stop the setup halfway.
    ensure!(
        unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) } == 0,
        "Windows is shutting down"
    );
    ensure!(
        writable(&installed_executable()?),
        "the folder of the player is protected"
    );
    let path = installer.path();
    installer.verify(path)?;
    Command::new(path)
        .current_dir(path.parent().context("missing installer directory")?)
        .args(["/UPDATE", "/S", "/ONCLOSE"])
        .spawn()
        .context("could not start Sassy Player Setup")?;
    Ok(())
}

/// Windows asks for permission first. The setup opens the player again without
/// administrator rights.
fn install_as_administrator(installer: &DownloadedUpdate) -> Result<i32> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, ERROR_CANCELLED, GetLastError},
        System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject},
        UI::{
            Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW},
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    };
    let path = installer.path();
    installer.verify(path)?;
    let verb = wide("runas");
    let file: Vec<u16> = std::os::windows::ffi::OsStrExt::encode_wide(path.as_os_str())
        .chain([0])
        .collect();
    let options = wide("/UPDATE /S /RELAUNCH /ELEVATED");
    let mut request = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: verb.as_ptr(),
        lpFile: file.as_ptr(),
        lpParameters: options.as_ptr(),
        nShow: SW_SHOWNORMAL,
        ..Default::default()
    };
    unsafe {
        if ShellExecuteExW(&mut request) == 0 {
            ensure!(
                GetLastError() != ERROR_CANCELLED,
                "Windows needs your permission, because the player is in a protected folder"
            );
            return Err(std::io::Error::last_os_error())
                .context("could not start Sassy Player Setup");
        }
        ensure!(
            !request.hProcess.is_null(),
            "could not follow Sassy Player Setup"
        );
        let mut code = 2;
        WaitForSingleObject(request.hProcess, INFINITE);
        GetExitCodeProcess(request.hProcess, &mut code);
        CloseHandle(request.hProcess);
        Ok(code as i32)
    }
}

fn launch(installer: &DownloadedUpdate, smoke: Option<&UpdateSmoke>) -> Result<Child> {
    installed_executable()?;
    let path = installer.path();
    installer.verify(path)?;
    let mut command = Command::new(path);
    command.current_dir(path.parent().context("missing installer directory")?);
    command.args(setup_arguments(smoke.map(|s| s.action)));
    command
        .spawn()
        .context("could not start Sassy Player Setup")
}

fn setup_arguments(smoke: Option<SmokeAction>) -> &'static [&'static str] {
    match smoke {
        None => &["/UPDATE", "/S", "/RELAUNCH"],
        Some(SmokeAction::InstallSilent) => &["/UPDATE", "/S"],
        Some(_) => &["/UPDATE"],
    }
}

/// The folder this copy was installed to.
fn installed_executable() -> Result<PathBuf> {
    let key = wide(UNINSTALL_KEY);
    let field = wide("InstallLocation");
    let mut value = vec![0u16; 32_768];
    let mut size = (value.len() * size_of::<u16>()) as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            field.as_ptr(),
            RRF_RT_REG_SZ | RRF_SUBKEY_WOW6464KEY,
            null_mut(),
            value.as_mut_ptr().cast(),
            &mut size,
        )
    };
    ensure!(
        result == 0,
        "Sassy Player is not registered as an installed application"
    );
    let value = &value[..size as usize / size_of::<u16>()];
    let directory = PathBuf::from(OsString::from_wide(
        value.strip_suffix(&[0]).unwrap_or(value),
    ));
    ensure!(
        directory.is_absolute(),
        "Sassy Player has an invalid installation path"
    );
    // A development or portable copy must not replace a separate registered installation.
    let installed = directory.join(PLAYER_EXE).canonicalize()?;
    let current = std::env::current_exe()?.canonicalize()?;
    ensure!(
        current == installed,
        "the running copy of Sassy Player is not registered for updates"
    );
    Ok(directory)
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub(in crate::player) fn install(
    installer: &DownloadedUpdate,
    _: &str,
    smoke: Option<&UpdateSmoke>,
) -> Result<InstallResult> {
    let code = if smoke.is_none() && needs_permission() {
        install_as_administrator(installer)?
    } else {
        let mut process = launch(installer, smoke)?;
        if let Some(s) = smoke {
            s.record(&format!("installer:{}", process.id()));
        }
        let status = process
            .wait()
            .context("could not wait for Sassy Player Setup")?;
        status.code().unwrap_or(-1)
    };
    if let Some(s) = smoke {
        s.record(&format!("installer-exit:{code}"));
    }
    // Lite setup detected a changed or missing runtime before closing the player.
    if code == 23
        && let Some(full) = installer.full_package.clone()
    {
        return Ok(InstallResult::NeedsFull(Box::new(full)));
    }
    ensure!(
        code == 0 || (smoke.is_some() && code == 1),
        "Sassy Player Setup exited with code {code}"
    );
    Ok(InstallResult::Ready)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_protected_folder_is_noticed() {
        let folder = tempfile::tempdir().unwrap();
        assert!(writable(folder.path()));
        assert_eq!(folder.path().read_dir().unwrap().count(), 0);
        assert!(!writable(&folder.path().join("missing")));
        // A copy that nobody installed is never updated.
        assert!(!needs_permission());
    }

    #[test]
    fn only_user_initiated_updates_relaunch() {
        assert_eq!(setup_arguments(None), ["/UPDATE", "/S", "/RELAUNCH"]);
        assert_eq!(setup_arguments(Some(SmokeAction::Install)), ["/UPDATE"]);
        assert_eq!(
            setup_arguments(Some(SmokeAction::InstallSilent)),
            ["/UPDATE", "/S"]
        );
    }
}
