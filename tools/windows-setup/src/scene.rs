//! The moving picture behind the words: a sheet of red silk, drawn as thin
//! lines. The logo rides along it and zips the lines into one, like a seek bar.
use std::f32::consts::TAU;

use gpui::{
    BorderStyle, Bounds, BoxShadow, Corners, PathBuilder, PathStyle, Pixels, Rgba, StrokeOptions,
    Window, fill, linear_color_stop, linear_gradient, point, px, rgb, rgba, size,
};

pub const WIDTH: f32 = 880.;
pub const HEIGHT: f32 = 540.;
pub const RED: u32 = 0xff2929;
const LIGHT: u32 = 0xff6a5e;
const DEEP: u32 = 0xcc0f1b;
const THREADS: usize = 22;

pub fn with_alpha(color: u32, a: f32) -> Rgba {
    Rgba { a, ..rgb(color) }
}

fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// The S of the logo, stretched over the window and breathing a little.
pub fn curve(x: f32, time: f32) -> f32 {
    362. + 50. * (x / WIDTH * TAU * 0.94 + 0.3).sin() + 5. * (time * 0.8 + x * 0.006).sin()
}

/// How far a thread is from the curve while it is still loose.
fn drift(thread: f32, x: f32, time: f32) -> f32 {
    let side = thread * 2. - 1.;
    let open =
        30. + 26. * (x * 0.0052 + time * 0.31).sin() + 14. * (x * 0.0113 - time * 0.23).sin();
    side * open + 11. * (x * 0.0088 + thread * 2.4 + time * 0.52).sin()
}

#[derive(Clone, Copy)]
pub struct Scene {
    pub time: f32,
    /// Where the logo is. Left of it, the silk is one line.
    pub head: f32,
    pub glow: gpui::Point<f32>,
    /// Seconds since the end, while the confetti flies.
    pub party: Option<f32>,
}

impl Scene {
    pub fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window) {
        let at = |x: f32, y: f32| point(bounds.left() + px(x), bounds.top() + px(y));
        // Light behind the logo. A blurred shadow of a tiny dot is a soft lamp.
        for (reach, alpha) in [(300., 0.24), (130., 0.36)] {
            let lamp =
                Bounds::centered_at(at(self.glow.x, self.glow.y), size(px(reach), px(reach)));
            window.paint_drop_shadows(
                lamp,
                Corners::all(px(reach / 2.)),
                &[BoxShadow {
                    color: with_alpha(RED, alpha).into(),
                    offset: point(px(0.), px(0.)),
                    blur_radius: px(150.),
                    spread_radius: px(0.),
                    inset: false,
                }],
            );
        }
        let y = |thread: f32, x: f32| {
            let loose = smooth(self.head - 10., self.head + 230., x);
            curve(x, self.time) + drift(thread, x, self.time) * loose
        };
        for index in 0..THREADS {
            let thread = index as f32 / (THREADS - 1) as f32;
            // The edges of the sheet catch the light.
            let edge = (thread * 2. - 1.).abs().powi(3);
            let alpha = 0.24 + 0.6 * edge;
            let tone = if thread < 0.5 { LIGHT } else { DEEP };
            self.line(
                -12.,
                WIDTH + 12.,
                1.1,
                &|x| at(x, y(thread, x)),
                linear_gradient(
                    90.,
                    linear_color_stop(with_alpha(DEEP, alpha * 0.7), 0.),
                    linear_color_stop(with_alpha(tone, alpha), 0.75),
                ),
                window,
            );
        }
        self.confetti(bounds, window);
        if self.head > 0. {
            let end = self.head.min(WIDTH + 12.);
            for (width, alpha) in [(9., 0.14), (3.2, 1.)] {
                self.line(
                    -12.,
                    end,
                    width,
                    &|x| at(x, curve(x, self.time)),
                    linear_gradient(
                        90.,
                        linear_color_stop(with_alpha(DEEP, alpha), 0.),
                        linear_color_stop(with_alpha(LIGHT, alpha), 1.),
                    ),
                    window,
                );
            }
        }
    }

    fn line(
        &self,
        from: f32,
        to: f32,
        width: f32,
        place: &dyn Fn(f32) -> gpui::Point<Pixels>,
        color: gpui::Background,
        window: &mut Window,
    ) {
        if to - from < 2. {
            return;
        }
        let steps = ((to - from) / 11.).ceil() as usize;
        let mut path =
            PathBuilder::stroke(px(width)).with_style(PathStyle::Stroke(StrokeOptions {
                line_width: width,
                line_cap: gpui::LineCap::Round,
                line_join: gpui::LineJoin::Round,
                ..Default::default()
            }));
        path.move_to(place(from));
        for step in 1..=steps {
            path.line_to(place(from + (to - from) * step as f32 / steps as f32));
        }
        if let Ok(path) = path.build() {
            window.paint_path(path, color);
        }
    }

    /// Small play signs and dots, thrown from the logo.
    fn confetti(&self, bounds: Bounds<Pixels>, window: &mut Window) {
        const LIFE: f32 = 2.6;
        let Some(age) = self.party.filter(|age| *age < LIFE) else {
            return;
        };
        for index in 0..72u32 {
            // Steady numbers that look random.
            let pick = |salt: u32| {
                let mut mixed = (index * 8 + salt).wrapping_add(0x9e37_79b9);
                for _ in 0..2 {
                    mixed = (mixed ^ (mixed >> 16)).wrapping_mul(0x45d9_f3b3);
                }
                ((mixed ^ (mixed >> 16)) & 0xffff) as f32 / 65535.
            };
            let angle = TAU * pick(1);
            let speed = 260. + 560. * pick(2);
            // Air slows them down, then they float to the ground.
            let travel = speed * (1. - (-2.6 * age).exp()) / 2.6;
            let x = self.glow.x + angle.cos() * travel * 1.5 + 9. * (age * 5. + index as f32).sin();
            let y = self.glow.y + angle.sin() * travel * 1.2 - 34. * age + 84. * age * age;
            let fade = (1. - smooth(LIFE * 0.55, LIFE, age)) * smooth(0., 0.08, age);
            let color = with_alpha([RED, 0xffffff, LIGHT, DEEP][index as usize % 4], fade);
            let center = point(bounds.left() + px(x), bounds.top() + px(y));
            let reach = 3.5 + 4. * pick(3);
            if index % 3 == 0 {
                let dot = Bounds::centered_at(center, size(px(reach), px(reach)));
                window.paint_quad(fill(dot, color).corner_radii(px(reach / 2.)));
                continue;
            }
            let turn = age * (2. + 5. * pick(4)) + angle;
            let corner = |step: f32| {
                let a = turn + step * TAU / 3.;
                point(
                    center.x + px(a.cos() * reach),
                    center.y + px(a.sin() * reach),
                )
            };
            let mut sign = PathBuilder::fill();
            sign.move_to(corner(0.));
            sign.line_to(corner(1.));
            sign.line_to(corner(2.));
            sign.close();
            if let Ok(path) = sign.build() {
                window.paint_path(path, color);
            }
        }
    }
}

/// A quiet frame, so the window has an edge on a black desktop.
pub fn frame(bounds: Bounds<Pixels>, window: &mut Window) {
    window.paint_quad(gpui::quad(
        bounds,
        px(0.),
        rgba(0),
        px(1.),
        rgba(0xffffff12),
        BorderStyle::Solid,
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_curve_stays_inside_the_window() {
        for time in [0., 3., 60.] {
            for x in 0..WIDTH as u32 {
                let y = curve(x as f32, time);
                assert!((300. ..425.).contains(&y), "{x} {y}");
            }
        }
    }
}
