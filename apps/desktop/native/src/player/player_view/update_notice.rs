//! Tells people, inside the player, that a new version is ready.
use super::super::{
    updates::UpdateStatus,
    widgets::{command, download_progress, heading, icon_button, text_button, tooltip},
};
use super::PlayerView;
use gpui::{
    Context, Div, InteractiveElement, MouseButton, ParentElement, SharedString, Stateful, Styled,
    Window, div, prelude::FluentBuilder, px,
};
use serde_json::Value;

const WIDTH: f32 = 360.;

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
        let (title, details): (SharedString, SharedString) = match &self.update_status {
            UpdateStatus::Available(update, error) => (
                about("noticeTitle")
                    .replace("{version}", &update.version)
                    .into(),
                match error {
                    Some(error) => about("updateDownloadFailed")
                        .replace("{message}", error)
                        .into(),
                    None => about("noticeDetails"),
                },
            ),
            UpdateStatus::Downloading(_) => (about("downloadingUpdate"), about("noticeDetails")),
            UpdateStatus::Installing => (about("installingUpdate"), SharedString::default()),
            UpdateStatus::Ready(version, _, error) => (
                about("updateReady").replace("{version}", version).into(),
                error.as_ref().map_or_else(SharedString::default, |error| {
                    about("updateInstallFailed")
                        .replace("{message}", error)
                        .into()
                }),
            ),
            _ => return None,
        };
        let p = self.palette;
        let button = |id, key: &str, intent, main: bool| {
            let button = text_button(id, about(key), p, false).when(main, |el| {
                el.bg(p.accent)
                    .border_color(p.accent)
                    .text_color(p.on_accent)
                    .hover(|style| style.bg(p.accent).opacity(0.9))
            });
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
                    UpdateStatus::Ready(..) => el.child(div().flex().child(button(
                        "notice-install",
                        "installUpdate",
                        "installUpdate",
                        true,
                    ))),
                    _ => el,
                }),
        )
    }
}
