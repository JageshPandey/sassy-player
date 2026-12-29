//! Explorer can reuse a window without bringing the matching tab to the front.
//! All PIDLs and COM interfaces stay on the worker that asked.
use std::{path::Path, ptr, thread, time::Duration};
use windows::{
    Win32::{
        Foundation::HWND,
        System::Com::{
            CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
            CoUninitialize, IServiceProvider,
        },
        UI::{
            Shell::{
                Common::ITEMIDLIST, IFolderView, IFolderView2, ILClone, ILFindLastID, ILIsEqual,
                ILRemoveLastID, IPersistFolder2, IShellBrowser, IShellItem, IShellItemArray,
                IShellView, IShellWindows, SBSP_NEWBROWSER, SHGetIDListFromObject,
                SHOpenFolderAndSelectItems, SHParseDisplayName, SID_STopLevelBrowser,
                SIGDN_FILESYSPATH, SVGIO_ALLVIEW, SVGIO_FLAG_VIEWORDER, SVSI_DESELECTOTHERS,
                SVSI_ENSUREVISIBLE, SVSI_FOCUSED, SVSI_SELECT, ShellWindows,
            },
            WindowsAndMessaging::{
                FindWindowExW, GA_ROOT, GetAncestor, IsChild, IsIconic, IsWindowVisible,
                SW_RESTORE, SetForegroundWindow, ShowWindowAsync,
            },
        },
    },
    core::{HSTRING, Interface},
};

use super::super::media::same_local_path;

struct Apartment;
impl Apartment {
    fn enter() -> Option<Self> {
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().ok()? };
        Some(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

struct Pidl(*mut ITEMIDLIST);
impl Drop for Pidl {
    fn drop(&mut self) {
        unsafe { CoTaskMemFree(Some(self.0.cast())) }
    }
}

struct Target {
    item: Pidl,
    parent: Pidl,
}

impl Target {
    fn parse(path: &Path) -> Option<Self> {
        // SHParseDisplayName rejects mixed separators even when Win32 can open the file.
        let path = std::path::absolute(path).ok()?;
        unsafe {
            let mut item = Pidl(ptr::null_mut());
            SHParseDisplayName(&HSTRING::from(path.as_path()), None, &mut item.0, 0, None).ok()?;
            if item.0.is_null() {
                return None;
            }
            let parent = Pidl(ILClone(item.0));
            if parent.0.is_null() || !ILRemoveLastID(Some(parent.0)).as_bool() {
                return None;
            }
            Some(Self { item, parent })
        }
    }
    fn child(&self) -> *const ITEMIDLIST {
        unsafe { ILFindLastID(self.item.0) }
    }

    fn open(&self) -> bool {
        unsafe { SHOpenFolderAndSelectItems(self.parent.0, Some(&[self.child()]), 0).is_ok() }
    }
}

struct Tab {
    browser: IShellBrowser,
    view: IShellView,
    handle: HWND,
}

impl Tab {
    fn at(windows: &IShellWindows, index: i32) -> Option<Self> {
        unsafe {
            let provider = windows
                .Item(&index.into())
                .ok()?
                .cast::<IServiceProvider>()
                .ok()?;
            let browser: IShellBrowser = provider.QueryService(&SID_STopLevelBrowser).ok()?;
            let view = browser.QueryActiveShellView().ok()?;
            let handle = view.GetWindow().ok()?;
            Some(Self {
                browser,
                view,
                handle,
            })
        }
    }

    fn matching(windows: &IShellWindows, index: i32, target: &Target) -> Option<Self> {
        let tab = Self::at(windows, index)?;
        unsafe {
            let folder: IPersistFolder2 = tab.view.cast::<IFolderView>().ok()?.GetFolder().ok()?;
            let here = Pidl(folder.GetCurFolder().ok()?);
            (!here.0.is_null() && ILIsEqual(here.0, target.parent.0).as_bool()).then_some(tab)
        }
    }

    /// Search results and libraries have no path of their own.
    fn folder(&self) -> Option<String> {
        unsafe { file_path(&self.view.cast::<IFolderView>().ok()?.GetFolder().ok()?) }
    }

    /// The one selected file. Opening a file in Explorer leaves it selected.
    fn selected_path(&self) -> Option<String> {
        unsafe {
            let view: IFolderView2 = self.view.cast().ok()?;
            let items = view.GetSelection(false).ok()?;
            if items.GetCount().ok()? != 1 {
                return None;
            }
            file_path(&items.GetItemAt(0).ok()?)
        }
    }

    fn visible(&self) -> bool {
        // Windows 11 keeps even the background views WS_VISIBLE. The top
        // tab host in the frame's child z-order contains the presented view.
        unsafe {
            if !IsWindowVisible(self.handle).as_bool() {
                return false;
            }
            let frame = GetAncestor(self.handle, GA_ROOT);
            if frame.0.is_null() {
                return false;
            }
            let top = FindWindowExW(
                Some(frame),
                None,
                windows::core::w!("ShellTabWindowClass"),
                None,
            );
            match top {
                Ok(host) => IsChild(host, self.handle).as_bool(),
                Err(_) => true, // Classic Explorer has no tab host.
            }
        }
    }

    fn open_separately(&self, target: &Target) -> bool {
        unsafe {
            self.browser
                .BrowseObject(target.parent.0, SBSP_NEWBROWSER)
                .is_ok()
        }
    }

    fn selected(&self, target: &Target) -> Option<bool> {
        unsafe {
            let items = self
                .view
                .cast::<IFolderView2>()
                .ok()?
                .GetSelection(false)
                .ok()?;
            if items.GetCount().ok()? != 1 {
                return Some(false);
            }
            let item = Pidl(SHGetIDListFromObject(&items.GetItemAt(0).ok()?).ok()?);
            Some(!item.0.is_null() && ILIsEqual(item.0, target.item.0).as_bool())
        }
    }

    fn select(&self, target: &Target) -> bool {
        let flags = SVSI_SELECT.0 | SVSI_FOCUSED.0 | SVSI_ENSUREVISIBLE.0 | SVSI_DESELECTOTHERS.0;
        unsafe {
            if self.view.SelectItem(target.child(), flags as u32).is_err()
                || !self.visible()
                || self.selected(target) != Some(true)
            {
                return false;
            }
            let frame = GetAncestor(self.handle, GA_ROOT);
            if IsIconic(frame).as_bool() {
                let _ = ShowWindowAsync(frame, SW_RESTORE);
            }
            let _ = SetForegroundWindow(frame);
            true
        }
    }
}

/// Every file as the window shows it, with its sorting and groups.
fn files(view: &IFolderView) -> Option<Vec<String>> {
    unsafe {
        let items: IShellItemArray = view.Items(SVGIO_ALLVIEW | SVGIO_FLAG_VIEWORDER).ok()?;
        Some(
            (0..items.GetCount().ok()?)
                .filter_map(|index| file_path(&items.GetItemAt(index).ok()?))
                .collect(),
        )
    }
}

fn file_path(item: &IShellItem) -> Option<String> {
    unsafe {
        let name = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path = name.to_string().ok();
        CoTaskMemFree(Some(name.0.cast_const().cast()));
        path
    }
}

/// The files around `path` in the order of the Explorer window that shows it.
/// The window with this file selected wins, then one that is in front.
pub(in crate::player) fn shown_order(path: &Path) -> Option<Vec<String>> {
    let same = |other: &str, path: &Path| same_local_path(Path::new(other), path);
    let folder = path.parent()?;
    let _apartment = Apartment::enter()?;
    let windows: IShellWindows = unsafe { CoCreateInstance(&ShellWindows, None, CLSCTX_ALL).ok()? };
    let (_, tab) = (0..unsafe { windows.Count().ok()? })
        .filter_map(|index| {
            let tab = Tab::at(&windows, index)?;
            let opened = tab.selected_path().is_some_and(|file| same(&file, path));
            (opened || tab.folder().is_some_and(|here| same(&here, folder)))
                .then(|| ((opened, tab.visible()), tab))
        })
        .max_by_key(|(rank, _)| *rank)?;
    files(&tab.view.cast().ok()?)
}

fn find(windows: &IShellWindows, target: &Target) -> Option<Tab> {
    let count = unsafe { windows.Count().ok()? };
    let mut hidden = None;
    for i in 0..count {
        if let Some(tab) = Tab::matching(windows, i, target) {
            if tab.visible() {
                return Some(tab);
            }
            hidden = Some(tab);
        }
    }
    hidden
}

pub(super) fn reveal_item(path: &Path) -> bool {
    let Some(_apartment) = Apartment::enter() else {
        return false;
    };
    let Some(target) = Target::parse(path) else {
        return false;
    };
    let Ok(windows) =
        (unsafe { CoCreateInstance::<_, IShellWindows>(&ShellWindows, None, CLSCTX_ALL) })
    else {
        return target.open();
    };
    let mut native_requested = false;
    let mut separate = false;
    for wait in [0, 50, 100, 200, 350, 500, 800] {
        if wait > 0 {
            thread::sleep(Duration::from_millis(wait));
        }
        if let Some(tab) = find(&windows, &target) {
            if tab.visible() {
                if tab.select(&target) {
                    return true;
                }
            } else if !separate {
                // Never navigate an unrelated active tab away from the user's work.
                separate = tab.open_separately(&target);
            }
        }
        if !native_requested && !separate {
            native_requested = target.open();
            if !native_requested {
                return false;
            }
        }
    }
    // Slow or non-standard shell views may not support selection readback.
    // A separate window initially navigates only to the folder.
    native_requested || target.open()
}

#[cfg(test)]
impl super::Controller {
    pub(in crate::player) fn probe_explorer_selection(path: &Path) -> Option<bool> {
        let _apartment = Apartment::enter()?;
        let target = Target::parse(path)?;
        let windows: IShellWindows =
            unsafe { CoCreateInstance(&ShellWindows, None, CLSCTX_ALL).ok()? };
        let tab = find(&windows, &target)?;
        tab.visible().then(|| tab.selected(&target)).flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn child_is_relative_to_the_exact_parent() {
        let _apartment = Apartment::enter().unwrap();
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("Tést, movie 01.mp4");
        std::fs::write(&file, []).unwrap();
        let target = Target::parse(&file).unwrap();
        let mixed = folder.path().join("nested/../Tést, movie 01.mp4");
        let normalized = Target::parse(&mixed).unwrap();
        assert!(unsafe { ILIsEqual(normalized.item.0, target.item.0).as_bool() });
        let directory = Target::parse(folder.path()).unwrap();
        unsafe {
            assert!(ILIsEqual(target.parent.0, directory.item.0).as_bool());
            let full = Pidl(windows::Win32::UI::Shell::ILCombine(
                Some(target.parent.0),
                Some(target.child()),
            ));
            assert!(ILIsEqual(full.0, target.item.0).as_bool());
        }
    }

    #[test]
    #[ignore = "opens Explorer in an interactive Windows session"]
    fn explorer_selects_the_exact_file_in_a_visible_view() {
        let _apartment = Apartment::enter().unwrap();
        let windows: IShellWindows =
            unsafe { CoCreateInstance(&ShellWindows, None, CLSCTX_ALL).unwrap() };
        let folder = tempfile::tempdir().unwrap();
        let paths =
            ["Tést, movie 01.mp4", "Tést, movie 02.mp4"].map(|name| folder.path().join(name));
        for path in &paths {
            std::fs::write(path, []).unwrap();
        }
        let second = tempfile::tempdir().unwrap();
        let another = second.path().join("movie.mp4");
        std::fs::write(&another, []).unwrap();
        for path in [&paths[0], &paths[1], &paths[0], &another] {
            if path == another.as_path() {
                let tab = find(&windows, &Target::parse(&paths[0]).unwrap()).unwrap();
                let dest = Target::parse(path).unwrap();
                assert!(tab.open_separately(&dest));
                assert!(
                    (0..30).any(|_| {
                        thread::sleep(Duration::from_millis(100));
                        find(&windows, &dest).is_some_and(|t| t.visible())
                    }),
                    "separate window did not appear"
                );
                assert!(tab.visible(), "another tab was replaced");
            }
            let target = Target::parse(path).unwrap();
            assert!(reveal_item(path));
            let tab = find(&windows, &target).expect("no matching Explorer folder");
            assert!(tab.visible());
            assert_eq!(tab.selected(&target), Some(true));
        }
    }

    /// The same view that Explorer shows, in a hidden window of this test.
    #[test]
    #[ignore = "needs an interactive Windows session"]
    fn the_order_of_an_explorer_view_is_read() {
        use windows::Win32::{
            Foundation::{PROPERTYKEY, RECT},
            UI::{
                Shell::{
                    ExplorerBrowser, FOLDERSETTINGS, FVM_DETAILS, IExplorerBrowser, SORT_ASCENDING,
                    SORT_DESCENDING, SORTCOLUMN, SORTDIRECTION,
                },
                WindowsAndMessaging::{
                    CreateWindowExW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW,
                    TranslateMessage, WS_OVERLAPPEDWINDOW,
                },
            },
        };
        let property = |pid| PROPERTYKEY {
            fmtid: windows::core::GUID::from_u128(0xb725f130_47ef_101a_a5f1_02608c9eebac),
            pid,
        };
        let (name, size, modified) = (property(10), property(12), property(14));
        let _apartment = Apartment::enter().unwrap();
        let folder = tempfile::tempdir().unwrap();
        // By date: c, a, d, b. By size: d, c, b, a.
        let start = std::time::SystemTime::now() - Duration::from_secs(900_000);
        for (file, day, size) in [("c", 0, 2), ("a", 2, 4), ("d", 4, 1), ("b", 6, 3)] {
            let path = folder.path().join(format!("{file}.mp4"));
            std::fs::write(&path, vec![0; size * 4096]).unwrap();
            let file = std::fs::File::options().write(true).open(path).unwrap();
            file.set_modified(start + Duration::from_secs(day * 86_400))
                .unwrap();
        }
        for i in 0..2000 {
            std::fs::write(folder.path().join(format!("extra {i}.txt")), []).unwrap();
        }
        let settle = || {
            let end = std::time::Instant::now() + Duration::from_millis(900);
            let mut message = MSG::default();
            while std::time::Instant::now() < end {
                while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() } {
                    unsafe {
                        let _ = TranslateMessage(&message);
                        DispatchMessageW(&message);
                    }
                }
                thread::sleep(Duration::from_millis(5));
            }
        };
        let window = unsafe {
            CreateWindowExW(
                Default::default(),
                windows::core::w!("STATIC"),
                None,
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                600,
                400,
                None,
                None,
                None,
                None,
            )
        }
        .unwrap();
        let browser: IExplorerBrowser =
            unsafe { CoCreateInstance(&ExplorerBrowser, None, CLSCTX_ALL) }.unwrap();
        let area = RECT {
            right: 600,
            bottom: 400,
            ..Default::default()
        };
        let look = FOLDERSETTINGS {
            ViewMode: FVM_DETAILS.0 as u32,
            fFlags: 0,
        };
        let target = Target::parse(&folder.path().join("a.mp4")).unwrap();
        unsafe {
            browser.Initialize(window, &area, Some(&look)).unwrap();
            browser.BrowseToIDList(target.parent.0, 0).unwrap();
        }
        settle();
        let view: IFolderView2 = unsafe { browser.GetCurrentView() }.unwrap();
        let sort = |propkey, direction: SORTDIRECTION| {
            unsafe { view.SetSortColumns(&[SORTCOLUMN { propkey, direction }]) }.unwrap();
            settle();
            let clock = std::time::Instant::now();
            let order = files(&view.cast().unwrap()).unwrap();
            println!("{} files in {:?}", order.len(), clock.elapsed());
            order
                .iter()
                .filter_map(|file| Path::new(file).file_name()?.to_str()?.strip_suffix(".mp4"))
                .collect::<String>()
        };
        let mut found = vec![
            sort(modified, SORT_ASCENDING),
            sort(modified, SORT_DESCENDING),
            sort(name, SORT_ASCENDING),
            sort(name, SORT_DESCENDING),
            sort(size, SORT_ASCENDING),
        ];
        // Printed only: the date groups depend on today's date.
        unsafe { view.SetGroupBy(&modified, true).unwrap() };
        found.push(sort(name, SORT_ASCENDING));
        unsafe {
            browser.Destroy().unwrap();
            DestroyWindow(window).unwrap();
        }
        println!("{found:?}");
        assert_eq!(found[..5], ["cadb", "bdac", "abcd", "dcba", "dcba"]);
    }
}
