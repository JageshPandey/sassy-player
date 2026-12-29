//! Runs the NSIS setup that is stored inside this program.
use std::{
    ffi::OsString,
    mem::{size_of, zeroed},
    os::windows::{io::AsRawHandle, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command},
    ptr::{null, null_mut, without_provenance},
    sync::{
        Arc,
        atomic::{AtomicI32, AtomicU32, Ordering},
    },
    time::Duration,
};

use anyhow::{Context, Result, anyhow, ensure};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE},
    System::{
        JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW,
            JOBOBJECT_BASIC_AND_IO_ACCOUNTING_INFORMATION,
            JobObjectBasicAndIoAccountingInformation, QueryInformationJobObject,
        },
        LibraryLoader::{FindResourceW, LoadResource, LockResource, SizeofResource},
    },
    UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
};

const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\SassyPlayer";
/// Windows calls raw data in a program "type 10".
const RCDATA: *const u16 = without_provenance(10);
const PLAYER: &str = "sassy-player.exe";
/// What a first install writes to the disk, measured by build-windows.ps1.
const TOTAL: Option<&str> = option_env!("SASSY_SETUP_BYTES");
const MPV: Option<&str> = option_env!("SASSY_SETUP_MPV_BYTES");

#[derive(Clone)]
pub struct Plan {
    pub folder: PathBuf,
    /// Installed before in this folder.
    pub existing: bool,
    /// Ask Windows to open videos and music with the player.
    pub default_player: bool,
    /// An own icon for every file type.
    pub icons: bool,
    pub desktop: bool,
    pub thumbnails: bool,
    /// Windows N has no video codecs, so there is nothing to choose.
    pub can_thumbnail: bool,
}

impl Plan {
    pub fn detect() -> Self {
        let user = windows_registry::CURRENT_USER;
        let installed = user
            .open(UNINSTALL)
            .and_then(|key| key.get_string("InstallLocation"))
            .ok()
            .map(PathBuf::from)
            .filter(|folder| folder.join(PLAYER).is_file())
            // The preview can show what someone new sees.
            .filter(|_| cfg!(engine) || std::env::var_os("SASSY_SETUP_FRESH").is_none());
        let system =
            std::env::var_os("SystemRoot").map(|root| PathBuf::from(root).join("System32"));
        let can_thumbnail = system.is_some_and(|folder| {
            folder.join("mfplat.dll").is_file() && folder.join("mfreadwrite.dll").is_file()
        });
        Self {
            // Someone who has the player already made these choices.
            default_player: installed.is_none(),
            icons: !user
                .open(r"Software\SassyPlayer\Files")
                .and_then(|key| key.get_u32("OwnIcons"))
                .is_ok_and(|value| value == 0),
            desktop: installed.is_none() || desktop_shortcut().is_some_and(|link| link.is_file()),
            existing: installed.is_some(),
            folder: installed.unwrap_or_else(|| {
                PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
                    .join(r"Programs\SassyPlayer")
            }),
            thumbnails: can_thumbnail
                && user
                    .open(r"Software\SassyPlayer\Thumbnails")
                    .and_then(|key| key.get_u32("Enabled"))
                    .is_ok_and(|value| value == 1),
            can_thumbnail,
        }
    }

    /// The player always gets a folder of its own.
    pub fn choose(&mut self, picked: PathBuf) {
        let own = picked.join(PLAYER).is_file()
            || picked
                .file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case("SassyPlayer"));
        self.folder = if own {
            picked
        } else {
            picked.join("SassyPlayer")
        };
    }
}

fn desktop_shortcut() -> Option<PathBuf> {
    windows_registry::CURRENT_USER
        .open(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Shell Folders")
        .and_then(|key| key.get_string("Desktop"))
        .ok()
        .map(|folder| PathBuf::from(folder).join("Sassy Player.lnk"))
}

/// Shared with the window while the setup runs.
#[derive(Default)]
pub struct Progress {
    share: AtomicU32,
    /// 0 while it runs, 1 when it is done, 2 when it failed.
    state: AtomicI32,
}

impl Progress {
    /// From 0 to 1. Only a finished setup reaches 1.
    pub fn share(&self) -> f32 {
        f32::from_bits(self.share.load(Ordering::Acquire))
    }

    pub fn finished(&self) -> Option<bool> {
        match self.state.load(Ordering::Acquire) {
            0 => None,
            state => Some(state == 1),
        }
    }

    fn set(&self, share: f32) {
        self.share
            .store(share.clamp(0., 1.).to_bits(), Ordering::Release);
    }
}

pub fn install(plan: &Plan) -> Arc<Progress> {
    let progress = Arc::new(Progress::default());
    let (shared, plan) = (progress.clone(), plan.clone());
    std::thread::spawn(move || {
        let done = work(&plan, &shared).is_ok();
        if done {
            shared.set(1.);
        }
        shared
            .state
            .store(if done { 1 } else { 2 }, Ordering::Release);
    });
    progress
}

#[cfg(not(engine))]
fn work(_: &Plan, progress: &Progress) -> Result<()> {
    // Built without a setup inside: only show what it would look like.
    for step in 0..60 {
        std::thread::sleep(Duration::from_millis(60));
        progress.set(step as f32 / 62.);
    }
    ensure!(
        std::env::var_os("SASSY_SETUP_FAIL").is_none(),
        "asked to fail"
    );
    Ok(())
}

/// What the NSIS setup is told.
#[cfg_attr(not(any(engine, test)), allow(dead_code))]
fn arguments(plan: &Plan) -> Vec<OsString> {
    let mut args = vec![OsString::from("/S")];
    for (name, on) in [
        ("THUMBNAILS", plan.thumbnails),
        ("ICONS", plan.icons),
        ("DESKTOP", plan.desktop),
    ] {
        args.push(format!("/{name}={}", u8::from(on)).into());
    }
    // NSIS wants the folder last and without quotes.
    let mut folder = OsString::from("/D=");
    folder.push(&plan.folder);
    args.push(folder);
    args
}

#[cfg(engine)]
fn work(plan: &Plan, progress: &Progress) -> Result<()> {
    let code = run(&arguments(plan), |written| {
        progress.set(written as f32 / expected(&plan.folder) as f32 * 0.97);
    })?;
    ensure!(code == 0, "setup ended with code {code}");
    ensure!(plan.folder.join(PLAYER).is_file(), "the player is missing");
    Ok(())
}

/// An unchanged video engine is kept, which is most of the work.
#[cfg_attr(not(engine), allow(dead_code))]
fn expected(folder: &Path) -> u64 {
    static EXPECTED: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *EXPECTED.get_or_init(|| {
        let number = |text: Option<&str>| text.and_then(|t| t.parse::<u64>().ok());
        let total = number(TOTAL).unwrap_or(200_000_000);
        let engine = number(MPV).unwrap_or(0);
        let kept = std::fs::metadata(folder.join("libmpv-2.dll"))
            .is_ok_and(|file| engine > 0 && file.len() == engine);
        if kept {
            total.saturating_sub(engine)
        } else {
            total
        }
        .max(1)
    })
}

/// Answers `/S` calls, with any other options, without opening a window.
pub fn unattended() -> Option<Result<i32>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    args.iter()
        .any(|arg| arg == "/S")
        .then(|| run(&args, |_| {}))
}

pub fn plain() -> Result<i32> {
    run(&[], |_| {})
}

fn run(args: &[OsString], mut written: impl FnMut(u64)) -> Result<i32> {
    let folder = tempfile::Builder::new().prefix("SassySetup").tempdir()?;
    let file = folder.path().join("setup.exe");
    std::fs::write(&file, payload()?)?;
    let mut command = Command::new(&file);
    for arg in args {
        command.raw_arg(arg);
    }
    let mut child = command.current_dir(folder.path()).spawn()?;
    let job = Job::watch(&child);
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        written(job.written());
        std::thread::sleep(Duration::from_millis(30));
    };
    Ok(status.code().unwrap_or(2))
}

fn payload() -> Result<&'static [u8]> {
    // The resource lives as long as the program does.
    unsafe {
        let found = FindResourceW(null_mut(), without_provenance(1), RCDATA);
        ensure!(!found.is_null(), "no setup inside");
        let size = SizeofResource(null_mut(), found);
        let data = LockResource(LoadResource(null_mut(), found)).cast::<u8>();
        ensure!(!data.is_null() && size > 0, "no setup inside");
        Ok(std::slice::from_raw_parts(data, size as usize))
    }
}

/// Counts what the setup and its helpers write, so the progress is real.
struct Job(HANDLE);

impl Job {
    fn watch(child: &Child) -> Self {
        unsafe {
            let job = CreateJobObjectW(null(), null());
            if !job.is_null() {
                AssignProcessToJobObject(job, child.as_raw_handle().cast());
            }
            Self(job)
        }
    }

    fn written(&self) -> u64 {
        unsafe {
            let mut info: JOBOBJECT_BASIC_AND_IO_ACCOUNTING_INFORMATION = zeroed();
            QueryInformationJobObject(
                self.0,
                JobObjectBasicAndIoAccountingInformation,
                (&raw mut info).cast(),
                size_of::<JOBOBJECT_BASIC_AND_IO_ACCOUNTING_INFORMATION>() as u32,
                null_mut(),
            );
            info.IoInfo.WriteTransferCount
        }
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CloseHandle(self.0) };
        }
    }
}

pub fn start_player(plan: &Plan) -> Result<()> {
    let player = plan.folder.join(PLAYER);
    Command::new(&player)
        .current_dir(&plan.folder)
        .spawn()
        .context("start the player")?;
    Ok(())
}

/// The player takes every type that has no app yet. For the others Windows
/// wants to hear it from the user, so its page opens.
pub fn choose_default_player(plan: &Plan) -> Result<()> {
    if !cfg!(engine) {
        eprintln!("preview: ask Windows about the default player");
        return Ok(());
    }
    if Command::new(plan.folder.join(PLAYER))
        .arg("--make-default")
        .spawn()
        .is_ok()
    {
        return Ok(());
    }
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<_>>();
    let page = wide("ms-settings:defaultapps?registeredAppUser=Sassy Player");
    let result = unsafe {
        ShellExecuteW(
            null_mut(),
            wide("open").as_ptr(),
            page.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    if result as isize > 32 {
        Ok(())
    } else {
        Err(anyhow!("Windows Settings did not open"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picked_folder_never_mixes_with_other_files() {
        let mut plan = Plan {
            folder: PathBuf::new(),
            existing: false,
            default_player: true,
            icons: true,
            desktop: false,
            thumbnails: false,
            can_thumbnail: false,
        };
        plan.choose(r"D:\Apps".into());
        assert_eq!(plan.folder, Path::new(r"D:\Apps\SassyPlayer"));
        plan.choose(r"D:\Apps\sassyplayer".into());
        assert_eq!(plan.folder, Path::new(r"D:\Apps\sassyplayer"));
        plan.choose(r"D:\".into());
        assert_eq!(plan.folder, Path::new(r"D:\SassyPlayer"));
        assert_eq!(
            arguments(&plan),
            [
                "/S",
                "/THUMBNAILS=0",
                "/ICONS=1",
                "/DESKTOP=0",
                r"/D=D:\SassyPlayer"
            ]
        );
    }
}
