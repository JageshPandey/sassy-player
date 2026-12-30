//! The Arke file manager can stand in for Explorer. It has no window that can be
//! asked for its files, but it saves how each folder is sorted.
use super::media::same_local_path;
use crate::media_paths::natural_name_key;
use serde::Deserialize;
use std::{
    cmp::Ordering,
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

#[derive(Clone, Debug, Deserialize)]
struct Key {
    sort_by: String,
    #[serde(default)]
    descending: bool,
}

#[derive(Deserialize)]
struct Folder {
    path: String,
    #[serde(flatten)]
    first: Key,
    #[serde(default)]
    then_by: Vec<Key>,
    #[serde(default)]
    subfolders: bool,
}

#[derive(Deserialize)]
struct Views {
    folders: Vec<Folder>,
}

#[derive(Deserialize)]
struct Settings {
    sort_by: String,
    #[serde(default)]
    sort_descending: bool,
    #[serde(default = "yes")]
    remember_folder_views: bool,
}

fn yes() -> bool {
    true
}

/// A saved folder may end with a separator.
fn same_folder(left: &Path, right: &Path) -> bool {
    let plain = |path: &Path| path.components().collect::<PathBuf>();
    same_local_path(&plain(left), &plain(right))
}

/// The folder's own choice, or a folder above that includes its subfolders, or
/// the choice for all folders.
fn keys(folder: &Path, settings: &str, views: &str, downloads: Option<&Path>) -> Option<Vec<Key>> {
    let settings: Settings = serde_json::from_str(settings).ok()?;
    if settings.remember_folder_views {
        let views = serde_json::from_str::<Views>(views).map_or(Vec::new(), |views| views.folders);
        for (depth, place) in folder.ancestors().enumerate() {
            if let Some(view) = views.iter().find(|view| {
                (depth == 0 || view.subfolders) && same_folder(Path::new(&view.path), place)
            }) {
                let mut keys = vec![view.first.clone()];
                keys.extend(view.then_by.iter().cloned());
                return Some(keys);
            }
        }
        // Like Explorer, Arke starts Downloads with the newest file.
        if downloads.is_some_and(|downloads| same_folder(downloads, folder)) {
            return Some(vec![Key {
                sort_by: "modified".into(),
                descending: true,
            }]);
        }
    }
    Some(vec![Key {
        sort_by: settings.sort_by,
        descending: settings.sort_descending,
    }])
}

struct Facts<'a> {
    name: &'a str,
    extension: String,
    size: u64,
    modified: Option<SystemTime>,
    created: Option<SystemTime>,
}

impl<'a> Facts<'a> {
    fn read(file: &'a str) -> Self {
        let path = Path::new(file);
        let info = fs::metadata(path).ok();
        let text = |part: Option<&'a std::ffi::OsStr>| part.and_then(|p| p.to_str()).unwrap_or("");
        Self {
            name: text(path.file_name()),
            extension: text(path.extension()).to_lowercase(),
            size: info.as_ref().map_or(0, |info| info.len()),
            modified: info.as_ref().and_then(|info| info.modified().ok()),
            created: info.as_ref().and_then(|info| info.created().ok()),
        }
    }
}

fn sort(files: &mut [String], keys: &[Key]) -> bool {
    // Some columns need every file to be opened. The names are used then.
    if !keys.iter().all(|key| {
        matches!(
            key.sort_by.as_str(),
            "name" | "modified" | "created" | "size" | "type" | "extension"
        )
    }) {
        return false;
    }
    let by_name = Key {
        sort_by: "name".into(),
        descending: keys.first().is_some_and(|key| key.descending),
    };
    let mut rows: Vec<_> = files
        .iter()
        .map(|file| {
            let facts = Facts::read(file);
            (natural_name_key(facts.name), facts, file.clone())
        })
        .collect();
    rows.sort_by(|(a_name, a, _), (b_name, b, _)| {
        for key in keys.iter().chain([&by_name]) {
            let order = match key.sort_by.as_str() {
                "modified" => a.modified.cmp(&b.modified),
                "created" => a.created.cmp(&b.created),
                "size" => a.size.cmp(&b.size),
                "type" | "extension" => a.extension.cmp(&b.extension),
                _ => a_name.cmp(b_name),
            };
            if order != Ordering::Equal {
                return if key.descending {
                    order.reverse()
                } else {
                    order
                };
            }
        }
        Ordering::Equal
    });
    let sorted: Vec<_> = rows.into_iter().map(|(_, _, file)| file).collect();
    files.clone_from_slice(&sorted);
    true
}

fn opens_with_arke(command: &str) -> bool {
    command.to_ascii_lowercase().contains(r"\arke.exe")
}

/// Whether folders open in Arke on this computer, or one of its windows is open.
fn in_use() -> bool {
    let window = unsafe {
        windows::Win32::UI::WindowsAndMessaging::FindWindowW(
            windows::core::w!("ArkeWindow"),
            windows::core::PCWSTR::null(),
        )
    };
    window.is_ok()
        || windows_registry::CURRENT_USER
            .open(r"Software\Classes\Folder\shell\open\command")
            .and_then(|key| key.get_string(""))
            .is_ok_and(|command| opens_with_arke(&command))
}

/// Sorts the files of the folder of `chosen` as Arke shows them.
pub(super) fn sort_as_shown(files: &mut [String], chosen: &Path) -> bool {
    let (true, Some(folder), Some(data)) = (in_use(), chosen.parent(), dirs::config_dir()) else {
        return false;
    };
    let read = |name| fs::read_to_string(data.join("Arke").join(name)).unwrap_or_default();
    let keys = keys(
        folder,
        &read("settings.json"),
        &read("folder_views.json"),
        dirs::download_dir().as_deref(),
    );
    keys.is_some_and(|keys| sort(files, &keys))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const SETTINGS: &str = r#"{"version":4,"sort_by":"modified","sort_descending":false}"#;
    const VIEWS: &str = r#"{"version":1,"folders":[
        {"path":"C:\\Clips","view":"icons","icons":104,"sort_by":"size","descending":true,
         "then_by":[{"sort_by":"created"}],"subfolders":true,"group":{"on":false}},
        {"path":"C:\\Clips\\Own","view":"details","sort_by":"name"}]}"#;

    #[test]
    fn the_nearest_choice_for_a_folder_is_used() {
        let choice = |folder: &str, settings: &str| {
            keys(
                Path::new(folder),
                settings,
                VIEWS,
                Some(Path::new(r"C:\Downloads")),
            )
            .unwrap()
            .iter()
            .map(|key| format!("{}{}", key.sort_by, if key.descending { "-" } else { "+" }))
            .collect::<Vec<_>>()
        };
        assert_eq!(choice(r"c:\clips\", SETTINGS), ["size-", "created+"]);
        assert_eq!(choice(r"C:\Clips\New", SETTINGS), ["size-", "created+"]);
        assert_eq!(choice(r"C:\Clips\Own", SETTINGS), ["name+"]);
        // This one speaks only for itself.
        assert_eq!(
            choice(r"C:\Clips\Own\More", SETTINGS),
            ["size-", "created+"]
        );
        assert_eq!(choice(r"C:\Other", SETTINGS), ["modified+"]);
        assert_eq!(choice(r"C:\Downloads", SETTINGS), ["modified-"]);
        let forget = SETTINGS.replace('{', r#"{"remember_folder_views":false,"#);
        assert_eq!(choice(r"C:\Clips", &forget), ["modified+"]);
        assert!(keys(Path::new(r"C:\Clips"), "", VIEWS, None).is_none());
    }

    #[test]
    fn the_folder_app_is_recognized() {
        assert!(opens_with_arke(r#""C:\Programs\Arke\Arke.exe" "%1""#));
        assert!(!opens_with_arke(r"C:\Windows\Explorer.exe"));
        assert!(!opens_with_arke(r"C:\Tools\notarke.exe"));
    }

    #[test]
    fn files_are_sorted_by_date_and_ties_by_name() {
        let folder = tempfile::tempdir().unwrap();
        let start = SystemTime::now() - Duration::from_secs(90_000);
        let mut files = Vec::new();
        for (name, hour) in [("a 10", 2), ("a 9", 2), ("b", 0), ("c", 1)] {
            let path = folder.path().join(format!("{name}.mp4"));
            fs::write(&path, []).unwrap();
            let file = fs::File::options().write(true).open(&path).unwrap();
            file.set_modified(start + Duration::from_secs(hour * 3600))
                .unwrap();
            files.push(path.to_string_lossy().into_owned());
        }
        let mut order = |sort_by: &str, descending| {
            let key = Key {
                sort_by: sort_by.into(),
                descending,
            };
            sort(&mut files, &[key]).then(|| {
                files
                    .iter()
                    .map(|f| Path::new(f).file_stem().unwrap().to_str().unwrap())
                    .collect::<Vec<_>>()
                    .join(",")
            })
        };
        assert_eq!(order("modified", false).unwrap(), "b,c,a 9,a 10");
        assert_eq!(order("modified", true).unwrap(), "a 10,a 9,c,b");
        assert_eq!(order("bitrate", true), None);
    }
}
