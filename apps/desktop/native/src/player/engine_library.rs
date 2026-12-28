//! Loads the mpv DLL after the window is up.
//!
//! The DLL is over 100 MB. Windows and the virus scanner read all of it on the
//! first launch, so linking it normally keeps the user waiting for a window.
//! The program therefore delay-loads it (see `build.rs`).

use std::os::windows::ffi::OsStrExt;

use anyhow::{Result, bail};
use windows_sys::Win32::System::LibraryLoader::LoadLibraryW;

const NAME: &str = "libmpv-2.dll";

fn load(path: &std::path::Path) -> Result<()> {
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // The library stays loaded until the program ends.
    if unsafe { LoadLibraryW(wide.as_ptr()) }.is_null() {
        bail!(
            "{NAME} could not be loaded. Keep it in the same folder as Sassy Player. ({})",
            std::io::Error::last_os_error()
        );
    }
    Ok(())
}

/// A missing DLL must give a clear message, not a crash on the first video.
pub(super) fn check() -> Result<()> {
    let beside = std::env::current_exe()?.with_file_name(NAME);
    if beside.is_file() {
        return Ok(());
    }
    // Development builds find it on PATH.
    load(NAME.as_ref())
}

/// Have the engine ready before the user picks a video.
pub(super) fn preload() {
    let started = std::thread::Builder::new()
        .name("load-engine".into())
        .spawn(|| {
            let beside = std::env::current_exe()
                .map(|exe| exe.with_file_name(NAME))
                .ok()
                .filter(|path| path.is_file());
            let result = beside.map_or_else(|| load(NAME.as_ref()), |path| load(&path));
            if let Err(error) = result {
                super::fail(&error);
            }
        });
    if let Err(error) = started {
        eprintln!("Loading the video engine: {error}");
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_missing_engine_is_reported() {
        let folder = tempfile::tempdir().unwrap();
        let error = super::load(&folder.path().join(super::NAME)).unwrap_err();
        assert!(error.to_string().contains("libmpv-2.dll"));
    }
}
