//! Places in the current video: the A-B loop and named bookmarks.
use anyhow::Result;
use serde_json::Value;

use super::Controller;
use crate::playback_store::Bookmark;

/// Shorter loops cannot be repeated smoothly by the engine.
const SHORTEST_LOOP: f64 = 0.2;
/// A second bookmark this close to another one is a repeated key press.
const SAME_PLACE: f64 = 0.5;
const LONGEST_NAME: usize = 120;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(in crate::player) struct LoopRange {
    pub start: Option<f64>,
    pub end: Option<f64>,
}

impl LoopRange {
    pub fn complete(self) -> Option<(f64, f64)> {
        self.start.zip(self.end)
    }

    /// A new point wins over an older one that no longer makes sense.
    fn with_start(self, at: f64) -> Self {
        Self {
            start: Some(at),
            end: self.end.filter(|end| end - at >= SHORTEST_LOOP),
        }
    }

    fn with_end(self, at: f64) -> Option<Self> {
        let start = self
            .start
            .filter(|start| at - start >= SHORTEST_LOOP)
            .unwrap_or(0.);
        (at - start >= SHORTEST_LOOP).then_some(Self {
            start: Some(start),
            end: Some(at),
        })
    }
}

impl Controller {
    pub(super) fn set_loop_range(&mut self, range: LoopRange) -> Result<()> {
        if let Some(mpv) = &self.mpv {
            for (name, value) in [("ab-loop-a", range.start), ("ab-loop-b", range.end)] {
                match value {
                    Some(seconds) => mpv.set_property(name, seconds)?,
                    None => mpv.set_property(name, "no")?,
                }
            }
        }
        self.ui.loop_range = range;
        Ok(())
    }

    /// Where the viewer sees the video right now, not at the last sample.
    fn here(&self) -> f64 {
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
            "loopStart" => self.set_loop_range(self.ui.loop_range.with_start(self.here()))?,
            "loopEnd" => {
                if let Some(range) = self.ui.loop_range.with_end(self.here()) {
                    self.set_loop_range(range)?;
                }
            }
            "clearLoop" => self.set_loop_range(LoopRange::default())?,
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

    /// The list normally arrives with the subtitles found beside the video.
    /// Read it before the first change if it has not, so none is lost.
    fn read_bookmarks(&mut self) -> Result<()> {
        if !self.bookmarks_ready
            && !self.session.is_private()
            && let Some(source) = self
                .current
                .as_ref()
                .filter(|media| !media.network)
                .map(|media| media.source.clone())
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
        if !self.session.is_private()
            && let Some(source) = self
                .current
                .as_ref()
                .filter(|media| !media.network)
                .map(|media| media.source.clone())
        {
            self.store()?
                .save_bookmarks(&source, &list)
                .map_err(anyhow::Error::msg)?;
        }
        self.ui.bookmarks = list.into();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loop_points_stay_in_order_whichever_is_set_first() {
        let range = LoopRange::default().with_end(8.).unwrap();
        assert_eq!(range.complete(), Some((0., 8.)));
        let range = range.with_start(5.);
        assert_eq!(range.complete(), Some((5., 8.)));
        // Moving the start past the end begins a new loop.
        let range = range.with_start(20.);
        assert_eq!((range.start, range.end), (Some(20.), None));
        // An end before the start falls back to the beginning of the video.
        let range = range.with_end(12.).unwrap();
        assert_eq!(range.complete(), Some((0., 12.)));
        assert!(LoopRange::default().with_end(0.1).is_none());
    }
}
