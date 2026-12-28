//! The list of named places in the current video.
use gpui::{Context, Div, Entity, KeyDownEvent, Window, div, prelude::*, px};
use serde_json::{Value, json};

use super::{
    PlayerView,
    quick_open::address::{AddressInput, input_field},
};
use crate::player::{
    panels::time,
    widgets::{command, icon_button, row, text_button, tooltip},
};

pub(super) struct Rename {
    index: usize,
    input: Entity<AddressInput>,
}

impl PlayerView {
    fn bookmark_name(&self, index: usize) -> String {
        match self.ui.bookmarks.get(index) {
            Some(item) if !item.name.is_empty() => item.name.clone(),
            _ => self
                .ui
                .label("media.bookmarks.unnamed")
                .replace("{number}", &(index + 1).to_string()),
        }
    }

    pub(super) fn add_bookmark(&mut self, cx: &mut Context<Self>) {
        if !self.ui.loaded {
            return;
        }
        let position = self.timeline().0;
        self.send("addBookmark", Value::Null, cx);
        let text = format!(
            "{} · {}",
            self.ui.label("media.bookmarks.added"),
            time(position)
        );
        self.show_indicator("bookmark", text.into(), cx);
    }

    fn rename_bookmark(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let input = AddressInput::inline(self.bookmark_name(index), cx);
        input.update(cx, |input, cx| input.focus(window, cx));
        self.bookmark_rename = Some(Rename { index, input });
        cx.notify();
    }

    fn finish_rename(&mut self, save: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = self.bookmark_rename.take() else {
            return;
        };
        let name = edit.input.read(cx).text().trim().to_owned();
        // An unchanged automatic name keeps counting with the list.
        if save && name != self.bookmark_name(edit.index) {
            self.send("renameBookmark", json!([edit.index, name]), cx);
        }
        self.focus.focus(window, cx);
        cx.notify();
    }

    /// Enter and Escape belong to the name while it is being edited.
    pub(super) fn bookmark_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(edit) = &self.bookmark_rename else {
            return false;
        };
        if !edit.input.read(cx).is_focused(window) {
            return false;
        }
        match event.keystroke.key.as_str() {
            "enter" => self.finish_rename(true, window, cx),
            "escape" => self.finish_rename(false, window, cx),
            _ => return false,
        }
        true
    }

    pub(in crate::player) fn bookmark_options(&self, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let ui = &self.ui;
        let rows = ui.bookmarks.iter().enumerate().map(|(index, item)| {
            let stamp = div()
                .flex_none()
                .min_w(px(46.))
                .font_family("Consolas")
                .text_size(px(12.5))
                .text_color(p.accent)
                .child(time(item.position));
            let line = div().flex().items_center().gap_1().w_full();
            if let Some(edit) = self
                .bookmark_rename
                .as_ref()
                .filter(|edit| edit.index == index)
            {
                return line
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap_2()
                            .pl_3()
                            .child(stamp)
                            .child(
                                div()
                                    .flex()
                                    .flex_1()
                                    .min_w_0()
                                    .h(px(32.))
                                    .rounded(px(p.radius))
                                    .border_1()
                                    .border_color(p.accent)
                                    .bg(p.input)
                                    .child(input_field(&edit.input, None, p, cx)),
                            ),
                    )
                    .child(
                        icon_button(("save-bookmark", index), "check", p, true)
                            .size(px(30.))
                            .cursor_pointer()
                            .on_click(cx.listener(|view, _, window, cx| {
                                view.finish_rename(true, window, cx);
                            })),
                    );
            }
            line.child(command(
                row(("bookmark", index), p, false)
                    .flex_1()
                    .child(stamp)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(self.bookmark_name(index)),
                    ),
                "openBookmark",
                json!(index),
                true,
                cx,
            ))
            .child(
                tooltip(
                    icon_button(("rename-bookmark", index), "edit", p, false).size(px(30.)),
                    ui.label("media.bookmarks.rename"),
                    p,
                )
                .cursor_pointer()
                .on_click(cx.listener(move |view, _, window, cx| {
                    view.rename_bookmark(index, window, cx);
                })),
            )
            .child(command(
                tooltip(
                    icon_button(("delete-bookmark", index), "close", p, false).size(px(30.)),
                    ui.label("media.bookmarks.delete"),
                    p,
                ),
                "deleteBookmark",
                json!(index),
                true,
                cx,
            ))
        });
        let list = div().flex().flex_col().gap_1().children(rows);
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(if ui.bookmarks.is_empty() {
                div()
                    .py_1()
                    .text_color(p.muted)
                    .child(ui.label("media.bookmarks.empty"))
            } else {
                list
            })
            .child(
                text_button("add-bookmark", ui.label("media.bookmarks.add"), p, false)
                    .when(ui.loaded, |el| {
                        el.cursor_pointer()
                            .on_click(cx.listener(|view, _, _, cx| view.add_bookmark(cx)))
                    })
                    .when(!ui.loaded, crate::player::widgets::disabled),
            )
    }
}
