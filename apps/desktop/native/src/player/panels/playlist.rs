//! The playlist and the recent files.
//!
//! The playing title is marked four times without relying on colour: moving
//! bars take the place of its number, it is bold, it carries a line that fills
//! while it plays, and the list opens where it is.
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    path::PathBuf,
};

use gpui::{FocusHandle, FontWeight, Rgba, Stateful, Task, UniformListScrollHandle, relative};

use super::*;
use crate::player::{
    style::{CONTROL, space, text},
    theme::Palette,
    widgets::{quiet, tooltip_keys},
};

const ROW: f32 = 40.;
/// Room for the number, or for the bars of the playing title.
const GUTTER: f32 = 24.;
/// Room for a length such as 1:23:45, and for the two buttons that replace it.
const TRAILING: f32 = 2. * CONTROL;
/// Recent files show how far they were watched as well.
const TRAILING_HISTORY: f32 = 104.;

#[derive(Default)]
pub(in crate::player) struct Playlist {
    scroll: UniformListScrollHandle,
    /// The playing title the list was last scrolled to.
    shown: Cell<Option<usize>>,
    rows: RefCell<HashMap<(bool, usize), FocusHandle>>,
    lengths: HashMap<PathBuf, Option<u64>>,
    wanted: Vec<PathBuf>,
    reading: Option<Task<()>>,
}

impl Playlist {
    /// The next time it opens, it opens at the playing title again.
    pub(in crate::player) fn closed(&mut self) {
        self.shown.set(None);
        self.rows.borrow_mut().clear();
        self.wanted.clear();
    }

    /// Nothing about the files stays behind when the private mode changes.
    pub(in crate::player) fn forget(&mut self) {
        *self = Self::default();
    }
}

/// The name without its ending, and the ending on its own.
fn split_name(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(at)
            if at > 0
                && (2..=6).contains(&(name.len() - at))
                && name[at + 1..].chars().all(|c| c.is_ascii_alphanumeric()) =>
        {
            name.split_at(at)
        }
        _ => (name, ""),
    }
}

/// Bars that move with the playing title and rest while it is paused.
fn playing_bars(position: f64, moving: bool, p: Palette) -> Div {
    let height = |bar: usize| {
        if !moving {
            return [5., 9., 6.][bar];
        }
        let wave = (position * [5.1, 7.3, 6.2][bar] + bar as f64 * 1.7).sin();
        8.5 + 4.5 * wave as f32
    };
    div()
        .flex()
        .items_end()
        .justify_center()
        .gap(px(2.))
        .w(px(GUTTER))
        .h(px(14.))
        .flex_none()
        .children((0..3).map(|bar| {
            div()
                .w(px(3.))
                .h(px(height(bar)))
                .rounded(px(1.))
                .bg(p.accent)
        }))
}

/// The line at the lower edge of a row that shows how far a file was played.
fn played_line(share: f32, color: Rgba, p: Palette) -> Div {
    div()
        .absolute()
        .left(px(space::M))
        .right(px(space::M))
        .bottom_0()
        .h(px(2.))
        .rounded_full()
        .bg(p.line)
        .child(
            div()
                .h_full()
                .w(relative(share.clamp(0., 1.)))
                .rounded_full()
                .bg(color),
        )
}

struct Item {
    index: usize,
    history: bool,
    name: SharedString,
    path: Option<PathBuf>,
    /// The right side: a length, or how far a recent file was watched.
    time: SharedString,
    duration_ms: Option<u64>,
    now: bool,
    share: Option<f32>,
}

impl PlayerView {
    pub(super) fn playlist(&self, window: &Window, slide: f32, cx: &Context<Self>) -> Div {
        let ui = &self.ui;
        let p = self.palette;
        let width = window.viewport_size().width;
        let history = self.show_history;
        let rows = history.then(|| self.history_rows());
        let count = rows.as_ref().map_or(ui.queue.len(), |rows| rows.len());
        if !history && ui.queue_index.is_some() && self.playlist.shown.get() != ui.queue_index {
            self.playlist.shown.set(ui.queue_index);
            self.playlist.scroll.scroll_to_item(
                ui.queue_index.unwrap_or_default(),
                gpui::ScrollStrategy::Center,
            );
        }
        let list = div().flex_1().min_h_0().w_full();
        let list = if count > 0 {
            let items = gpui::uniform_list(
                if history {
                    "native-history-items"
                } else {
                    "native-playlist-items"
                },
                count,
                cx.processor(move |this, range: std::ops::Range<usize>, window, cx| {
                    this.playlist_rows(range, rows.as_deref(), history, window, cx)
                }),
            )
            .size_full();
            list.child(if history {
                items
            } else {
                items.track_scroll(&self.playlist.scroll)
            })
        } else {
            list.child(self.empty_playlist(history, cx))
        };
        self.playback_panel_shell(p.playback_panel, window)
            .right(px(panel_edge(width)))
            .top(px(56. + slide))
            .bottom(panel_bottom(width) - px(slide))
            .w(px(PLAYLIST_WIDTH).min(width - px(20.)))
            .flex()
            .flex_col()
            .gap(px(space::S))
            .p(px(space::M))
            .child(self.playlist_header(cx))
            .when(history && !ui.history.is_empty(), |el| {
                el.child(self.history_search(cx))
            })
            .child(list)
            .children(self.playlist_footer(count, history, cx))
    }

    /// Which list is shown at the left, the way out at the right.
    fn playlist_header(&self, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let ui = &self.ui;
        let tab = |id, label, historical| {
            segment(id, ui.label(label), p, historical == self.show_history)
                .px(px(space::M))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.show_history = historical;
                    cx.notify();
                }))
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .child(
                segments(p)
                    .child(tab("queue-tab", "media.playlist", false))
                    .child(tab("recent-tab", "media.recent", true)),
            )
            .child(command(
                tooltip_keys(
                    icon_button("hide-playlist", "close", p, false),
                    ui.label("controls.hidePlaylist"),
                    ui.shortcut_hint("togglePlaylist"),
                    p,
                ),
                "togglePlaylist",
                Value::Null,
                true,
                cx,
            ))
    }

    /// Where the list stands, and the buttons that change it.
    fn playlist_footer(&self, count: usize, history: bool, cx: &Context<Self>) -> Option<Div> {
        let p = self.palette;
        let ui = &self.ui;
        if if history {
            ui.history.is_empty()
        } else {
            count == 0
        } {
            return None;
        }
        let place = match ui.queue_index.filter(|_| !history) {
            Some(index) => ui
                .label("media.playlistPlace")
                .replace("{index}", &(index + 1).to_string())
                .replace("{count}", &count.to_string()),
            None => count.to_string(),
        };
        let bar = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(space::XS))
            .pt(px(space::S))
            .map(|el| crate::player::style::rule_top(el, p))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .pl(px(space::M))
                    .text_size(px(text::SMALL))
                    .text_color(p.muted)
                    .child(place),
            );
        Some(if history {
            bar.child(command(
                quiet(
                    "clear-recent",
                    ui.label("settings.playback.clearHistory"),
                    p,
                ),
                "clearHistory",
                Value::Null,
                true,
                cx,
            ))
        } else {
            bar.child(self.add_button("appendFolder", false, cx))
                .child(self.add_button("appendFiles", false, cx))
        })
    }

    /// Files are added far more often than folders, so they get the weight.
    fn add_button(&self, intent: &'static str, main: bool, cx: &Context<Self>) -> Stateful<Div> {
        let p = self.palette;
        let ui = &self.ui;
        let (label, tip, glyph) = if intent == "appendFiles" {
            ("media.addFiles", "contextMenu.appendFiles", "folderAdd")
        } else {
            ("media.addFolder", "contextMenu.appendFolder", "folder")
        };
        let content = |color| {
            div()
                .flex()
                .items_center()
                .gap(px(space::S))
                .child(icon(glyph, color, crate::player::style::GLYPH_TEXT))
                .child(ui.label(label))
        };
        let button = if main {
            primary(intent, content(p.on_accent), p)
        } else if intent == "appendFiles" {
            secondary(intent, content(p.text), p)
        } else {
            quiet(intent, content(p.text), p)
        };
        command(
            tooltip(button, ui.label(tip), p),
            intent,
            Value::Null,
            !self.picker_open,
            cx,
        )
    }

    fn empty_playlist(&self, history: bool, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let ui = &self.ui;
        let searching = history && !ui.history.is_empty();
        let (glyph, title, hint) = if searching {
            ("search", "media.quickOpen.searchEmpty", None)
        } else if history {
            (
                "schedule",
                "media.emptyPlaylist",
                Some("media.emptyRecentHint"),
            )
        } else {
            ("list", "media.emptyQueue", Some("media.emptyQueueHint"))
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(space::S))
            .px(px(space::XL))
            .text_center()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(px(48.))
                    .mb(px(space::XS))
                    .rounded_full()
                    .bg(p.control)
                    .child(icon(glyph, p.muted, 24.)),
            )
            .child(
                div()
                    .text_size(px(text::ROW))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(ui.label(title)),
            )
            .children(hint.map(|hint| {
                div()
                    .text_size(px(text::BODY))
                    .text_color(p.muted)
                    .child(ui.label(hint))
            }))
            .when(!history, |el| {
                el.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .justify_center()
                        .gap(px(space::S))
                        .pt(px(space::S))
                        .child(self.add_button("appendFiles", true, cx))
                        .child(self.add_button("appendFolder", false, cx)),
                )
            })
    }

    fn playlist_rows(
        &mut self,
        range: std::ops::Range<usize>,
        rows: Option<&[usize]>,
        history: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<Stateful<Div>> {
        let items: Vec<Item> = range
            .filter_map(|at| {
                let index = rows.map_or(Some(at), |rows| rows.get(at).copied())?;
                self.playlist_item(index, history)
            })
            .collect();
        if !history {
            self.read_lengths(&items, cx);
        }
        items
            .into_iter()
            .map(|item| self.playlist_row(item, window, cx))
            .collect()
    }

    fn playlist_item(&self, index: usize, history: bool) -> Option<Item> {
        let ui = &self.ui;
        let path = self
            .controller
            .playlist_path(history, index)
            .map(ToOwned::to_owned);
        let ms = |seconds: f64| (seconds > 0.).then(|| (seconds * 1000.).round() as u64);
        let share = |position: f64, duration: f64| {
            (duration > 0.).then(|| (position / duration).clamp(0., 1.) as f32)
        };
        if history {
            let entry = ui.history.get(index)?;
            return Some(Item {
                index,
                history,
                name: entry.name.clone().into(),
                path,
                time: format!("{} / {}", time(entry.position), time(entry.duration)).into(),
                duration_ms: ms(entry.duration),
                now: false,
                share: share(entry.position, entry.duration).filter(|share| *share > 0.),
            });
        }
        let entry = ui.queue.get(index)?;
        let now = ui.queue_index == Some(index);
        let playing = now && ui.loaded;
        let duration_ms = if playing {
            ms(ui.duration)
        } else {
            path.as_ref()
                .and_then(|path| self.playlist.lengths.get(path).copied().flatten())
        };
        Some(Item {
            index,
            history,
            name: entry.name.clone().into(),
            path,
            time: duration_ms
                .map(|ms| time(ms as f64 / 1000.).into())
                .unwrap_or_default(),
            duration_ms,
            now,
            share: if playing {
                share(ui.position, ui.duration)
            } else {
                None
            },
        })
    }

    fn playlist_row(&self, item: Item, window: &Window, cx: &Context<Self>) -> Stateful<Div> {
        let p = self.palette;
        let ui = &self.ui;
        let Item {
            index,
            history,
            now,
            ..
        } = item;
        let id = if history { "history" } else { "playlist-item" };
        let group = SharedString::from(format!("{id}-{index}"));
        let focus = self
            .playlist
            .rows
            .borrow_mut()
            .entry((history, index))
            .or_insert_with(|| cx.focus_handle().tab_index(0).tab_stop(true))
            .clone();
        // The keyboard sees the same buttons as the pointer.
        let reached = window.last_input_was_keyboard() && focus.contains_focused(window, cx);
        let (stem, ending) = split_name(&item.name);
        let gutter = if now {
            playing_bars(ui.position, ui.playing && !cx.reduce_motion(), p)
        } else if history {
            div().flex_none().child(icon("schedule", p.faint, 16.))
        } else {
            div()
                .flex_none()
                .w(px(GUTTER))
                .text_center()
                .text_size(px(text::SMALL))
                .text_color(p.muted)
                .child((index + 1).to_string())
        };
        let title = div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .text_size(px(text::BODY))
            .when(now, |el| el.font_weight(FontWeight::SEMIBOLD))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_ellipsis_middle()
                    .child(stem.to_owned()),
            )
            .child(
                div()
                    .flex_none()
                    .text_color(p.faint)
                    .font_weight(FontWeight::NORMAL)
                    .child(ending.to_owned()),
            );
        let actions = item
            .path
            .clone()
            .map(|path| self.row_actions(&item, path, cx));
        let trailing = div()
            .relative()
            .flex_none()
            .w(px(if history { TRAILING_HISTORY } else { TRAILING }))
            .h_full()
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_end()
                    .text_size(px(text::SMALL))
                    .text_color(p.muted)
                    .when(actions.is_some(), |el| {
                        el.when(reached, |el| el.opacity(0.))
                            .group_hover(group.clone(), |el| el.opacity(0.))
                    })
                    .child(item.time.clone()),
            )
            .children(actions.map(|actions| {
                actions
                    .opacity(if reached { 1. } else { 0. })
                    .group_hover(group.clone(), |el| el.opacity(1.))
            }));
        let line = item
            .share
            .map(|share| played_line(share, if now { p.accent } else { p.faint }, p));
        let card = row((id, index), p, false)
            .track_focus(&focus)
            .group(group)
            .relative()
            .w_full()
            .h(px(ROW))
            .when(now, |el| el.bg(p.control))
            .child(gutter)
            .child(title)
            .child(trailing)
            .children(line);
        self.with_media_details(
            command(
                card,
                if history { "historyItem" } else { "queueItem" },
                json!(index),
                true,
                cx,
            ),
            MediaDetails {
                name: item.name,
                path: item.path,
                duration_ms: item.duration_ms,
                size: None,
            },
            cx,
        )
    }

    /// The buttons lie over the length, so nothing moves when they appear.
    fn row_actions(&self, item: &Item, path: PathBuf, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let ui = &self.ui;
        let key = |name: &str| {
            item_id(
                name,
                &format!("{}{}", if item.history { "h" } else { "q" }, item.index),
            )
        };
        let folder = path.clone();
        div()
            .absolute()
            .top_0()
            .bottom_0()
            .right_0()
            .flex()
            .items_center()
            .child(
                tooltip(
                    icon_button(key("row-info"), "info", p, false),
                    ui.label("media.quickOpen.properties"),
                    p,
                )
                .on_click(cx.listener(move |view, _, _, cx| {
                    cx.stop_propagation();
                    view.open_media_properties(path.clone(), cx);
                })),
            )
            .child(
                tooltip(
                    icon_button(key("row-folder"), "folder", p, false),
                    ui.label("media.quickOpen.revealDirectory"),
                    p,
                )
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.stop_propagation();
                    cx.reveal_path(&folder);
                })),
            )
    }

    /// Reads the lengths of the rows on screen, one file after the other.
    fn read_lengths(&mut self, items: &[Item], cx: &mut Context<Self>) {
        let list = &mut self.playlist;
        let seen: HashSet<&PathBuf> = list.wanted.iter().collect();
        let mut fresh: Vec<PathBuf> = items
            .iter()
            .filter(|item| item.duration_ms.is_none())
            .filter_map(|item| item.path.clone())
            .filter(|path| !list.lengths.contains_key(path) && !seen.contains(path))
            .collect();
        if fresh.is_empty() {
            return;
        }
        // The last one is read first, so the top of the screen comes first.
        fresh.reverse();
        list.wanted.extend(fresh);
        if list.reading.is_some() {
            return;
        }
        let cache = self.length_reader();
        self.playlist.reading = Some(cx.spawn(async move |view, cx| {
            while let Ok(Some(path)) = view.update(cx, |view, _| {
                let next = view.playlist.wanted.pop();
                if next.is_none() {
                    view.playlist.reading = None;
                }
                next
            }) {
                let read = cache.clone();
                let file = path.clone();
                let length = cx
                    .background_executor()
                    .spawn(async move { read.read(&file).await })
                    .await;
                let _ = view.update(cx, |view, cx| {
                    view.playlist.lengths.insert(path, length);
                    cx.notify();
                });
            }
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_real_ending_is_set_apart() {
        assert_eq!(
            split_name("Mountain sunrise.mkv"),
            ("Mountain sunrise", ".mkv")
        );
        assert_eq!(
            split_name("Show.S01E02.1080p.mp4"),
            ("Show.S01E02.1080p", ".mp4")
        );
        assert_eq!(split_name("Mr. Nobody"), ("Mr. Nobody", ""));
        assert_eq!(split_name(".hidden"), (".hidden", ""));
        assert_eq!(split_name("Film."), ("Film.", ""));
        assert_eq!(split_name("Übung.wmv"), ("Übung", ".wmv"));
    }
}
