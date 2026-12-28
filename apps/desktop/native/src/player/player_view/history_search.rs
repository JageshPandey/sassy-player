//! Filters the recent files in the playlist panel.
use gpui::{Context, Div, Entity, KeyDownEvent, Subscription, Window};
use serde_json::{Value, json};

use super::{PlayerView, quick_open::address::AddressInput, search_box::picker_search};
use crate::player::search::Query;

pub(super) struct HistorySearch {
    input: Entity<AddressInput>,
    _changed: Subscription,
    query: Query,
}

impl HistorySearch {
    pub(super) fn new(cx: &mut Context<PlayerView>) -> Self {
        let input = AddressInput::inline(String::new(), cx);
        let changed = cx.observe(&input, |view, input, cx| {
            if let Some(text) = input.read(cx).unmarked_text() {
                view.history_search.query = Query::new(text);
                cx.notify();
            }
        });
        Self {
            input,
            _changed: changed,
            query: Query::default(),
        }
    }
}

impl PlayerView {
    /// Positions in the history that match the search, newest first. The
    /// folder counts too, so a series is found by its directory.
    pub(in crate::player) fn history_rows(&self) -> Vec<usize> {
        let query = &self.history_search.query;
        self.ui
            .history
            .iter()
            .enumerate()
            .filter(|(index, entry)| {
                query.matches(&entry.name)
                    || self
                        .controller
                        .playlist_path(true, *index)
                        .is_some_and(|path| query.matches(&path.to_string_lossy()))
            })
            .map(|(index, _)| index)
            .collect()
    }

    pub(in crate::player) fn history_search(&self, cx: &Context<Self>) -> Div {
        picker_search(
            &self.history_search.input,
            self.ui.label("media.searchHistory"),
            self.palette,
            cx,
        )
    }

    pub(super) fn open_history_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_history = true;
        if !self.ui.playlist {
            self.send("togglePlaylist", Value::Null, cx);
        }
        self.history_search
            .input
            .update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    /// Enter plays the first match. Escape clears the search, then leaves it.
    pub(super) fn history_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.ui.playlist || !self.history_search.input.read(cx).is_focused(window) {
            return false;
        }
        match event.keystroke.key.as_str() {
            "enter" => {
                if let Some(&index) = self.history_rows().first() {
                    self.focus.focus(window, cx);
                    self.send("historyItem", json!(index), cx);
                }
            }
            "escape" if self.history_search.query.is_empty() => {
                self.focus.focus(window, cx);
                cx.notify();
            }
            "escape" => {
                self.history_search = HistorySearch::new(cx);
                self.history_search
                    .input
                    .update(cx, |input, cx| input.focus(window, cx));
                cx.notify();
            }
            _ => return false,
        }
        true
    }
}
