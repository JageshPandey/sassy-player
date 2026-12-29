use redb::{ReadableDatabase, ReadableTable, TableError};
use serde::{Deserialize, Serialize};

use super::{PlaybackStore, SECTIONS_BY_PATH, helpers::store_key_for_path};

const LIMIT: usize = 200;

/// A part of a video that repeats together with the other ones.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub struct Section {
    /// Seconds from the start of the video.
    pub start: f64,
    pub end: f64,
}

impl PlaybackStore {
    /// Marked sections of one local file, earliest first.
    pub fn sections(&self, path: &str) -> Result<Vec<Section>, String> {
        let read = self.database.begin_read().map_err(|e| e.to_string())?;
        let table = match read.open_table(SECTIONS_BY_PATH) {
            Ok(table) => table,
            Err(TableError::TableDoesNotExist(_)) => return Ok(Vec::new()),
            Err(error) => return Err(error.to_string()),
        };
        let stored = table
            .get(store_key_for_path(path).as_str())
            .map_err(|e| e.to_string())?;
        let mut list: Vec<Section> = stored
            .map(|value| serde_json::from_str(value.value()))
            .transpose()
            .map_err(|e| format!("failed to decode sections: {e}"))?
            .unwrap_or_default();
        list.retain(|item| item.start >= 0. && item.end > item.start && item.end.is_finite());
        list.sort_by(|a, b| a.start.total_cmp(&b.start));
        list.truncate(LIMIT);
        Ok(list)
    }

    pub fn save_sections(&mut self, path: &str, list: &[Section]) -> Result<(), String> {
        let key = store_key_for_path(path);
        if key.is_empty() {
            return Err("section path is empty".into());
        }
        let write = self.database.begin_write().map_err(|e| e.to_string())?;
        {
            let mut table = write
                .open_table(SECTIONS_BY_PATH)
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
    fn sections_survive_reopening() {
        let dir = std::env::temp_dir().join(format!("sassy-sections-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("test.redb");
        let part = |start, end| Section { start, end };
        {
            let mut store = PlaybackStore::open(file.clone()).unwrap();
            assert!(store.sections(r"C:\Movies\a.mp4").unwrap().is_empty());
            store
                .save_sections(r"C:\Movies\a.mp4", &[part(30., 40.), part(5., 9.)])
                .unwrap();
        }
        let mut store = PlaybackStore::open(file).unwrap();
        assert_eq!(
            store.sections(r"\\?\c:/movies/A.mp4").unwrap(),
            [part(5., 9.), part(30., 40.)]
        );
        store.save_sections(r"C:\Movies\a.mp4", &[]).unwrap();
        assert!(store.sections(r"C:\Movies\a.mp4").unwrap().is_empty());
        drop(store);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
