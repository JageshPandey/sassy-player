use super::*;
use crate::player::player_view::controls::Toggle;
use sassy_integration::{Harness, Status};

impl PlayerView {
    pub(super) fn ai_settings(&self, cx: &Context<Self>) -> Div {
        let ui = &self.ui;
        let palette = self.palette;
        let policy = &self.control.policy;
        let label = |key: &str| ui.label(&format!("settings.ai.{key}"));
        let line = || {
            div()
                .flex()
                .items_center()
                .flex_wrap()
                .gap_2()
                .px_4()
                .py_2()
                .min_h(px(52.))
        };
        let panel = div()
            .flex()
            .flex_col()
            .gap_5()
            .child(page_header(label("title"), palette))
            .child(
                card(palette)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(div().flex_1().child(label("access")))
                            .child(Toggle::new(
                                "ai:access",
                                label("access"),
                                policy.enabled,
                                palette,
                                cx,
                                |view, _, _, cx| view.send("aiControl", json!(["enable"]), cx),
                            )),
                    )
                    .child(div().text_color(palette.muted).child(label("notice")))
                    .when_some(self.control.message, |card, key| {
                        card.child(div().text_color(palette.accent).child(ui.label(key)))
                    }),
            );
        let mut clients = Vec::new();
        for (i, client) in Harness::ALL.iter().enumerate() {
            let status = self.control.status[i];
            let action = match status {
                Status::Missing => "install",
                Status::Installed => "update",
                _ => "repair",
            };
            let button = |key: &str, op: &str| {
                command(
                    text_button(item_id(key, client.name()), label(key), palette, false),
                    "aiControl",
                    json!([op, i]),
                    !self.control.syncing,
                    cx,
                )
            };
            clients.push(
                line()
                    .child(div().flex_1().child(client.name()))
                    .child(
                        div()
                            .text_color(palette.muted)
                            .child(label(&format!("{status:?}"))),
                    )
                    .when(status != Status::Conflict, |row| {
                        row.child(button(action, "install"))
                    })
                    .when(status == Status::Conflict, |row| {
                        row.child(button("recheck", "recheck")).child(
                            div()
                                .w_full()
                                .text_sm()
                                .text_color(palette.muted)
                                .child(label("conflictHint")),
                        )
                    })
                    .when(
                        !matches!(status, Status::Missing | Status::Conflict),
                        |row| row.child(button("remove", "remove")),
                    )
                    .into_any_element(),
            );
        }
        panel.child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(section_label(label("clients"), palette).px(px(4.)))
                .child(row_group(clients, palette))
                .child(
                    div()
                        .px(px(4.))
                        .text_size(px(13.))
                        .text_color(palette.muted)
                        .child(label("clientHint")),
                ),
        )
    }
}
