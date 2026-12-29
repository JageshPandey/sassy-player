//! Marked parts of a video that play one after another and then start again.
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use anyhow::Result;
use libmpv2::{
    Format, Mpv,
    events::{Event, PropertyData},
};
use serde_json::Value;

use super::Controller;
use crate::playback_store::Section;

/// Shorter parts cannot be repeated smoothly by the engine.
const SHORTEST: f64 = 0.2;
const MOST_UNDO: usize = 50;
/// Going back from this far inside a section returns to its own start.
const REPLAY_AFTER: f64 = 1.5;

fn usable(section: &Section) -> bool {
    section.end - section.start >= SHORTEST
}

/// Sections never overlap. The newest mark wins: it cuts into its neighbours,
/// and a mark inside an older section corrects that section.
fn add(list: &[Section], new: Section) -> Vec<Section> {
    let mut next: Vec<Section> = list
        .iter()
        .filter(|old| old.start >= new.start || old.end <= new.end)
        .map(|old| {
            let mut old = *old;
            if old.start < new.start {
                old.end = old.end.min(new.start);
            } else {
                old.start = old.start.max(new.end);
            }
            old
        })
        .filter(usable)
        .collect();
    next.push(new);
    next.sort_by(|a, b| a.start.total_cmp(&b.start));
    next
}

/// Without a new start, the end belongs to the section before it. With no
/// section there, everything up to this place becomes one.
fn end_at(list: &[Section], at: f64) -> Option<Vec<Section>> {
    let start = list
        .iter()
        .rfind(|old| at - old.start >= SHORTEST)
        .map_or(0., |old| old.start);
    let new = Section { start, end: at };
    usable(&new).then(|| {
        let others: Vec<_> = list.iter().copied().filter(|s| s.start != start).collect();
        add(&others, new)
    })
}

/// The section that contains this moment.
pub(in crate::player) fn section_at(list: &[Section], at: f64) -> Option<usize> {
    list.iter().position(|s| at >= s.start && at < s.end)
}

fn neighbour(list: &[Section], at: f64, forward: bool) -> Option<usize> {
    if list.is_empty() {
        None
    } else if forward {
        Some(list.iter().position(|s| s.start > at + 0.05).unwrap_or(0))
    } else {
        Some(
            list.iter()
                .rposition(|s| s.start < at - REPLAY_AFTER)
                .unwrap_or(list.len() - 1),
        )
    }
}

/// Where to continue when playback runs from `from` to `to` over an end.
/// Jumps made by the viewer never count, so every place stays reachable.
fn landing(list: &[Section], from: f64, to: f64) -> Option<f64> {
    let inside = section_at(list, from)?;
    let end = list[inside].end;
    let next = list[(inside + 1) % list.len()].start;
    // Sections that touch each other play on without a jump.
    (to >= end && !(0. ..0.05).contains(&(next - end))).then_some(next)
}

/// Follows playback frame by frame. The clock of the window is far too slow
/// to leave a section on time.
pub(super) struct Watch {
    sections: Arc<Mutex<Vec<Section>>>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Watch {
    fn start(mpv: &Mpv, list: Vec<Section>) -> Result<Self> {
        let client = mpv.create_client(None)?;
        client.disable_deprecated_events()?;
        client.observe_property("time-pos", Format::Double, 1)?;
        let sections = Arc::new(Mutex::new(list));
        let stop = Arc::new(AtomicBool::new(false));
        let (shared, stopped) = (sections.clone(), stop.clone());
        let thread = std::thread::Builder::new()
            .name("section loop".into())
            .spawn(move || follow(&client, &shared, &stopped))?;
        Ok(Self {
            sections,
            stop,
            thread: Some(thread),
        })
    }

    pub(super) fn finish(mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

fn follow(client: &Mpv, sections: &Mutex<Vec<Section>>, stop: &AtomicBool) {
    let mut before: Option<f64> = None;
    let mut seeking = false;
    while !stop.load(Ordering::Acquire) {
        let at = match client.wait_event(0.05) {
            Some(Ok(Event::Shutdown)) => return,
            Some(Ok(Event::Seek | Event::StartFile)) => {
                (before, seeking) = (None, true);
                continue;
            }
            Some(Ok(Event::PlaybackRestart)) => {
                seeking = false;
                before = client.get_property("time-pos").ok();
                continue;
            }
            Some(Ok(Event::PropertyChange {
                change: PropertyData::Double(at),
                ..
            })) if !seeking => at,
            _ => continue,
        };
        let Some(from) = before.replace(at) else {
            continue;
        };
        // The next frame would already belong to the time after the section.
        let step = (at - from).clamp(0., 0.1);
        let target = {
            let list = sections.lock().unwrap_or_else(|e| e.into_inner());
            landing(&list, from, at + step)
                .map(|start| (start, section_at(&list, from).map(|i| list[i].end)))
        };
        let Some((start, end)) = target else { continue };
        if client.get_property::<bool>("pause").unwrap_or(true) {
            continue;
        }
        let speed = client.get_property::<f64>("speed").unwrap_or(1.).max(0.1);
        let rest = (end.unwrap_or(at) - at).max(0.) / speed;
        std::thread::sleep(std::time::Duration::from_secs_f64(rest.min(0.1)));
        if stop.load(Ordering::Acquire) {
            return;
        }
        if client
            .command("seek", &[&start.to_string(), "absolute+exact"])
            .is_ok()
        {
            (before, seeking) = (None, true);
        }
    }
}

impl Controller {
    pub(super) fn section_action(&mut self, kind: &str, value: Value) -> Result<()> {
        if !self.ui.loaded {
            return Ok(());
        }
        let list = self.ui.sections.clone();
        let index = |value: &Value| {
            value
                .as_u64()
                .map(|i| i as usize)
                .filter(|i| *i < list.len())
        };
        match kind {
            "loopStart" => {
                // Nothing jumps away while the viewer looks for the end.
                self.ui.section_start = Some(self.here());
                self.apply_sections()?;
            }
            "loopEnd" => {
                self.read_sections()?;
                let list = self.ui.sections.clone();
                let at = self.here();
                let new = self
                    .ui
                    .section_start
                    .map(|start| Section { start, end: at })
                    .filter(usable);
                let next = match new {
                    Some(new) => Some(add(&list, new)),
                    None => end_at(&list, at),
                };
                if let Some(next) = next {
                    // The first section starts to repeat at once. A loop that
                    // was paused stays paused, to mark more while watching.
                    if list.is_empty() {
                        self.ui.section_loop = true;
                    }
                    self.ui.section_start = None;
                    self.change_sections(next)?;
                    // Show at once that it repeats.
                    let list = &self.ui.sections;
                    if self.sections_active()
                        && let Some(i) = list.iter().position(|s| s.end == at)
                    {
                        let next = list[(i + 1) % list.len()].start;
                        self.seek(next)?;
                    }
                }
            }
            "clearLoop" => {
                self.read_sections()?;
                self.ui.section_start = None;
                self.change_sections(Vec::new())?;
            }
            "undoSection" => {
                if self.ui.section_start.take().is_some() {
                    self.apply_sections()?;
                } else if let Some(before) = self.section_undo.pop() {
                    if list.is_empty() && !before.is_empty() {
                        self.ui.section_loop = true;
                    }
                    self.store_sections(before)?;
                }
            }
            "removeSection" => {
                if let Some(i) = index(&value) {
                    let mut next = list.to_vec();
                    next.remove(i);
                    self.change_sections(next)?;
                }
            }
            // [section, "start" or "end", seconds]
            "moveSection" => {
                if let Some(i) = value.get(0).and_then(index)
                    && let Some(by) = value.get(2).and_then(Value::as_f64)
                {
                    let mut next = list.to_vec();
                    let floor = i.checked_sub(1).map_or(0., |before| list[before].end);
                    let ceiling = list.get(i + 1).map_or(f64::MAX, |after| after.start);
                    let ceiling = if self.ui.duration > 0. {
                        ceiling.min(self.ui.duration)
                    } else {
                        ceiling
                    };
                    let place = |at: f64| ((at + by) * 10.).round() / 10.;
                    if value.get(1).and_then(Value::as_str) == Some("start") {
                        next[i].start = place(next[i].start).max(floor);
                    } else {
                        next[i].end = place(next[i].end).min(ceiling);
                    }
                    if usable(&next[i]) && next[i] != list[i] {
                        self.change_sections(next)?;
                    }
                }
            }
            "toggleSections" if !list.is_empty() => {
                self.ui.section_start = None;
                self.ui.section_loop = !self.ui.section_loop;
                self.apply_sections()?;
                if self.ui.section_loop && section_at(&list, self.here()).is_none() {
                    self.seek(list[0].start)?;
                }
            }
            "openSection" => {
                if let Some(i) = index(&value) {
                    self.seek(list[i].start)?;
                }
            }
            "nextSection" | "previousSection" => {
                if let Some(i) = neighbour(&list, self.here(), kind == "nextSection") {
                    self.seek(list[i].start)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Whether playback stays inside the marked sections right now.
    pub(super) fn sections_active(&self) -> bool {
        self.ui.section_loop && self.ui.section_start.is_none() && !self.ui.sections.is_empty()
    }

    fn apply_sections(&mut self) -> Result<()> {
        let active = self.sections_active();
        let list = if active { &self.ui.sections[..] } else { &[] };
        // The engine repeats one part by itself, without any gap.
        let one = match list {
            [one] => Some(*one),
            _ => None,
        };
        let Some(mpv) = &self.mpv else { return Ok(()) };
        for (name, value) in [
            ("ab-loop-a", one.map(|s| s.start)),
            ("ab-loop-b", one.map(|s| s.end)),
        ] {
            match value {
                Some(seconds) => mpv.set_property(name, seconds)?,
                None => mpv.set_property(name, "no")?,
            }
        }
        if list.len() < 2 {
            self.section_watch = None;
        } else if let Some(watch) = &self.section_watch {
            *watch.sections.lock().unwrap_or_else(|e| e.into_inner()) = list.to_vec();
        } else {
            self.section_watch = Some(Watch::start(mpv, list.to_vec())?);
        }
        Ok(())
    }

    fn change_sections(&mut self, next: Vec<Section>) -> Result<()> {
        if self.section_undo.len() == MOST_UNDO {
            self.section_undo.remove(0);
        }
        self.section_undo.push(self.ui.sections.to_vec());
        self.store_sections(next)
    }

    /// Sections of an earlier session show up on the timeline, but the video
    /// plays as usual until the viewer turns the loop on.
    pub(super) fn found_sections(&mut self, list: Vec<Section>) {
        if !self.sections_ready {
            self.ui.sections = list.into();
            self.sections_ready = true;
        }
    }

    pub(super) fn forget_sections(&mut self) {
        let used = self.sections_active();
        self.ui.sections = Arc::default();
        self.ui.section_start = None;
        self.ui.section_loop = false;
        self.section_undo.clear();
        self.sections_ready = false;
        if used {
            let _ = self.apply_sections();
        }
    }

    /// Read the list before the first change if it has not arrived yet.
    pub(super) fn read_sections(&mut self) -> Result<()> {
        if !self.sections_ready
            && let Some(source) = self.marks_source()
        {
            let list = self.store()?.sections(&source);
            self.found_sections(list.map_err(anyhow::Error::msg)?);
        }
        self.sections_ready = true;
        Ok(())
    }

    fn store_sections(&mut self, list: Vec<Section>) -> Result<()> {
        // Private playback and streams keep their sections until the video is
        // closed, but never write them down.
        if let Some(source) = self.marks_source() {
            self.store()?
                .save_sections(&source, &list)
                .map_err(anyhow::Error::msg)?;
        }
        if list.is_empty() {
            self.ui.section_loop = false;
        }
        self.ui.sections = list.into();
        self.apply_sections()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(start: f64, end: f64) -> Section {
        Section { start, end }
    }

    #[test]
    fn the_newest_section_wins_where_two_meet() {
        let list = add(&add(&[], part(30., 40.)), part(10., 20.));
        assert_eq!(list, [part(10., 20.), part(30., 40.)]);
        // It cuts into its neighbours.
        assert_eq!(
            add(&list, part(15., 32.)),
            [part(10., 15.), part(15., 32.), part(32., 40.)]
        );
        // Inside an older one it corrects it, around it it replaces it.
        assert_eq!(add(&list, part(12., 18.)), [part(12., 18.), part(30., 40.)]);
        assert_eq!(add(&list, part(5., 50.)), [part(5., 50.)]);
        // Nothing too short to play is left over.
        assert_eq!(add(&list, part(10.1, 25.)).len(), 2);
    }

    #[test]
    fn an_end_alone_moves_the_section_before_it() {
        assert_eq!(end_at(&[], 8.).unwrap(), [part(0., 8.)]);
        assert!(end_at(&[], 0.1).is_none());
        let list = [part(10., 20.), part(30., 40.)];
        assert_eq!(
            end_at(&list, 25.).unwrap(),
            [part(10., 25.), part(30., 40.)]
        );
        assert_eq!(
            end_at(&list, 35.).unwrap(),
            [part(10., 20.), part(30., 35.)]
        );
        assert_eq!(
            end_at(&list, 5.).unwrap(),
            [part(0., 5.), part(10., 20.), part(30., 40.)]
        );
    }

    #[test]
    fn sections_play_in_order_and_start_again() {
        let list = [part(10., 20.), part(30., 40.), part(40., 50.)];
        assert_eq!(landing(&list, 19.99, 20.02), Some(30.));
        assert_eq!(landing(&list, 39.99, 40.02), None);
        assert_eq!(landing(&list, 49.99, 50.02), Some(10.));
        assert_eq!(landing(&list, 15., 15.04), None);
        // Outside of every section the video simply plays.
        assert_eq!(landing(&list, 25., 25.04), None);
    }

    #[test]
    fn stepping_through_sections_wraps_around() {
        let list = [part(10., 20.), part(30., 40.)];
        assert_eq!(neighbour(&list, 12., true), Some(1));
        assert_eq!(neighbour(&list, 35., true), Some(0));
        assert_eq!(neighbour(&list, 35., false), Some(1));
        assert_eq!(neighbour(&list, 30.5, false), Some(0));
        assert_eq!(neighbour(&list, 10.5, false), Some(1));
        assert_eq!(neighbour(&[], 5., true), None);
    }
}
