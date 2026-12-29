//! Tells people, inside the player, that a new version is ready.
use super::super::{
    updates::UpdateStatus,
    widgets::{command, download_progress, heading, icon_button, text_button, tooltip},
};
use super::PlayerView;
use gpui::{
    Context, Div, InteractiveElement, MouseButton, ParentElement, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};
use serde_json::Value;

const WIDTH: f32 = 380.;
/// The notes of this version, so they can be read without a connection.
const NOTES: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../docs/releases/v",
    env!("CARGO_PKG_VERSION"),
    ".md"
));

impl PlayerView {
    pub(super) fn update_notice(
        &self,
        window: &Window,
        cx: &Context<Self>,
    ) -> Option<Stateful<Div>> {
        if self.update_notice_closed {
            return None;
        }
        let about = |key: &str| self.ui.label(&format!("settings.about.{key}"));
        let named = |key: &str, version: &str| -> SharedString {
            about(key).replace("{version}", version).into()
        };
        let news = self.update_news.as_ref();
        let mut lines = news
            .map(|update| update.news().to_vec())
            .unwrap_or_default();
        let (title, details): (SharedString, SharedString) = match &self.update_status {
            UpdateStatus::Available(update, error) => (
                named("noticeTitle", &update.version),
                match error {
                    Some(error) => about("updateDownloadFailed")
                        .replace("{message}", error)
                        .into(),
                    None => about("noticeDetails"),
                },
            ),
            UpdateStatus::Downloading(_) if !self.update_quiet => {
                (about("downloadingUpdate"), about("noticeDetails"))
            }
            UpdateStatus::Installing => (about("installingUpdate"), SharedString::default()),
            UpdateStatus::Ready(version, _, error) => (
                named("noticeReady", version),
                match error {
                    Some(error) => about("updateInstallFailed")
                        .replace("{message}", error)
                        .into(),
                    None if self.ui.auto_update => about("noticeOnClose"),
                    None => about("noticeDetails"),
                },
            ),
            // The first start of a new version says once what changed.
            _ if self.ui.updated => {
                lines = crate::updater::highlights(NOTES);
                (
                    named("noticeUpdated", env!("CARGO_PKG_VERSION")),
                    SharedString::default(),
                )
            }
            _ => return None,
        };
        let updated = !matches!(
            self.update_status,
            UpdateStatus::Available(..)
                | UpdateStatus::Downloading(_)
                | UpdateStatus::Installing
                | UpdateStatus::Ready(..)
        );
        if matches!(self.update_status, UpdateStatus::Installing) {
            lines.clear();
        }
        let p = self.palette;
        let button = |id, key: &str, intent, main: bool| {
            let button = if main {
                // A finished button already has a hover style, and a second
                // one is an error.
                div()
                    .id(id)
                    .flex_none()
                    .min_h(px(32.))
                    .px_3()
                    .py_1()
                    .flex()
                    .items_center()
                    .rounded(px(p.radius.min(9.)))
                    .bg(p.accent)
                    .text_size(px(13.))
                    .text_color(p.on_accent)
                    .hover(|style| style.opacity(0.88))
                    .active(|style| style.opacity(0.76))
                    .child(about(key))
            } else {
                text_button(id, about(key), p, false)
            };
            command(button, intent, Value::Null, true, cx)
        };
        Some(
            div()
                .id("update-notice")
                .absolute()
                .top(px(52.))
                .right_6()
                .w(px(WIDTH).min(window.viewport_size().width - px(48.)))
                .flex()
                .flex_col()
                .gap_3()
                .p_4()
                .rounded(px(12.))
                .border_1()
                .border_color(p.line)
                .bg(p.surface)
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().flex_1().min_w_0().child(heading(title, p)))
                        .child(command(
                            tooltip(
                                icon_button("close-update-notice", "close", p, false).size(px(28.)),
                                self.ui.label("common.close"),
                                p,
                            ),
                            "closeUpdateNotice",
                            Value::Null,
                            true,
                            cx,
                        )),
                )
                .when(!lines.is_empty(), |el| {
                    el.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.))
                            .children(lines.into_iter().map(|line| {
                                div()
                                    .flex()
                                    .gap(px(10.))
                                    .text_size(px(13.5))
                                    .line_height(px(19.))
                                    .child(
                                        div()
                                            .flex_none()
                                            .mt(px(7.))
                                            .size(px(5.))
                                            .rounded_full()
                                            .bg(p.accent),
                                    )
                                    .child(div().flex_1().min_w_0().child(line))
                            })),
                    )
                })
                .when(!details.is_empty(), |el| {
                    el.child(div().text_sm().text_color(p.muted).child(details))
                })
                .map(|el| match &self.update_status {
                    UpdateStatus::Downloading(progress) => el.child(download_progress(progress, p)),
                    UpdateStatus::Available(..) => el.child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .child(button(
                                "notice-update",
                                "downloadUpdate",
                                "downloadUpdate",
                                true,
                            ))
                            .child(button("notice-news", "whatsNew", "showUpdateNotes", false))
                            .child(button("notice-later", "later", "closeUpdateNotice", false)),
                    ),
                    UpdateStatus::Ready(..) => el.child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .child(button(
                                "notice-install",
                                "restartNow",
                                "installUpdate",
                                true,
                            ))
                            .child(button("notice-later", "later", "closeUpdateNotice", false)),
                    ),
                    _ if updated => el.child(
                        div()
                            .flex()
                            .gap_2()
                            .child(button("notice-done", "gotIt", "closeUpdateNotice", true))
                            .child(button(
                                "notice-news",
                                "allChanges",
                                "showUpdateNotes",
                                false,
                            )),
                    ),
                    _ => el,
                }),
        )
    }
}
