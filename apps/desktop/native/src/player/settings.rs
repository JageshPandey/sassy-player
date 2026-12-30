mod entries;
pub(super) mod layout_editor;
mod navigation;
mod rows;
mod shell;
pub(super) mod shortcuts;
mod sound;
mod storage;
pub(super) use navigation::{PreferencesView, Section, WindowPreferences};
mod ai;
#[cfg(windows)]
mod explorer;
#[cfg(windows)]
mod picture;
pub(super) mod themes;

use gpui::{
    Context, Div, FontWeight, MouseButton, SharedString, Stateful, Window, div, prelude::*, px,
};
use gpui_ce_motion::Frame;
use serde_json::{Value, json};

#[cfg(windows)]
pub(super) use explorer::ExplorerPreview;
#[cfg(windows)]
pub(super) const ASSOCIATIONS: &str = "associations";

use super::{
    interaction::{Gesture, HIDE_DELAYS},
    player_view::{EditTarget, PlayerView},
    theme::{Palette, icon, parse},
    toolbar::NativePlaybackControl,
    widgets::{
        action_button, card, chip, command, disabled, heading, icon_button, item_id, page_header,
        primary, row, row_group, secondary, section_label, slider, tooltip,
    },
};

pub(super) struct SearchJump {
    handle: gpui::ScrollHandle,
    anchor: gpui::ScrollAnchor,
    key: String,
}

impl PlayerView {
    fn display_label(&self, key: &str) -> gpui::AnyElement {
        self.language_reveal
            .display(self.ui.label(key), self.palette.accent)
    }

    pub(in crate::player) fn search_anchor(&self, key: &str) -> Option<gpui::ScrollAnchor> {
        self.search_jump
            .as_ref()
            .filter(|jump| jump.key == key)
            .map(|jump| jump.anchor.clone())
    }
    fn setting_links(&self, cx: &Context<Self>) -> Vec<Stateful<Div>> {
        use super::locale::label;
        let query = &self.settings_search.query;
        let mut results = Vec::new();
        let mut add = |section: &'static str, key: &str, title: String, extra: &str| {
            let nav = format!("settings.nav.{section}");
            let text = format!(
                "{} {} {} {} {}",
                title,
                extra,
                self.ui.label(&nav),
                label("en-US", key),
                label("en-US", &nav)
            );
            if !query.matches(&text) {
                return;
            }
            let target = key.to_string();
            let id = item_id(&format!("find-{section}"), key);
            results.push(
                row(id, self.palette, false)
                    .px_0()
                    .min_h(px(44.))
                    .gap_2()
                    .child(div().flex_1().min_w_0().child(title))
                    .child(
                        div()
                            .text_color(self.palette.muted)
                            .text_size(px(12.))
                            .child(self.ui.label(&nav)),
                    )
                    .child(icon("chevronRight", self.palette.muted, 13.))
                    .on_click(cx.listener(move |v, _, window, cx| {
                        v.visit_setting(section, &target, window, cx)
                    })),
            );
        };
        for (section, keys) in [
            ("appearance", &["freePick"][..]),
            ("toolbar", &["native", "plugins"]),
            ("menu", &["description", "plugins"]),
            (
                "about",
                &["version", "license", "developer", "checkForUpdates"],
            ),
        ] {
            for name in keys {
                let key = format!("settings.{section}.{name}");
                let desc = format!("{key}Description");
                let extra = label("en-US", &desc);
                add(section, &key, self.ui.label(&key).to_string(), extra);
            }
        }
        #[cfg(windows)]
        for (name, alias, keywords) in [
            (
                "defaultPlayerTitle",
                "defaultApps",
                "Windows default apps file type open with",
            ),
            ("verbTitle", "verbLabel", "context menu explorer"),
            ("title", "register", "Windows thumbnails"),
        ] {
            let key = format!("settings.shellPreview.{name}");
            let alias = format!("settings.shellPreview.{alias}");
            add(
                ASSOCIATIONS,
                &key,
                self.ui.label(&key).to_string(),
                &format!("{keywords} {}", label("en-US", &alias)),
            );
        }
        for (section, extra) in [
            (
                "ai",
                "MCP Skill Codex Claude Code OpenCode Pi install assistants",
            ),
            ("automation", "schedule timer sleep playlist workflow"),
        ] {
            let key = format!("settings.{section}.title");
            add(section, &key, self.ui.label(&key).to_string(), extra);
        }
        for key in ["center.installed", "center.discover", "center.updates"] {
            if key == "center.discover" && !self.has_plugin_store() {
                continue;
            }
            add(
                "plugins",
                key,
                self.ui.label(key).to_string(),
                "marketplace",
            );
        }
        for item in super::menu::ITEMS {
            if item.action == "openSettings" {
                continue;
            }
            let key = format!("contextMenu.{}", item.label);
            add(
                "menu",
                &key,
                format!(
                    "{} · {}",
                    self.ui.label("settings.nav.menu"),
                    self.ui.label(&key)
                ),
                item.action,
            );
        }
        for control in NativePlaybackControl::ALL {
            let key = control.label();
            add(
                "toolbar",
                key,
                self.ui.label(key).to_string(),
                control.action(),
            );
        }
        for (section, key) in [
            ("storage", "settings.playback.clearHistory"),
            ("storage", "preferences.cache"),
            ("appearance", "design.designer"),
        ] {
            add(section, key, self.ui.label(key).to_string(), "");
        }
        for manifest in self.installed_manifests() {
            let key = format!("installed:{}", manifest.id);
            let name = manifest
                .name
                .for_locale(super::locale::resolve_language(&self.ui.language));
            add(
                "plugins",
                &key,
                name.to_owned(),
                &format!("{} {}", manifest.id, manifest.name.for_locale("en-US")),
            );
        }
        results
    }
    fn appearance(
        &self,
        entries: &[entries::Entry],
        narrow: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let ui = &self.ui;
        let palette = self.palette;
        let themes = self.theme_settings(cx);
        let two_columns = window.viewport_size().width >= px(1040.);
        // Open or closed, the chip is only filled while an own colour is in use.
        let own_accent = ui
            .accent_override
            .as_ref()
            .is_some_and(|color| !ui.accents.contains(color));
        let accents = div()
            .flex()
            .items_center()
            .gap_1()
            .flex_wrap()
            .child(command(
                chip(
                    "theme-default",
                    self.display_label("settings.appearance.followTheme"),
                    palette,
                    ui.accent_override.is_none(),
                ),
                "accent",
                Value::Null,
                true,
                cx,
            ))
            .children(ui.accents.iter().enumerate().map(|(index, accent)| {
                let active = ui.accent_override.as_ref() == Some(accent);
                let label = ui
                    .label("settings.appearance.useAccent")
                    .replace("{color}", accent);
                command(
                    tooltip(
                        div()
                            .id(("accent", index))
                            .size(px(32.))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .border_2()
                            .border_color(if active {
                                palette.text
                            } else {
                                gpui::transparent_black().into()
                            })
                            .hover(|el| el.border_color(palette.faint))
                            .child(
                                div()
                                    .size(px(22.))
                                    .rounded_full()
                                    .bg(parse(accent).unwrap_or(palette.accent)),
                            ),
                        label,
                        palette,
                    ),
                    "accent",
                    json!(accent),
                    true,
                    cx,
                )
            }));
        div()
            .flex()
            .flex_col()
            .gap_6()
            .child(
                page_header(self.display_label("settings.appearance.title"), palette).child(
                    self.setting_button(
                        "appearance-reset",
                        "common.reset",
                        "resetAppearance",
                        Value::Null,
                        true,
                        cx,
                    ),
                ),
            )
            .child(themes)
            .child(
                div()
                    .flex()
                    .gap_6()
                    .when(!two_columns, |d| d.flex_col())
                    .child(
                        card(palette)
                            .min_w_0()
                            .when(two_columns, |d| d.flex_1())
                            .id("find-accent")
                            .anchor_scroll(
                                self.search_anchor("settings.appearance.accent")
                                    .or_else(|| self.search_anchor("settings.appearance.freePick")),
                            )
                            .child(heading(
                                self.display_label("settings.appearance.accent"),
                                palette,
                            ))
                            .child(
                                accents.child(
                                    chip(
                                        "show-color-picker",
                                        ui.label("settings.appearance.custom"),
                                        palette,
                                        own_accent,
                                    )
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .size(px(14.))
                                            .rounded_full()
                                            .bg(palette.accent)
                                            .border_1()
                                            .border_color(palette.rim()),
                                    )
                                    .child(icon(
                                        if self.accent_expanded {
                                            "chevronDown"
                                        } else {
                                            "chevronRight"
                                        },
                                        if own_accent {
                                            palette.on_chosen()
                                        } else {
                                            palette.muted
                                        },
                                        13.,
                                    ))
                                    .cursor_pointer()
                                    .on_click(cx.listener(
                                        |view, _, window, cx| {
                                            view.accent_expanded = !view.accent_expanded;
                                            if !view.accent_expanded {
                                                window.blur(cx);
                                            }
                                            cx.notify();
                                        },
                                    )),
                                ),
                            )
                            .when(self.accent_expanded, |section| {
                                section.child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap_2()
                                        .w_full()
                                        .max_w(px(400.))
                                        .pt_2()
                                        .child(Self::color_picker(
                                            "custom-accent",
                                            palette.accent,
                                            false,
                                            true,
                                            palette,
                                            cx,
                                            |player, color, done, cx| {
                                                if done {
                                                    player.send(
                                                        "accent",
                                                        json!(super::theme::picker::hex(
                                                            color, false
                                                        )),
                                                        cx,
                                                    );
                                                } else {
                                                    player.palette.try_accent(color);
                                                    player.page_palette.try_accent(color);
                                                }
                                            },
                                        ))
                                        .child(
                                            div()
                                                .flex()
                                                .gap_2()
                                                .items_center()
                                                .child(self.player_field(
                                                    EditTarget::Accent,
                                                    window,
                                                    cx,
                                                ))
                                                .child(
                                                    secondary(
                                                        "apply-accent",
                                                        self.display_label("common.choose"),
                                                        palette,
                                                    )
                                                    .cursor_pointer()
                                                    .on_click(cx.listener(|view, _, window, cx| {
                                                        view.commit_field(
                                                            EditTarget::Accent,
                                                            window,
                                                            cx,
                                                        );
                                                    })),
                                                ),
                                        )
                                        .when(self.invalid_accent(cx), |el| {
                                            el.child(
                                                div()
                                                    .text_size(px(12.))
                                                    .text_color(palette.danger)
                                                    .child(self.display_label(
                                                        "settings.appearance.invalidAccent",
                                                    )),
                                            )
                                        }),
                                )
                            }),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .when(two_columns, |d| d.flex_1())
                            .id("find-chrome")
                            .child(row_group(
                                entries
                                    .iter()
                                    .filter(|r| {
                                        r.section == Section::Appearance
                                            && (matches!(r.kind, entries::Kind::Slider { .. })
                                                || r.target == entries::Target::Native("sync"))
                                    })
                                    .map(|r| {
                                        self.preference_row(r, narrow || two_columns, cx)
                                            .into_any_element()
                                    })
                                    .collect(),
                                palette,
                            )),
                    ),
            )
    }

    fn about(&self, updates: Option<&entries::Entry>, narrow: bool, cx: &Context<Self>) -> Div {
        let ui = &self.ui;
        let palette = self.palette;
        let mut body = div()
            .flex()
            .flex_col()
            .gap_6()
            .child(page_header(
                self.display_label("settings.about.title"),
                palette,
            ))
            .child(
                card(palette)
                    .flex_row()
                    .items_center()
                    .gap_4()
                    .child(super::theme::about_logo(palette.brand, 68.))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(heading(
                                ui.version.as_ref().map_or_else(
                                    || "Sassy Player".into(),
                                    |version| version.name.clone(),
                                ),
                                palette,
                            ))
                            .child(
                                div()
                                    .text_color(palette.muted)
                                    .child(ui.label("settings.about.description")),
                            ),
                    ),
            );
        if let Some(version) = ui.version.as_ref() {
            body = body
                .child(row_group(
                    [
                        ("version", version.version.to_string()),
                        ("license", version.license.to_string()),
                        ("developer", version.developer.to_string()),
                    ]
                    .map(|(key, value)| {
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .px_4()
                            .min_h(px(56.))
                            .child(
                                div()
                                    .flex_1()
                                    .child(ui.label(&format!("settings.about.{key}"))),
                            )
                            .child(div().text_color(palette.muted).child(value))
                            .into_any_element()
                    })
                    .into(),
                    palette,
                ))
                .child(self.release_settings(cx))
                .children(updates.map(|entry| {
                    row_group(
                        vec![self.preference_row(entry, narrow, cx).into_any_element()],
                        palette,
                    )
                }))
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(palette.muted)
                        .child(ui.label("settings.about.autoUpdateDescription")),
                );
        }
        body
    }

    fn release_settings(&self, cx: &Context<Self>) -> Stateful<Div> {
        use super::updates::UpdateStatus;

        let ui = &self.ui;
        let status = &self.update_status;
        let checking = matches!(status, UpdateStatus::Checking);
        let message = match status {
            UpdateStatus::Idle => ui.label("settings.about.updateIdle"),
            UpdateStatus::Checking => ui.label("settings.about.checkingUpdates"),
            UpdateStatus::Current => ui.label("settings.about.upToDate"),
            UpdateStatus::Available(update, None) => {
                let title = ui
                    .label("settings.about.updateAvailable")
                    .replace("{version}", &update.version);
                let size = update.size_bytes() as f64 / 1048576.;
                if update.is_lightweight() {
                    format!(
                        "{title} · {} · {size:.1} MiB",
                        ui.label("settings.about.lite")
                    )
                    .into()
                } else {
                    format!("{title} · {size:.1} MiB").into()
                }
            }
            UpdateStatus::Available(_, Some(error)) => ui
                .label("settings.about.updateDownloadFailed")
                .replace("{message}", error)
                .into(),
            UpdateStatus::Downloading(progress) => ui.label(if progress.fraction() >= 1. {
                "settings.about.verifyingUpdate"
            } else {
                "settings.about.downloadingUpdate"
            }),
            UpdateStatus::Ready(version, _, None) => ui
                .label(if cfg!(unix) {
                    "settings.about.updateReadyNative"
                } else {
                    "settings.about.updateReady"
                })
                .replace("{version}", version)
                .into(),
            UpdateStatus::Ready(_, _, Some(error)) => ui
                .label("settings.about.updateInstallFailed")
                .replace("{message}", error)
                .into(),
            #[cfg(unix)]
            UpdateStatus::Installed(_) => ui.label("settings.about.updateInstalled"),
            #[cfg(target_os = "macos")]
            UpdateStatus::Opened(_) => ui.label("settings.about.updateInstallerOpened"),
            UpdateStatus::Installing => ui.label(if cfg!(target_os = "macos") {
                "settings.about.installingNativeUpdate"
            } else {
                "settings.about.installingUpdate"
            }),
            UpdateStatus::Failed(error) => ui
                .label("settings.about.updateCheckFailed")
                .replace("{message}", error)
                .into(),
        };
        card(self.palette)
            .id("find-update")
            .anchor_scroll(self.search_anchor("settings.about.checkForUpdates"))
            .child(heading(ui.label("settings.about.update"), self.palette))
            .child(div().text_color(self.palette.muted).child(message))
            .when_some(
                match status {
                    UpdateStatus::Downloading(progress) => Some(progress),
                    _ => None,
                },
                |card, progress| {
                    card.child(super::widgets::download_progress(progress, self.palette))
                },
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(self.setting_button(
                        "check-for-updates",
                        if checking {
                            "settings.about.checkingShort"
                        } else {
                            "settings.about.checkForUpdates"
                        },
                        "checkForUpdates",
                        Value::Null,
                        status.can_check(),
                        cx,
                    ))
                    .when(matches!(status, UpdateStatus::Available(..)), |row| {
                        row.child(self.setting_button(
                            "download-update",
                            "settings.about.downloadUpdate",
                            "downloadUpdate",
                            Value::Null,
                            true,
                            cx,
                        ))
                    })
                    .when(status.restart_path().is_some(), |row| {
                        row.child(self.setting_button(
                            "restart-update",
                            "settings.about.restartUpdate",
                            "restartUpdate",
                            Value::Null,
                            true,
                            cx,
                        ))
                    })
                    .when(matches!(status, UpdateStatus::Ready(..)), |row| {
                        row.child(self.setting_button(
                            "install-update",
                            if cfg!(target_os = "macos") {
                                "settings.about.openInstaller"
                            } else {
                                "settings.about.installUpdate"
                            },
                            "installUpdate",
                            Value::Null,
                            true,
                            cx,
                        ))
                    }),
            )
    }

    fn setting_button(
        &self,
        id: &'static str,
        label: &str,
        intent: &'static str,
        value: Value,
        enabled: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        command(
            secondary(id, self.display_label(label), self.palette),
            intent,
            value,
            enabled,
            cx,
        )
    }
}
