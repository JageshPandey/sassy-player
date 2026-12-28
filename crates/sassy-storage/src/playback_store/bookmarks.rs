use redb::{ReadableDatabase, ReadableTable, TableError};
use serde::{Deserialize, Serialize};

use super::{BOOKMARKS_BY_PATH, PlaybackStore, helpers::store_key_for_path};

const LIMIT: usize = 500;

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Bookmark {
    /// Seconds from the start of the video.
    pub position: f64,
    /// Empty until the user names it.
    #[serde(default)]
    pub name: String,
}

impl PlaybackStore {
    /// Bookmarks of one local file, earliest first.
    pub fn bookmarks(&self, path: &str) -> Result<Vec<Bookmark>, String> {
        let read = self.database.begin_read().map_err(|e| e.to_string())?;
        let table = match read.open_table(BOOKMARKS_BY_PATH) {
            Ok(table) => table,
            Err(TableError::TableDoesNotExist(_)) => return Ok(Vec::new()),
            Err(error) => return Err(error.to_string()),
        };
        let stored = table
            .get(store_key_for_path(path).as_str())
            .map_err(|e| e.to_string())?;
        let mut list: Vec<Bookmark> = stored
            .map(|value| serde_json::from_str(value.value()))
            .transpose()
            .map_err(|e| format!("failed to decode bookmarks: {e}"))?
            .unwrap_or_default();
        list.retain(|item| item.position.is_finite() && item.position >= 0.);
        list.sort_by(|a, b| a.position.total_cmp(&b.position));
        list.truncate(LIMIT);
        Ok(list)
    }

    pub fn save_bookmarks(&mut self, path: &str, list: &[Bookmark]) -> Result<(), String> {
        let key = store_key_for_path(path);
        if key.is_empty() {
            return Err("bookmark path is empty".into());
        }
        let write = self.database.begin_write().map_err(|e| e.to_string())?;
        {
            let mut table = write
                .open_table(BOOKMARKS_BY_PATH)
                .map_err(|e| e.to_string())?;
            if list.is_empty() {
                table.remove(key.as_str()).map_err(|e| e.to_string())?;
            } else {
                let list = &list[..list.len().min(LIMIT)];
                let value = serde_json::to_string(list).map_err(|e| e.to_string())?;
                table
                    .insert(key.as_str(), value.as_str())
                    .map_err(|e| e.to_string())?;
            }
        }
        write.commit().map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bookmarks_survive_reopening_and_clearing_history() {
        let dir = std::env::temp_dir().join(format!("sassy-bookmarks-{}", std::process::id()));
        let path = dir.join("history.redb");
        let mark = |position, name: &str| Bookmark {
            position,
            name: name.into(),
        };
        let mut store = PlaybackStore::open(path.clone()).unwrap();
        assert!(store.bookmarks(r"C:\Movies\a.mp4").unwrap().is_empty());
        store
            .save_bookmarks(r"C:\Movies\a.mp4", &[mark(90.5, "Chase"), mark(12., "")])
            .unwrap();
        store.clear().unwrap();
        drop(store);
        let mut store = PlaybackStore::open(path).unwrap();
        assert_eq!(
            store.bookmarks(r"\\?\c:/movies/A.mp4").unwrap(),
            [mark(12., ""), mark(90.5, "Chase")]
        );
        assert!(store.bookmarks(r"C:\Movies\b.mp4").unwrap().is_empty());
        store.save_bookmarks(r"C:\Movies\a.mp4", &[]).unwrap();
        assert!(store.bookmarks(r"C:\Movies\a.mp4").unwrap().is_empty());
        assert!(store.save_bookmarks("  ", &[]).is_err());
        drop(store);
        let _ = std::fs::remove_dir_all(dir);
    }
}
