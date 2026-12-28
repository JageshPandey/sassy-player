//! The name of the video and the window buttons along the upper edge.
use gpui::{
    Context, Div, FontWeight, Rgba, SharedString, Window, div, linear_color_stop, linear_gradient,
    prelude::*, px,
};

use super::PlayerView;
use crate::player::theme::{Palette, luminance, title_logo};

/// Height of the window buttons and the row they share with the title.
pub(super) const ROW: f32 = 36.;
/// How far the upper fade reaches into the picture.
const FADE: f32 = 104.;

/// File names are made for disks. Show the part a person would read.
pub(super) fn readable(name: &str) -> SharedString {
    let name = name.trim();
    let stem = match name.rsplit_once('.') {
        Some((stem, end))
            if !stem.is_empty()
                && (2..=5).contains(&end.len())
                && end.chars().all(|c| c.is_ascii_alphanumeric())
                && end.chars().any(|c| c.is_ascii_alphabetic()) =>
        {
            stem
        }
        _ => name,
    };
    // Dots and underscores often stand in for spaces.
    if stem.contains(char::is_whitespace) {
        return stem.to_owned().into();
    }
    let dots = stem.matches('.').count() >= 2;
    let spaced = stem.replace(|c: char| c == '_' || dots && c == '.', " ");
    let spaced = spaced.split_whitespace().collect::<Vec<_>>().join(" ");
    if spaced.is_empty() {
        name.to_owned().into()
    } else {
        spaced.into()
    }
}

/// Two fades on top of each other end much softer than a single straight one.
pub(in crate::player) fn soft_fade(color: Rgba, height: f32, upwards: bool) -> Div {
    // Dark text on a light fade needs more of it than white text on a dark one.
    let layers = if luminance(color) > 0.4 {
        [1., 0.94, 0.88]
    } else {
        [1., 0.72, 0.46]
    };
    // Together the layers reach the opacity the theme asked for.
    let alpha = 1. - (1. - color.a.clamp(0., 1.)).powf(1. / layers.len() as f32);
    let angle = if upwards { 0. } else { 180. };
    div()
        .absolute()
        .left_0()
        .right_0()
        .h(px(height))
        .children(layers.map(|share| {
            div()
                .absolute()
                .left_0()
                .right_0()
                .h(px(height * share))
                .map(|el| if upwards { el.bottom_0() } else { el.top_0() })
                .bg(linear_gradient(
                    angle,
                    linear_color_stop(Rgba { a: alpha, ..color }, 0.),
                    linear_color_stop(Rgba { a: 0., ..color }, 1.),
                ))
        }))
}

impl PlayerView {
    pub(super) fn media_title(&self) -> Option<(SharedString, &'static str)> {
        let media = self.ui.media.as_ref()?;
        let glyph = if self.ui.audio_only {
            "titleAudio"
        } else {
            "titleVideo"
        };
        Some((readable(&media.name), glyph))
    }

    /// Clicks pass through to the picture, so the title is never in the way.
    pub(super) fn title(&self, palette: Palette, text: f32) -> Option<Div> {
        let (name, glyph) = self.media_title()?;
        Some(
            div()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(text * 0.62))
                .child(title_logo(glyph, palette.brand, text * 1.5))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_size(px(text))
                        .line_height(px(text * 1.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.text)
                        .child(name),
                ),
        )
    }

    pub(super) fn top_edge(
        &self,
        slide: f32,
        titled: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let palette = self.palette;
        let fullscreen = window.is_fullscreen();
        let compact = window.viewport_size().width < crate::player::window_layout::COMPACT_WIDTH;
        let title = titled
            .then(|| self.title(palette, if fullscreen { 17. } else { 14. }))
            .flatten();
        div()
            .absolute()
            .top(px(-slide * 0.6))
            .left_0()
            .right_0()
            .when(title.is_some() && !self.ui.audio_only, |el| {
                el.child(soft_fade(palette.titlebar, FADE, false).top_0())
            })
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(if fullscreen { 64. } else { ROW }))
                    .flex()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .flex()
                            .items_center()
                            .pl(px(if fullscreen {
                                30.
                            } else if compact {
                                14.
                            } else {
                                20.
                            }))
                            .pr(px(20.))
                            .children(title),
                    )
                    .when(!fullscreen, |el| {
                        el.child(self.titlebar(window, cx).id("player-titlebar"))
                    }),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::readable;

    #[test]
    fn titles_lose_the_file_ending_and_stand_in_characters() {
        for (name, shown) in [
            ("Holiday 2024.mp4", "Holiday 2024"),
            ("My.Film.2024.1080p.mkv", "My Film 2024 1080p"),
            ("trip_to_goa.mov", "trip to goa"),
            ("Episode 1.5", "Episode 1.5"),
            ("Mr. Bean", "Mr. Bean"),
            ("v2.5.mp4", "v2.5"),
            (".mp4", ".mp4"),
            ("___.mkv", "___.mkv"),
            ("फ़िल्म.mkv", "फ़िल्म"),
        ] {
            assert_eq!(readable(name).as_ref(), shown, "{name}");
        }
    }
}
