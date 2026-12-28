//! Says where playback continued and offers to begin again.
use gpui::{Context, Div, MouseButton, Stateful, Window, div, prelude::*, px};
use serde_json::Value;

use super::PlayerView;
use crate::player::{
    panels::{panel_bottom, time},
    theme::icon,
    widgets::{command, icon_button, text_button, tooltip},
};

impl PlayerView {
    pub(super) fn resume_card(&self, window: &Window, cx: &Context<Self>) -> Option<Stateful<Div>> {
        let from = self.ui.resumed.filter(|_| self.ui.loaded)?;
        let p = self.palette;
        let text = self
            .ui
            .label("media.resumedFrom")
            .replace("{time}", &time(from));
        Some(
            div()
                .id("resume-card")
                .absolute()
                .left(px(24.))
                .bottom(panel_bottom(window.viewport_size().width))
                .max_w(window.viewport_size().width - px(48.))
                .flex()
                .items_center()
                .gap_2()
                .p_2()
                .pl_3()
                .rounded(px(12.))
                .border_1()
                .border_color(p.line)
                .bg(p.surface)
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(icon("restart", p.muted, 15.))
                .child(div().min_w_0().truncate().child(text))
                .child(command(
                    text_button("start-over", self.ui.label("status.playFromStart"), p, true),
                    "startOver",
                    Value::Null,
                    true,
                    cx,
                ))
                .child(command(
                    tooltip(
                        icon_button("dismiss-resume", "close", p, false).size(px(28.)),
                        self.ui.label("common.close"),
                        p,
                    ),
                    "dismissResume",
                    Value::Null,
                    true,
                    cx,
                )),
        )
    }
}
