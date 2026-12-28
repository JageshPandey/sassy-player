use std::{fs, path::Path};

use super::{
    extensions::{is_supported_media_path, is_video_file},
    sort::sort_media_paths,
};

pub(crate) fn collect_media_files_from_paths(paths: &[String]) -> Result<Vec<String>, String> {
    collect_media_files_cancellable(paths, || false)
}

/// A superseded scan yields no items, never a partial playlist. The caller
/// must still check that the request is current before replacing playback.
pub(crate) fn collect_media_files_cancellable(
    paths: &[String],
    cancelled: impl Fn() -> bool,
) -> Result<Vec<String>, String> {
    let mut media = Vec::new();
    for raw in paths {
        if cancelled() {
            return Ok(Vec::new());
        }
        let text = raw.trim();
        if text.is_empty() {
            continue;
        }

        let path = Path::new(text);
        let Ok(metadata) = path.metadata() else {
            continue;
        };
        if metadata.is_dir() {
            let entries = fs::read_dir(path)
                .map_err(|error| format!("failed to read media directory: {error}"))?;
            for entry in entries {
                if cancelled() {
                    return Ok(Vec::new());
                }
                let entry = entry
                    .map_err(|error| format!("failed to read media directory entry: {error}"))?;
                let path = entry.path();
                if !is_supported_media_path(&path) {
                    continue;
                }
                // Windows directory enumeration already supplies the file type.
                // Follow links just as Path::is_file did for explicit paths.
                let file = match entry.file_type() {
                    Ok(kind) if !kind.is_symlink() => kind.is_file(),
                    _ => path.is_file(),
                };
                if file {
                    media.push(
                        path.into_os_string()
                            .into_string()
                            .unwrap_or_else(|name| name.to_string_lossy().into_owned()),
                    );
                }
            }
        } else if metadata.is_file() && is_supported_media_path(path) {
            media.push(text.to_owned());
        }
    }

    if cancelled() {
        return Ok(Vec::new());
    }
    if media.len() > 1 {
        sort_media_paths(&mut media);
        // Folded full paths break filename ties. All case-insensitive
        // duplicates are adjacent, with the first input spelling first.
        media.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        if cancelled() {
            return Ok(Vec::new());
        }
    }
    Ok(media)
}

/// The files a playlist started from `path` should contain, in natural order.
/// A video only queues videos and a song only queues audio.
pub(crate) fn folder_neighbors(path: &Path, cancelled: impl Fn() -> bool) -> Vec<String> {
    let Some(folder) = path.parent().filter(|p| !p.as_os_str().is_empty()) else {
        return Vec::new();
    };
    let video = is_video_file(path);
    let mut files =
        collect_media_files_cancellable(&[folder.to_string_lossy().into_owned()], cancelled)
            .unwrap_or_default();
    files.retain(|file| is_video_file(Path::new(file)) == video);
    files
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rejected {
    Missing,
    Unsupported,
    EmptyFolder,
}

/// Explain why a request produced no media, naming the first path.
pub(crate) fn rejection(paths: &[String]) -> Option<(Rejected, String)> {
    let text = paths.iter().map(|p| p.trim()).find(|p| !p.is_empty())?;
    let path = Path::new(text);
    let reason = match path.metadata() {
        Err(_) => Rejected::Missing,
        Ok(info) if info.is_dir() => Rejected::EmptyFolder,
        Ok(_) => Rejected::Unsupported,
    };
    let name = path.file_name().map_or_else(
        || text.to_owned(),
        |name| name.to_string_lossy().into_owned(),
    );
    Some((reason, name))
}
