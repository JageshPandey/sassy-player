//! The Sound page. The curve itself is edited beside the video.
use super::{entries::Entry, *};

impl PlayerView {
    pub(super) fn sound_settings<'a>(
        &self,
        narrow: bool,
        entries: impl Iterator<Item = &'a Entry>,
        cx: &Context<Self>,
    ) -> Div {
        let ui = &self.ui;
        let p = self.palette;
        let (passthrough, equalizer): (Vec<_>, Vec<_>) =
            entries.partition(|row| row.key == "sound.passthrough");
        let group = |rows: Vec<&Entry>| {
            row_group(
                rows.into_iter()
                    .map(|row| self.preference_row(row, narrow, cx).into_any_element())
                    .collect(),
                p,
            )
        };
        let note = |text: SharedString| {
            div()
                .px(px(4.))
                .text_size(px(13.))
                .text_color(p.muted)
                .child(text)
        };
        let open = text_button("open-equalizer", ui.label("sound.open"), p, true)
            .cursor_pointer()
            .tab_stop(true)
            .on_click(cx.listener(|v, _, _, cx| {
                v.send("closeSettings", Value::Null, cx);
                v.send("openEqualizer", Value::Null, cx);
            }));
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(page_header(ui.label("settings.nav.sound"), p).child(open))
            .child(group(equalizer))
            .child(note(ui.label("sound.settingsHint")))
            .child(div().mt_3().child(group(passthrough)))
            .child(note(ui.label("sound.passthroughHelp")))
            .when_some(ui.sound_format.clone(), |page, format| {
                page.child(note(
                    format!("{}  {format}", ui.label("sound.playing")).into(),
                ))
            })
    }
}
