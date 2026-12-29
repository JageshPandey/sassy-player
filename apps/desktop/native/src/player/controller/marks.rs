//! Named places in the current video.
use anyhow::Result;
use serde_json::Value;

use super::Controller;
use crate::playback_store::Bookmark;

/// A second bookmark this close to another one is a repeated key press.
const SAME_PLACE: f64 = 0.5;
const LONGEST_NAME: usize = 120;

impl Controller {
    /// Where the viewer sees the video right now, not at the last sample.
    pub(super) fn here(&self) -> f64 {
        self.mpv
            .as_ref()
            .and_then(|mpv| mpv.get_property::<f64>("time-pos").ok())
            .filter(|at| at.is_finite() && *at >= 0.)
            .unwrap_or(self.ui.position)
    }

    pub(super) fn mark_action(&mut self, kind: &str, value: Value) -> Result<()> {
        if !self.ui.loaded {
            return Ok(());
        }
        let index = |value: &Value| value.as_u64().map(|i| i as usize);
        match kind {
            "addBookmark" => {
                self.read_bookmarks()?;
                let position = self.here();
                let mut list = self.ui.bookmarks.to_vec();
                if list
                    .iter()
                    .any(|item| (item.position - position).abs() < SAME_PLACE)
                {
                    return Ok(());
                }
                list.push(Bookmark {
                    position,
                    name: String::new(),
                });
                self.store_bookmarks(list)?;
            }
            "openBookmark" => {
                if let Some(item) = index(&value).and_then(|i| self.ui.bookmarks.get(i)) {
                    self.seek(item.position)?;
                }
            }
            "deleteBookmark" => {
                if let Some(i) = index(&value).filter(|i| *i < self.ui.bookmarks.len()) {
                    let mut list = self.ui.bookmarks.to_vec();
                    list.remove(i);
                    self.store_bookmarks(list)?;
                }
            }
            "renameBookmark" => {
                if let Some(i) = value.get(0).and_then(index)
                    && let Some(name) = value.get(1).and_then(Value::as_str)
                    && i < self.ui.bookmarks.len()
                {
                    let mut list = self.ui.bookmarks.to_vec();
                    list[i].name = name.trim().chars().take(LONGEST_NAME).collect();
                    self.store_bookmarks(list)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// The local file whose marks may be saved.
    pub(super) fn marks_source(&self) -> Option<String> {
        self.current
            .as_ref()
            .filter(|media| !media.network && !self.session.is_private())
            .map(|media| media.source.clone())
    }

    /// The list normally arrives with the subtitles found beside the video.
    /// Read it before the first change if it has not, so none is lost.
    fn read_bookmarks(&mut self) -> Result<()> {
        if !self.bookmarks_ready
            && let Some(source) = self.marks_source()
        {
            let list = self.store()?.bookmarks(&source);
            self.ui.bookmarks = list.map_err(anyhow::Error::msg)?.into();
        }
        self.bookmarks_ready = true;
        Ok(())
    }

    fn store_bookmarks(&mut self, mut list: Vec<Bookmark>) -> Result<()> {
        list.sort_by(|a, b| a.position.total_cmp(&b.position));
        // Private playback and streams keep their bookmarks until the video
        // is closed, but never write them down.
        if let Some(source) = self.marks_source() {
            self.store()?
                .save_bookmarks(&source, &list)
                .map_err(anyhow::Error::msg)?;
        }
        self.ui.bookmarks = list.into();
        Ok(())
    }
}
