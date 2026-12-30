mod adjust;
pub(super) mod playlist;

use gpui::{Context, Div, Pixels, SharedString, Window, div, prelude::*, px};
use gpui_ce_motion::Frame;
use serde_json::{Value, json};

use super::{
    controller::stepped_speed,
    player_view::{EditTarget, MediaDetails, PLAYLIST_WIDTH, PlayerView, panel_edge, track_name},
    theme::icon,
    ui_state::{ContextMenu, MediaPanel, MenuPosition, StreamDialog},
    widgets::{
        choice_row, command, heading, icon_button, item_id, primary, row, secondary, section_label,
        segment, segments, setting_line, step_value, tooltip,
    },
    window_layout::COMPACT_WIDTH,
};

/// From this width subtitles and sound stand side by side.
const TWO_COLUMNS: f32 = 600.;

/// The room the player bar needs, with a small gap above it.
pub(super) fn panel_bottom(width: Pixels) -> Pixels {
    px(if width < COMPACT_WIDTH { 90. } else { 104. })
}

fn menu_divider(p: super::theme::Palette) -> gpui::AnyElement {
    super::style::menu_divider(p).into_any_element()
}

impl PlayerView {
    pub(super) fn playback_panel_shell(&self, background: gpui::Rgba, window: &Window) -> Div {
        div()
            .absolute()
            .rounded(self.palette.round_panel())
            .border_1()
            .border_color(self.palette.rim())
            // GPUI paints the shadow under the entire fill. It would darken
            // translucent video overlays even at zero background opacity.
            .map(|panel| {
                if background.a >= 1. {
                    panel.bg(background).shadow(self.palette.elevation())
                } else {
                    super::widgets::chrome_fill(panel, background, window)
                }
            })
            .occlude()
    }

    pub(super) fn panels(
        &self,
        window: &Window,
        opacity: f32,
        slide: f32,
        section_motion: Frame,
        media_motion: Frame,
        cx: &Context<Self>,
    ) -> Div {
        let mut surface = div().absolute().inset_0().opacity(opacity);
        let (panel, playlist) = self.leaving;
        if playlist {
            surface = surface.child(self.playlist(window, slide, cx));
        }
        if let Some(panel) = panel {
            surface = surface.child(self.media_panel(panel, window, media_motion, cx));
        }
        if self.inline_settings()
            && let Some(section) = self.ui.settings.as_deref()
        {
            surface = surface.child(self.settings_dialog(section, section_motion, window, cx));
        }
        if let Some(stream) = self.ui.stream.as_ref() {
            surface = surface.child(self.stream_dialog(stream, window, cx));
        }
        surface
    }

    pub(super) fn context_menu(
        &self,
        menu: &ContextMenu,
        motion: Frame,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let palette = self.palette;
        let viewport = window.viewport_size();
        let extra = self.plugin_menu_rows(None, cx);
        let height = px((((menu.items.len() + extra.len()) as f32) * 32. + 30.).min(520.))
            .min((viewport.height - px(16.)).max(px(20.)));
        // Keep extension actions near the top, between the open and playback groups.
        let split = menu
            .items
            .iter()
            .take_while(|item| {
                super::menu::ITEMS
                    .iter()
                    .any(|def| def.group == 0 && def.action == item.id)
            })
            .count();
        let MenuPosition::Pointer { x, y } = menu.position;
        let x = px(x).max(px(8.)).min(viewport.width - px(258.));
        let y = px(y).max(px(8.)).min(viewport.height - height - px(8.));
        div()
            .absolute()
            .left(x)
            .top(y + px(motion.target().y_px()))
            .opacity(motion.target().alpha())
            .w(px(250.))
            .max_h(height)
            .rounded(palette.round_card())
            .border_1()
            .border_color(palette.rim())
            .bg(palette.menu)
            .p_1()
            .occlude()
            .child(
                div()
                    .id("context-menu")
                    .key_context(super::style::DIALOG)
                    .max_h(height - px(8.))
                    .overflow_y_scroll()
                    .children({
                        let mut rows = menu.items.iter().map(|item| {
                            if item.divider {
                                return menu_divider(palette);
                            }
                            let mut entry = row(item_id("context-item", &item.id), palette, false)
                                .gap_2()
                                .min_h(px(29.))
                                .text_size(px(13.));
                            if let Some(glyph) = item.icon.as_ref() {
                                entry = entry.child(icon(glyph.clone(), palette.text, 15.));
                            }
                            entry = entry.child(
                                div()
                                    .flex_1()
                                    .truncate()
                                    .child(item.label.clone().unwrap_or_default()),
                            );
                            if let Some(shortcut) = item.shortcut.as_ref() {
                                entry = entry.child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(palette.faint)
                                        .child(shortcut.clone()),
                                );
                            }
                            let enabled = !item.disabled
                                && (item.id != "fitWindowToVideo"
                                    || (!window.is_fullscreen() && !window.is_maximized()));
                            command(entry, "contextItem", json!(item.id), enabled, cx)
                                .into_any_element()
                        });
                        let mut entries = rows.by_ref().take(split).collect::<Vec<_>>();
                        if !extra.is_empty() {
                            if split > 0 {
                                entries.push(menu_divider(palette));
                            }
                            entries.extend(extra);
                            if split == 0 {
                                entries.push(menu_divider(palette));
                            }
                        }
                        entries.extend(rows);
                        entries
                    }),
            )
    }

    fn media_panel(
        &self,
        panel: MediaPanel,
        window: &Window,
        motion: Frame,
        cx: &Context<Self>,
    ) -> Div {
        let ui = &self.ui;
        let palette = self.palette;
        let viewport = window.viewport_size();
        let bottom = panel_bottom(viewport.width) - px(motion.target().y_px());
        let wide = viewport.width >= px(TWO_COLUMNS);
        let (title, kind, width, body) = match panel {
            MediaPanel::Speed => {
                let presets = segments(palette).w_full().flex_wrap().children(
                    ui.speeds.iter().enumerate().map(|(index, entry)| {
                        command(
                            segment(
                                ("speed-option", index),
                                entry.label.clone(),
                                palette,
                                (ui.speed - entry.value).abs() < 0.001,
                            )
                            .flex_1()
                            .min_w(px(42.))
                            .px(px(4.)),
                            "speed",
                            json!(entry.value),
                            true,
                            cx,
                        )
                    }),
                );
                let step = |id, text: SharedString, label, value: f64, enabled| {
                    command(
                        tooltip(segment(id, text, palette, false), ui.label(label), palette),
                        "speed",
                        json!(value),
                        enabled,
                        cx,
                    )
                };
                let slower = stepped_speed(ui.speed, -0.05);
                let faster = stepped_speed(ui.speed, 0.05);
                let fine = div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        segments(palette)
                            .child(step(
                                "speed-minus",
                                "−".into(),
                                "shortcuts.actions.speedDown",
                                slower,
                                slower < ui.speed,
                            ))
                            .child(step_value(ui.speed_label.clone(), 58., palette))
                            .child(step(
                                "speed-plus",
                                "+".into(),
                                "shortcuts.actions.speedUp",
                                faster,
                                faster > ui.speed,
                            )),
                    )
                    .child(step(
                        "speed-reset",
                        ui.label("common.reset"),
                        "shortcuts.actions.speedReset",
                        1.,
                        (ui.speed - 1.).abs() > 0.001,
                    ));
                let body = div().flex().flex_col().gap_3().child(presets).child(fine);
                ("media.speed", "toggleSpeed", 320., body)
            }
            MediaPanel::Loop => {
                let body = div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children(ui.loops.iter().map(|entry| {
                        command(
                            choice_row(
                                item_id("loop-option", &entry.mode),
                                palette,
                                ui.loop_mode == entry.mode,
                                div().child(entry.label.clone()).child(
                                    div()
                                        .text_color(palette.faint)
                                        .font_weight(gpui::FontWeight::NORMAL)
                                        .text_size(px(12.))
                                        .child(entry.description.clone()),
                                ),
                            )
                            .py_2(),
                            "loop",
                            json!(entry.mode),
                            true,
                            cx,
                        )
                    }));
                let body = body.child(self.section_controls(cx));
                ("media.loopMode", "toggleLoop", 360., body)
            }
            MediaPanel::Tracks => (
                "contextMenu.tracksSubtitles",
                "toggleTracks",
                if wide { 500. } else { 340. },
                self.track_options(wide, cx),
            ),
            MediaPanel::View => (
                "media.view.title",
                "toggleView",
                364.,
                self.view_options(cx),
            ),
            MediaPanel::Equalizer => (
                "sound.equalizer",
                "toggleEqualizer",
                600.,
                self.equalizer_options(cx),
            ),
            MediaPanel::Bookmarks => (
                "controls.bookmarks",
                "toggleBookmarks",
                364.,
                self.bookmark_options(cx),
            ),
        };
        let background = if matches!(panel, MediaPanel::Tracks) {
            self.track_panel_background()
        } else {
            palette.playback_panel
        };
        let width = px(width).min(viewport.width - px(2. * panel_edge(viewport.width)));
        self.playback_panel_shell(background, window)
            .left(self.menu_left(kind, width, window))
            .bottom(bottom)
            .opacity(motion.target().alpha())
            .w(width)
            .p_4()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .mb_3()
                    .child(heading(ui.label(title), palette))
                    .child(command(
                        tooltip(
                            icon_button("hide-media-panel", "close|windowClose", palette, false),
                            ui.label("common.close"),
                            palette,
                        ),
                        kind,
                        Value::Null,
                        true,
                        cx,
                    )),
            )
            .child(
                div()
                    .id("media-options")
                    .max_h(
                        px(match panel {
                            MediaPanel::Tracks => 580.,
                            MediaPanel::Speed => 306.,
                            _ => 460.,
                        })
                        // The heading of the panel and the title bar stay in view.
                        .min((viewport.height - bottom - px(130.)).max(px(72.))),
                    )
                    .overflow_y_scroll()
                    .child(body),
            )
    }

    fn track_options(&self, wide: bool, cx: &Context<Self>) -> Div {
        let palette = self.palette;
        let ui = &self.ui;
        let tracks = |kind: &'static str| ui.tracks.iter().filter(move |t| t.kind == kind);
        let choices = |kind: &'static str, title: &str| {
            let intent = if kind == "sub" { "subtitle" } else { kind };
            let off = (kind == "sub").then(|| {
                command(
                    choice_row(
                        "disable-subtitle",
                        palette,
                        !tracks(kind).any(|track| track.selected),
                        ui.label("media.closeSubtitles"),
                    ),
                    "track",
                    json!(["subtitle", null]),
                    ui.loaded,
                    cx,
                )
            });
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .when(wide, |list| list.flex_1())
                .gap(px(2.))
                .child(section_label(ui.label(title), palette).mb_1())
                .children(off)
                .children(tracks(kind).map(|track| {
                    command(
                        choice_row(
                            (kind, track.id as usize),
                            palette,
                            track.selected,
                            div().truncate().child(track_name(track)),
                        ),
                        "track",
                        json!([intent, track.id]),
                        ui.loaded,
                        cx,
                    )
                }))
        };
        let load = command(
            row("addSubtitle", palette, false)
                .min_h(px(32.))
                .px_2()
                .rounded(palette.round())
                .text_size(px(14.))
                .text_color(palette.muted)
                .child(icon("folderAdd", palette.muted, 16.))
                .child(ui.label("media.loadExternalSubtitle")),
            "addSubtitle",
            Value::Null,
            ui.loaded && !self.picker_open,
            cx,
        );
        let lists = div()
            .flex()
            .gap_4()
            .when(!wide, |lists| lists.flex_col())
            .child(choices("sub", "media.subtitles").child(load))
            .child(
                choices("audio", "media.audioTracks")
                    // One picture is the normal case and needs no choice.
                    .when(tracks("video").count() > 1, |list| {
                        list.child(choices("video", "media.videoTracks").flex_none().mt_3())
                    }),
            );
        let layout = segments(palette).children(
            [
                ("media.videoFit", "media.videoFitDescription", false),
                ("media.videoFill", "media.videoFillDescription", true),
            ]
            .map(|(label, description, fill)| {
                command(
                    tooltip(
                        segment(label, ui.label(label), palette, ui.video_fill == fill),
                        ui.label(description),
                        palette,
                    ),
                    "videoFill",
                    json!(fill),
                    true,
                    cx,
                )
            }),
        );
        div()
            .flex()
            .flex_col()
            .gap_3()
            .children(self.track_plugin_controls(cx))
            .child(lists)
            .child(super::style::hairline(palette))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .children(self.subtitle_look(cx))
                    .child(self.delay_controls(true, cx))
                    .child(self.delay_controls(false, cx))
                    .child(setting_line(ui.label("media.videoLayout"), layout)),
            )
    }

    fn stream_dialog(&self, stream: &StreamDialog, window: &Window, cx: &Context<Self>) -> Div {
        let palette = self.palette;
        let ui = &self.ui;
        div()
            .absolute()
            .inset_0()
            .bg(palette.overlay)
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .key_context(super::style::DIALOG)
                    .w(px(540.).min(window.viewport_size().width - px(24.)))
                    .max_h(px(450.))
                    .rounded(palette.round_panel())
                    .bg(palette.surface)
                    .border_1()
                    .border_color(palette.rim())
                    .p_5()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .occlude()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(heading(ui.label("streamDialog.title"), palette))
                            .child(command(
                                tooltip(
                                    icon_button("closeNetworkStream", "close", palette, false),
                                    ui.label("common.close"),
                                    palette,
                                ),
                                "closeNetworkStream",
                                Value::Null,
                                true,
                                cx,
                            )),
                    )
                    .child(
                        div()
                            .text_color(palette.muted)
                            .child(ui.label("streamDialog.subtitle")),
                    )
                    .child(self.player_field(EditTarget::Stream, window, cx))
                    .when(stream.error.is_some(), |el| {
                        el.child(
                            div()
                                .text_color(palette.danger)
                                .child(ui.label("streamDialog.invalid")),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap_2()
                            .child(command(
                                secondary("cancel-stream", ui.label("common.cancel"), palette),
                                "closeNetworkStream",
                                Value::Null,
                                true,
                                cx,
                            ))
                            .child(
                                primary("submit-stream", ui.label("streamDialog.open"), palette)
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.commit_field(EditTarget::Stream, window, cx);
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(heading(ui.label("streamDialog.recent"), palette))
                            .child(command(
                                secondary(
                                    "clear-network-history",
                                    ui.label("streamDialog.clearHistory"),
                                    palette,
                                ),
                                "clearNetworkHistory",
                                Value::Null,
                                !stream.history.is_empty(),
                                cx,
                            )),
                    )
                    .child(
                        div()
                            .id("stream-history")
                            .max_h(px(120.))
                            .overflow_y_scroll()
                            .children(stream.history.iter().enumerate().map(|(index, item)| {
                                command(
                                    row(("stream-history-row", index), palette, false)
                                        .child(div().truncate().child(item.name.clone())),
                                    "streamHistoryItem",
                                    json!(index),
                                    true,
                                    cx,
                                )
                            }))
                            .when(stream.history.is_empty(), |el| {
                                el.child(
                                    div()
                                        .text_color(palette.faint)
                                        .child(ui.label("streamDialog.emptyHistory")),
                                )
                            }),
                    ),
            )
    }
}

pub(super) fn time(seconds: f64) -> String {
    let secs = seconds.max(0.) as u64;
    let (hours, minutes, secs) = (secs / 3600, secs / 60 % 60, secs % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{secs:02}")
    } else {
        format!("{minutes}:{secs:02}")
    }
}

/// Loop ends are often less than a second apart.
pub(super) fn exact_time(seconds: f64) -> String {
    let tenths = (seconds.max(0.) * 10.).round();
    format!("{}.{}", time((tenths / 10.).floor()), tenths as u64 % 10)
}
