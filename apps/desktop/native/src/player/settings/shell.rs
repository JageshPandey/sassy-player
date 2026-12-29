use super::{entries::Entry, *};
use gpui::{KeyDownEvent, WindowControlArea};

/// The height Windows uses for a title bar that holds a search field.
const HEADER: f32 = 48.;
/// Rows get hard to read across when they are wider than this.
const PAGE: f32 = 920.;

struct Columns {
    nav: gpui::Pixels,
    padding: gpui::Pixels,
    rail: bool,
    compact: bool,
}

impl PlayerView {
    fn switch_filter(&mut self, cx: &mut Context<Self>) {
        self.reset_confirmation();
        self.preferences.modified = !self.preferences.modified;
        self.preferences.dirty.set(true);
        self.search_jump = None;
        if self.ui.recording_shortcut.is_some() {
            self.send("recordShortcut", Value::Null, cx);
        }
        cx.notify();
    }
    fn settings_header(
        &self,
        count: usize,
        columns: &Columns,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let ui = &self.ui;
        let p = self.palette;
        let compact = columns.compact;
        let active = self.preferences.modified;
        let label = ui.label("preferences.modified");
        let toggle = tooltip(
            text_button_content(
                "changed-only",
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(icon("filter", if active { p.accent } else { p.muted }, 15.))
                    .when(!compact, |d| d.child(label.clone()))
                    .when(count > 0, |d| {
                        d.child(
                            div()
                                .min_w(px(18.))
                                .px_1()
                                .line_height(px(18.))
                                .text_center()
                                .rounded_full()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(11.))
                                .bg(if active { p.accent } else { p.hover })
                                .text_color(if active { p.on_accent } else { p.text })
                                .child(count.to_string()),
                        )
                    }),
                p,
                active,
            )
            .aria_label(label.clone())
            .h(px(32.))
            .tab_stop(true)
            .focus_visible(move |s| s.border_color(p.focus)),
            label,
            p,
        )
        .cursor_pointer()
        .on_key_down(cx.listener(|v, e: &KeyDownEvent, _, cx| {
            if matches!(e.keystroke.key.as_str(), "space" | "enter") {
                cx.stop_propagation();
                v.switch_filter(cx);
            }
        }))
        .on_click(cx.listener(|v, _, _, cx| v.switch_filter(cx)));
        let title = self.header_drag(
            div()
                .flex()
                .flex_none()
                .items_center()
                .w(columns.nav)
                .h_full()
                .gap(px(10.))
                .map(|d| {
                    if columns.rail {
                        d.justify_center()
                    } else {
                        d.pl(px(22.))
                    }
                })
                .child(crate::player::theme::logo(p.brand, 20.))
                .when(!columns.rail, |d| {
                    d.child(
                        div()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(14.))
                            .child(self.display_label("settings.title")),
                    )
                }),
        );
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(HEADER))
            .border_b_1()
            .border_color(p.line)
            .bg(p.strong)
            .child(title)
            .child(
                div()
                    .flex()
                    .min_w_0()
                    .pl(columns.padding)
                    .w(px(if compact { 240. } else { 340. }))
                    .child(self.search_box(false, cx)),
            )
            .child(self.header_drag(div().flex_1().min_w(px(12.)).h_full()))
            .child(toggle)
            .when(!self.inline_settings(), |d| {
                d.child(div().flex_none().w(px(10.)))
                    .child(self.settings_caption(window))
            })
            .when(self.inline_settings(), |d| {
                d.px_2().child(command(
                    tooltip(
                        icon_button("closeSettings", "close|windowClose", p, false).ml_1(),
                        ui.label("common.close"),
                        p,
                    ),
                    "closeSettings",
                    Value::Null,
                    true,
                    cx,
                ))
            })
    }

    /// Empty parts of the header move the window.
    fn header_drag(&self, area: Div) -> Div {
        if self.inline_settings() {
            return area;
        }
        let drag = area.window_control_area(WindowControlArea::Drag);
        #[cfg(unix)]
        let drag = drag.on_mouse_down(MouseButton::Left, |e, w, _| {
            if e.click_count == 2 {
                w.zoom_window()
            } else {
                w.start_window_move()
            }
        });
        drag
    }

    fn nav_item(
        &self,
        section: Section,
        glyph: &'static str,
        active: bool,
        rail: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let palette = self.palette;
        let key = section.id();
        let label = self.ui.label(&format!("settings.nav.{key}"));
        // The symbol carries the accent, so the list stays calm.
        let button = row(key, palette, false)
            .flex_none()
            .min_h(px(34.))
            .gap(px(10.))
            .when(active, |d| {
                d.bg(palette.hover).font_weight(FontWeight::SEMIBOLD)
            })
            .aria_label(label.clone())
            .tab_stop(true)
            .rounded(px(8.))
            .focus_visible(move |s| s.bg(palette.pressed))
            .text_color(palette.text)
            .child(icon(
                glyph,
                if active {
                    palette.accent
                } else {
                    palette.muted
                },
                16.,
            ))
            .when(!rail, |d| {
                d.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(13.))
                        .line_height(px(17.))
                        .child(label.clone()),
                )
            })
            .when(rail, |d| tooltip(d.px_0().justify_center(), label, palette));
        let visit = move |v: &mut PlayerView, cx: &mut Context<PlayerView>| {
            v.preferences.modified = false;
            v.reset_confirmation();
            v.preferences.conflict = None;
            v.search_jump = None;
            v.send("settingsSection", json!(key), cx);
            v.preferences.dirty.set(true);
            cx.notify();
        };
        button
            .cursor_pointer()
            .on_click(cx.listener(move |v, _, _, cx| visit(v, cx)))
            .on_key_down(cx.listener(move |v, e: &KeyDownEvent, _, cx| {
                if matches!(e.keystroke.key.as_str(), "space" | "enter") {
                    cx.stop_propagation();
                    visit(v, cx);
                }
            }))
    }

    fn settings_nav(
        &self,
        current: &str,
        searching: bool,
        width: gpui::Pixels,
        rail: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let p = self.palette;
        let mut nav = div()
            .id("settings-navigation")
            .w(width)
            .flex_none()
            .overflow_y_scroll()
            .restrict_scroll_to_axis()
            .p(px(if rail { 7. } else { 10. }))
            .flex()
            .flex_col()
            .gap(px(2.))
            .bg(p.strong)
            .border_r_1()
            .border_color(p.line);
        let mut last = None;
        for &(section, glyph, group) in Section::ALL {
            if last != Some(group) {
                if rail && last.is_some() {
                    nav = nav.child(div().flex_none().h(px(1.)).bg(p.line).mx_1().my_1());
                }
                if !rail {
                    let label = self.ui.label(
                        [
                            "preferences.general",
                            "preferences.interaction",
                            "preferences.extensions",
                            "preferences.system",
                        ][group],
                    );
                    nav = nav.child(
                        div()
                            .flex_none()
                            .pt(px(if last.is_none() { 4. } else { 14. }))
                            .pb_1()
                            .px_3()
                            .text_size(px(11.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .line_height(px(15.))
                            .text_color(p.muted)
                            .child(label),
                    );
                }
                last = Some(group);
            }
            nav = nav.child(self.nav_item(
                section,
                glyph,
                !searching && section.id() == current,
                rail,
                cx,
            ));
        }
        nav
    }

    fn preferences_content(
        &self,
        section: &str,
        all: &[Entry],
        content_width: gpui::Pixels,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let narrow = content_width < px(490.);
        let modified = self.preferences.modified;
        let query = &self.settings_search.query;
        if modified || !query.is_empty() {
            let visible = all
                .iter()
                .filter(|entry| (!modified || entry.modified) && entry.matches(query, &self.ui))
                .collect::<Vec<_>>();
            let links = if modified {
                Vec::new()
            } else {
                self.setting_links(cx)
            };
            if visible.is_empty() && links.is_empty() {
                return div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_3()
                    .py_12()
                    .text_color(self.palette.muted)
                    .child(icon(
                        if modified { "check" } else { "search" },
                        self.palette.muted,
                        27.,
                    ))
                    .child(self.ui.label(if modified && query.is_empty() {
                        "preferences.clean"
                    } else {
                        "search.empty"
                    }))
                    .when(modified, |d| {
                        d.child(
                            text_button(
                                "show-all",
                                self.ui.label("preferences.allSettings"),
                                self.palette,
                                false,
                            )
                            .cursor_pointer()
                            .tab_stop(true)
                            .on_click(cx.listener(|v, _, w, cx| {
                                v.clear_search_focus(w, cx);
                                v.switch_filter(cx);
                            })),
                        )
                    });
            }
            return self.entries_for(visible, narrow, cx).children(links);
        }
        let page = Section::from_id(section);
        let on_page = || all.iter().filter(|r| r.section == page && r.on_page);
        let native = || on_page().filter(|r| r.owner.is_none());
        let extra = || on_page().filter(|r| r.owner.is_some());
        let ui = &self.ui;
        let p = self.palette;
        let content = match page {
            Section::Appearance => self.appearance(all, narrow, window, cx),
            Section::Playback => {
                use super::entries::Target;
                let is = |r: &&Entry, name| r.target == Target::Native(name);
                let own = |r: &&Entry| is(r, "incognito") || is(r, "rememberLayout");
                self.entries_for(native().filter(|r| !own(r)), narrow, cx)
                    .child(
                        card(p)
                            .mt_3()
                            .flex_row()
                            .items_center()
                            .py_2()
                            .min_h(px(52.))
                            .child(
                                div()
                                    .min_w_0()
                                    .flex_1()
                                    .child(ui.label("preferences.layout")),
                            )
                            .child(
                                text_button_content(
                                    "go-toolbar",
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .child(ui.label("layout.customize"))
                                        .child(icon("tracks", p.muted, 14.)),
                                    p,
                                    false,
                                )
                                .cursor_pointer()
                                .tab_stop(true)
                                .on_click(cx.listener(
                                    |v, _, w, cx| {
                                        v.visit_setting("toolbar", "settings.nav.toolbar", w, cx)
                                    },
                                )),
                            ),
                    )
                    .child(
                        self.entries_for(native().filter(|r| is(r, "rememberLayout")), narrow, cx)
                            .mt_6(),
                    )
                    .when(ui.layout.saved.is_some(), |page| {
                        page.child(div().mt_3().flex().child(self.setting_button(
                            "reset-layout",
                            "design.resetWindow",
                            "resetLayout",
                            Value::Null,
                            true,
                            cx,
                        )))
                    })
                    .child(
                        self.entries_for(native().filter(|r| is(r, "incognito")), narrow, cx)
                            .mt_6(),
                    )
            }
            Section::Sound => self.sound_settings(narrow, native(), cx),
            Section::Subtitles => div()
                .flex()
                .flex_col()
                .gap_3()
                .child(self.entries_for(native(), narrow, cx).mb_3())
                .when(extra().next().is_none(), |d| {
                    d.child(
                        div()
                            .text_size(px(13.))
                            .text_color(p.muted)
                            .child(ui.label("preferences.subtitleHelp")),
                    )
                })
                .child(self.entries_for(extra(), narrow, cx))
                .child(div().flex().flex_wrap().gap_2().child(self.setting_button(
                    "subtitle-plugins",
                    "preferences.manageSubtitles",
                    "openPlugins",
                    Value::Null,
                    true,
                    cx,
                ))),
            #[cfg(windows)]
            Section::Associations => div()
                .flex()
                .flex_col()
                .gap_5()
                .child(self.default_app_settings(cx))
                .child(self.play_verb_settings(cx))
                .child(self.explorer_settings(cx)),
            #[cfg(windows)]
            Section::Picture => self.picture_settings(all, narrow, cx),
            Section::Toolbar => self.layout_settings(false, content_width, cx),
            Section::Menu => self.layout_settings(true, content_width, cx),
            Section::Shortcuts => self.shortcut_settings(all, content_width, cx),
            Section::Plugins => self.plugin_settings(!narrow, cx),
            Section::Automation => self.plan_settings(cx),
            Section::Ai => self.ai_settings(cx),
            Section::Storage => self.storage_settings(cx),
            Section::About => self.about(native().next(), narrow, cx),
        };
        // The other pages carry buttons beside their title and draw it themselves.
        let untitled = matches!(page, Section::Playback | Section::Subtitles);
        #[cfg(windows)]
        let untitled = untitled || page == Section::Associations;
        let content = if untitled {
            div()
                .flex()
                .flex_col()
                .gap_5()
                .child(page_header(
                    ui.label(&format!("settings.nav.{}", page.id())),
                    p,
                ))
                .child(content)
        } else {
            content
        };
        if !matches!(page, Section::Plugins | Section::Subtitles) && extra().next().is_some() {
            content.child(self.entries_for(extra(), narrow, cx).mt_2())
        } else {
            content
        }
    }

    pub(in crate::player) fn settings_dialog(
        &self,
        section: &str,
        motion: Frame,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let palette = self.palette;
        let size = window.viewport_size();
        let inline = self.inline_settings();
        let entries = self.displayed_entries();
        #[cfg(windows)]
        if self.adjusting_picture() {
            let panel = super::picture::PicturePanel::fit(size);
            let content =
                self.preferences_content(section, &entries, panel.content_width(), window, cx);
            return self.picture_panel(panel, content, motion, cx);
        }
        let width = if inline {
            (size.width - px(24.)).min(px(1000.))
        } else {
            size.width
        };
        let rail = width < px(707.);
        let nav_width = px(if rail {
            54.
        } else if width < px(830.) {
            172.
        } else {
            212.
        });
        let padding = px(if rail { 12. } else { 28. });
        let content_width = (width - nav_width - padding * 2.).min(px(PAGE));
        let columns = Columns {
            nav: nav_width,
            padding,
            rail,
            compact: width < px(760.),
        };
        let count = entries.iter().filter(|e| e.modified).count();
        let searching = self.preferences.modified || !self.settings_search.query.is_empty();
        let content = self.preferences_content(section, &entries, content_width, window, cx);
        let pane = div().id(SharedString::from(format!(
            "settings-{section}-{searching}-{}",
            self.preferences.modified
        )));
        #[cfg(all(test, windows))]
        let pane = pane.track_scroll(&self.settings_scroll);
        let content = pane
            .when_some(
                self.search_jump.as_ref().filter(|_| !searching),
                |d, jump| d.track_scroll(&jump.handle),
            )
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_y_scroll()
            .restrict_scroll_to_axis()
            .px(padding)
            .pt_5()
            .pb_8()
            .child(
                content
                    .w_full()
                    .max_w(px(PAGE))
                    .mx_auto()
                    .relative()
                    .top(px(motion.target().y_px()))
                    .opacity(motion.target().alpha()),
            );
        #[cfg(windows)]
        let content = content.when(
            !searching && section == "plugins" && self.search_jump.is_none(),
            |d| d.track_scroll(&self.plugin_settings_scroll),
        );
        let shell = div()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(palette.surface)
            .when(inline, |d| {
                // Only an overlay has an outside-click handler to shield.
                // Consuming a caption press in a separate window prevents
                // Windows from starting a drag or arming its close button.
                d.occlude()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .w(width)
                    .h((size.height - px(24.)).min(px(696.)))
                    .rounded(px(14.))
                    .border_1()
                    .border_color(palette.line)
            })
            .when(!inline, |d| d.size_full())
            .child(self.settings_header(count, &columns, window, cx))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(self.settings_nav(section, searching, nav_width, rail, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .flex()
                            .flex_col()
                            .child(content)
                            .children(self.restore_notice(cx)),
                    ),
            );
        if inline {
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(palette.overlay)
                .occlude()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| this.send("closeSettings", Value::Null, cx)),
                )
                .child(shell)
        } else {
            shell
        }
    }
}
