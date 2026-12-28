//! A UI thread owns the current window family. All untrusted decoding is done by
//! the background executor. Recolour only the alpha mask when a new tint is used.
use crate::player::{player_view::PlayerView, ui_state::UiState};
use gpui::{Context, RenderImage, Rgba, Window};
use image::{Frame, RgbaImage};
use sassy_plugin_runtime::theme::ThemeBundle;
use std::{cell::RefCell, collections::HashMap, sync::Arc};

#[derive(Default)]
struct Cache {
    originals: HashMap<String, (RgbaImage, bool)>,
    painted: HashMap<(String, u32), Arc<RenderImage>>,
}
thread_local! {static ICONS:RefCell<Cache>=RefCell::default();}

pub(in crate::player) fn paint(mut image: RgbaImage, tint: Option<Rgba>, bgra: bool) -> RgbaImage {
    for px in image.pixels_mut() {
        if let Some(c) = tint {
            px.0 = [
                (c.r * 255.).round() as u8,
                (c.g * 255.).round() as u8,
                (c.b * 255.).round() as u8,
                (c.a * px.0[3] as f32).round() as u8,
            ];
        }
        if bgra {
            px.0.swap(0, 2);
        }
    }
    image
}

pub(super) fn lookup(key: &str, color: Rgba) -> Option<Arc<RenderImage>> {
    ICONS.with_borrow_mut(|cache| {
        let (image, multi) = cache.originals.get(key)?;
        let tint = (!multi).then_some(color);
        let id = (key.to_owned(), tint.map_or(0, u32::from));
        if let Some(hit) = cache.painted.get(&id) {
            return Some(hit.clone());
        }
        // Animated colours must not grow the atlas without bound.
        if cache.painted.len() >= cache.originals.len() * 8 + 32 {
            return None;
        }
        let render = Arc::new(RenderImage::new([Frame::new(paint(
            image.clone(),
            tint,
            true,
        ))]));
        cache.painted.insert(id, render.clone());
        Some(render)
    })
}

/// The logo in any colour, with the same light and depth. Small ones have a
/// wider cut, so that the S stays visible.
fn own_icon(accent: Rgba, size: u32) -> Option<RgbaImage> {
    let shade = |towards: f32, by: f32| {
        super::picker::hex(
            Rgba {
                r: accent.r + (towards - accent.r) * by,
                g: accent.g + (towards - accent.g) * by,
                b: accent.b + (towards - accent.b) * by,
                a: 1.,
            },
            false,
        )
    };
    let mut drawing = if size < 64 {
        include_str!("../../../icons/sassy-icon-small.svg")
    } else {
        include_str!("../../../icons/sassy-icon.svg")
    }
    .to_owned();
    let own = shade(1., 0.);
    if own != "#FF2929" {
        drawing = drawing
            .replace("#FF6A5E", &shade(1., 0.3))
            .replace("#FF2929", &own)
            .replace("#CC0F1B", &shade(0., 0.22));
    }
    let mut bundle = ThemeBundle::default();
    bundle
        .theme
        .icons
        .insert("appIcon".into(), "logos/own.svg".into());
    bundle
        .assets
        .insert("logos/own.svg".into(), drawing.into_bytes().into());
    bundle.render("appIcon", size).ok()
}

#[derive(Default)]
pub(in crate::player) struct IconState {
    version: u64,
    task: Option<gpui::Task<()>>,
    pending: Option<Option<RgbaImage>>,
    native: super::system_icon::Native,
}
impl IconState {
    pub(in crate::player) fn flush(&mut self, window: &Window) {
        if let Some(image) = self.pending.take() {
            self.native.apply(window, image);
        }
    }
    pub(in crate::player) fn update(
        &mut self,
        state: &UiState,
        brand: Rgba,
        cx: &mut Context<PlayerView>,
    ) {
        let Some(active) = state.choice.active(state.system_light, &state.themes) else {
            return;
        };
        let base = state
            .preview_theme
            .clone()
            .unwrap_or_else(|| active.bundle.clone());
        let additional = state
            .choice
            .icons
            .as_ref()
            .and_then(|id| state.themes.iter().find(|t| &t.id == id))
            .map(|t| t.bundle.clone());
        let preview = state.preview_theme.is_some();
        // The icon in the taskbar stays the same in every theme. It only takes
        // a colour that the user picked, never the one a theme came with.
        let accent = state
            .accent_override
            .as_deref()
            .and_then(super::parse)
            .filter(|_| state.choice.tint_app_icon);
        let sync = state.choice.tint_app_icon;
        self.version = self.version.wrapping_add(1);
        let version = self.version;
        self.task = Some(cx.spawn(async move |view, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(55))
                .await;
            let (cache, app) = cx
                .background_executor()
                .spawn(async move {
                    let mut cache = Cache::default();
                    let mut winners = HashMap::new();
                    let mut layers = vec![base];
                    if let Some(second) = additional {
                        layers.push(second);
                    }
                    if preview {
                        layers.reverse();
                    }
                    for bundle in &layers {
                        for key in bundle.theme.icons.keys() {
                            winners.insert(key, bundle);
                        }
                    }
                    for (key, bundle) in winners {
                        let size = if matches!(key.as_str(), "logo" | "appIcon" | "aboutLogo") {
                            256
                        } else {
                            64
                        };
                        if let Ok(image) = bundle.render(key, size) {
                            cache.originals.insert(
                                key.clone(),
                                (image, bundle.theme.multicolor.contains(key)),
                            );
                        }
                    }
                    let app = if !sync || preview {
                        None
                    } else if let Some((image, original)) = cache
                        .originals
                        .get("appIcon")
                        .or_else(|| cache.originals.get("logo"))
                    {
                        let tint = accent.unwrap_or(brand);
                        Some(paint(image.clone(), (!original).then_some(tint), false))
                    } else {
                        accent.and_then(|accent| own_icon(accent, 256))
                    };
                    // Every window shows the same logo, unless the theme has its own.
                    if !cache.originals.contains_key("logo") {
                        for (key, size) in [("logo", 40), ("aboutLogo", 256)] {
                            if !cache.originals.contains_key(key)
                                && let Some(image) = own_icon(brand, size)
                            {
                                cache.originals.insert(key.into(), (image, true));
                            }
                        }
                    }
                    #[cfg(windows)]
                    if !preview {
                        // Only the installer's icon file. Never enumerate or edit user shortcuts.
                        let _ = super::system_icon::sync_shortcut(app.as_ref());
                    }
                    (cache, app)
                })
                .await;
            let _ = view.update(cx, move |v, cx| {
                if version != v.icons.version {
                    return;
                }
                let old = ICONS.replace(cache);
                for prev in old.painted.into_values() {
                    cx.drop_image(prev, None);
                }
                if !preview {
                    v.icons.pending = Some(app);
                }
                cx.notify();
            });
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_app_icon_takes_a_picked_colour() {
        let blue = own_icon(gpui::rgb(0x2266ff), 256).unwrap();
        let [r, _, b, a] = blue[(128, 30)].0;
        assert!(a == 255 && b > 200 && r < 120, "{:?}", blue[(128, 30)]);
        // The play mark stays white and the corners stay clear.
        assert_eq!(blue[(100, 95)].0, [255; 4]);
        assert_eq!(blue[(1, 1)].0[3], 0);
    }
    #[test]
    fn the_logo_keeps_its_cut_at_every_size() {
        let red = gpui::rgb(0xff2929);
        for size in [40, 256] {
            let logo = own_icon(red, size).unwrap();
            let at = |x: u32, y: u32| logo[(x * size / 1024, y * size / 1024)].0;
            assert!(at(420, 380)[1] > 240, "upper part {size}");
            assert!((150..240).contains(&at(560, 560)[1]), "lower part {size}");
            assert!(at(500, 512)[1] < 120, "cut {size}: {:?}", at(500, 512));
        }
    }
    #[test]
    fn colors_and_alpha_survive_the_gpui_conversion() {
        let input = RgbaImage::from_pixel(1, 1, image::Rgba([4, 7, 9, 128]));
        assert_eq!(paint(input.clone(), None, true)[(0, 0)].0, [9, 7, 4, 128]);
        assert_eq!(
            paint(input, Some(gpui::rgba(0xff330080)), true)[(0, 0)].0,
            [0, 51, 255, 64]
        );
    }
}
