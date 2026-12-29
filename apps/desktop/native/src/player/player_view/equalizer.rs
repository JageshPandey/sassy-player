//! The equalizer panel: a curve to pull, over the sound that plays right now.
use std::time::{Duration, Instant};

use gpui::{
    Bounds, Context, Corners, DispatchPhase, Div, Entity, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, PathBuilder, Pixels, Point, Render, Rgba, ScrollDelta,
    ScrollEvent, SharedString, WeakEntity, Window, canvas, div, fill, linear_color_stop,
    linear_gradient, point, prelude::*, px, size,
};
use serde_json::{Value, json};

use super::PlayerView;
#[cfg(windows)]
use super::meter::Meter;
use crate::player::{
    sound::{BANDS, Gains, OWN, PRESETS, RANGE, STEP, Sound},
    theme::Palette,
    ui_state::MediaPanel,
    widgets::{command, item_id, text_button},
};

const BARS: usize = 44;
const HEIGHT: f32 = 216.;
/// Room beside the curve for the decibels.
const SCALE: f32 = 30.;
const EDGE: f32 = 14.;

/// Draws and animates by itself, so the rest of the player stays still.
pub(super) struct Equalizer {
    player: WeakEntity<PlayerView>,
    sound: Sound,
    palette: Palette,
    label: SharedString,
    playing: bool,
    reduced: bool,
    open: bool,
    shown: Gains,
    /// 1 while the equalizer is on, so the colours can fade.
    strength: f32,
    bars: [f32; BARS],
    drag: Option<usize>,
    hover: Option<usize>,
    glow: [f32; BANDS.len()],
    drawn: Instant,
    #[cfg(windows)]
    meter: Option<Meter>,
    bounds: std::rc::Rc<std::cell::Cell<Bounds<Pixels>>>,
}

fn alpha(color: Rgba, a: f32) -> Rgba {
    Rgba {
        a: color.a * a,
        ..color
    }
}

/// Moves a value a part of its way. The same speed at any frame rate.
fn approach(value: &mut f32, target: f32, seconds: f32, speed: f32) -> bool {
    let rest = target - *value;
    if rest.abs() < 0.002 {
        *value = target;
        return false;
    }
    *value += rest * (1. - (-seconds * speed).exp());
    true
}

fn band_x(plot: Bounds<Pixels>, band: usize) -> Pixels {
    let step = (plot.size.width - px(2. * EDGE)) / (BANDS.len() - 1) as f32;
    plot.origin.x + px(EDGE) + step * band as f32
}

fn gain_y(plot: Bounds<Pixels>, gain: f32) -> Pixels {
    let half = plot.size.height / 2. - px(EDGE);
    plot.origin.y + plot.size.height / 2. - half * (gain / RANGE)
}

fn plot(bounds: Bounds<Pixels>) -> Bounds<Pixels> {
    Bounds::new(
        point(bounds.origin.x + px(SCALE), bounds.origin.y),
        size(
            (bounds.size.width - px(SCALE)).max(px(1.)),
            bounds.size.height,
        ),
    )
}

fn hit(bounds: Bounds<Pixels>, at: Point<Pixels>) -> (usize, f32) {
    let plot = plot(bounds);
    let step = (plot.size.width - px(2. * EDGE)) / (BANDS.len() - 1) as f32;
    let band = ((at.x - plot.origin.x - px(EDGE)) / step).round();
    let half = plot.size.height / 2. - px(EDGE);
    let gain = (plot.origin.y + plot.size.height / 2. - at.y) / half * RANGE;
    (
        band.clamp(0., (BANDS.len() - 1) as f32) as usize,
        gain.clamp(-RANGE, RANGE),
    )
}

/// A curve through every point that never swings past them.
fn curve(points: &[Point<Pixels>], path: &mut PathBuilder) {
    for pair in points.windows(2) {
        let middle = (pair[0].x + pair[1].x) / 2.;
        path.cubic_bezier_to(pair[1], point(middle, pair[0].y), point(middle, pair[1].y));
    }
}

fn hertz(hz: u16) -> String {
    if hz >= 1000 {
        format!("{}k", hz / 1000)
    } else {
        hz.to_string()
    }
}

impl Equalizer {
    pub(super) fn new(player: WeakEntity<PlayerView>, palette: Palette) -> Self {
        Self {
            player,
            sound: Sound::default(),
            palette,
            label: SharedString::default(),
            playing: false,
            reduced: false,
            open: false,
            shown: [0.; 10],
            strength: 0.,
            bars: [0.; BARS],
            drag: None,
            hover: None,
            glow: [0.; 10],
            drawn: Instant::now(),
            #[cfg(windows)]
            meter: None,
            bounds: Default::default(),
        }
    }

    fn send(&self, command: &'static str, value: Value, cx: &mut Context<Self>) {
        let player = self.player.clone();
        // The player reads this entity while it draws, so answer it later.
        cx.defer(move |cx| {
            let _ = player.update(cx, |player, cx| player.send(command, value, cx));
        });
    }

    fn pull(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(band) = self.drag else { return };
        let (_, gain) = hit(self.bounds.get(), at);
        // Zero is easy to find again.
        let gain = if gain.abs() < 0.6 { 0. } else { gain };
        let next = self.sound.adjust(band, gain);
        if next != self.sound {
            self.sound = next;
            self.send("soundBand", json!([band, gain]), cx);
        }
        // The curve follows the pointer without delay.
        self.shown[band] = next.gains[band];
        cx.notify();
    }

    fn set_band(&mut self, band: usize, gain: f32, cx: &mut Context<Self>) {
        self.sound = self.sound.adjust(band, gain);
        self.send("soundBand", json!([band, gain]), cx);
        cx.notify();
    }

    /// Returns true while something still moves.
    fn advance(&mut self) -> bool {
        let now = Instant::now();
        let seconds = now
            .duration_since(self.drawn)
            .min(Duration::from_millis(50))
            .as_secs_f32();
        self.drawn = now;
        let speed = |speed| if self.reduced { f32::INFINITY } else { speed };
        let mut moving = false;
        for (shown, target) in self.shown.iter_mut().zip(self.sound.gains) {
            moving |= approach(shown, target, seconds.max(0.001), speed(13.));
        }
        let on = if self.sound.enabled { 1. } else { 0. };
        moving |= approach(&mut self.strength, on, seconds.max(0.001), speed(10.));
        for (band, glow) in self.glow.iter_mut().enumerate() {
            let near = self.drag.or(self.hover) == Some(band);
            let target = if near { 1. } else { 0. };
            moving |= approach(glow, target, seconds.max(0.001), speed(16.));
        }
        #[cfg(windows)]
        let levels = self
            .meter
            .as_ref()
            .filter(|_| self.playing)
            .map_or([0.; BARS], Meter::levels);
        #[cfg(unix)]
        let levels = [0.; BARS];
        for (bar, level) in self.bars.iter_mut().zip(levels) {
            // Rises with the beat and falls softly.
            let speed = if level > *bar { 32. } else { 7. };
            moving |= approach(bar, level, seconds, speed);
        }
        #[cfg(windows)]
        {
            moving |= self.playing && self.meter.is_some();
        }
        moving
    }

    fn graph(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let p = self.palette;
        let (shown, glow, bars, strength) = (self.shown, self.glow, self.bars, self.strength);
        let measured = self.bounds.clone();
        let owner = cx.weak_entity();
        let dragging = self.drag.is_some();
        canvas(
            move |bounds, _, _| measured.set(bounds),
            move |bounds, (), window, _| {
                if dragging {
                    // A fast hand leaves the graph. The point still follows.
                    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                        if phase == DispatchPhase::Capture {
                            let _ = owner.update(cx, |this, cx| this.pull(event.position, cx));
                        }
                    });
                }
                let plot = plot(bounds);
                let color = super::mix(p.muted, p.accent, strength);
                for gain in [-RANGE, -RANGE / 2., 0., RANGE / 2., RANGE] {
                    let line = Bounds::new(
                        point(plot.origin.x, gain_y(plot, gain)),
                        size(plot.size.width, px(1.)),
                    );
                    let a = if gain == 0. { 1. } else { 0.5 };
                    window.paint_quad(fill(line, alpha(p.line, a)));
                }
                // The sound that plays now.
                let slot = plot.size.width / BARS as f32;
                let floor = plot.origin.y + plot.size.height;
                for (index, level) in bars.into_iter().enumerate() {
                    let height = (plot.size.height - px(EDGE)) * level;
                    if height < px(1.5) {
                        continue;
                    }
                    let bar = Bounds::new(
                        point(
                            plot.origin.x + slot * index as f32 + slot * 0.18,
                            floor - height,
                        ),
                        size(slot * 0.64, height),
                    );
                    let shade = linear_gradient(
                        0.,
                        linear_color_stop(alpha(color, 0.06), 0.),
                        linear_color_stop(alpha(color, 0.42), 1.),
                    );
                    window.paint_quad(
                        fill(bar, shade).corner_radii(Corners::all((slot * 0.3).min(height / 2.))),
                    );
                }
                let mut points = vec![point(plot.origin.x, gain_y(plot, shown[0]))];
                points.extend(
                    (0..BANDS.len())
                        .map(|band| point(band_x(plot, band), gain_y(plot, shown[band]))),
                );
                points.push(point(
                    plot.origin.x + plot.size.width,
                    gain_y(plot, shown[BANDS.len() - 1]),
                ));
                let zero = gain_y(plot, 0.);
                let mut area = PathBuilder::fill();
                area.move_to(point(points[0].x, zero));
                area.line_to(points[0]);
                curve(&points, &mut area);
                area.line_to(point(points[points.len() - 1].x, zero));
                area.close();
                if let Ok(path) = area.build() {
                    window.paint_path(path, alpha(color, 0.16));
                }
                // Three lines on top of each other look like light.
                for (width, a) in [(9., 0.10), (5., 0.20), (2.2, 1.)] {
                    let mut line = PathBuilder::stroke(px(width));
                    line.move_to(points[0]);
                    curve(&points, &mut line);
                    if let Ok(path) = line.build() {
                        window.paint_path(path, alpha(color, a));
                    }
                }
                for band in 0..BANDS.len() {
                    let center = points[band + 1];
                    let circle = |radius: f32| {
                        Bounds::new(
                            center - point(px(radius), px(radius)),
                            size(px(2. * radius), px(2. * radius)),
                        )
                    };
                    let halo = 8. + 7. * glow[band];
                    let light = alpha(color, 0.12 + 0.16 * glow[band]);
                    window
                        .paint_quad(fill(circle(halo), light).corner_radii(Corners::all(px(halo))));
                    let knob = 5. + 1.5 * glow[band];
                    window.paint_quad(
                        fill(circle(knob), p.thumb).corner_radii(Corners::all(px(knob))),
                    );
                    let dot = knob - 2.2;
                    window.paint_quad(fill(circle(dot), color).corner_radii(Corners::all(px(dot))));
                }
            },
        )
        .size_full()
    }
}

impl Render for Equalizer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        if self.advance() && self.open && window.visibility().is_visible() {
            window.request_animation_frame();
        }
        let active = self.drag.or(self.hover);
        let small = |text: SharedString| {
            div()
                .text_size(px(10.5))
                .line_height(px(14.))
                .text_color(p.muted)
                .child(text)
        };
        let half = HEIGHT / 2. - EDGE;
        let scale = [RANGE, RANGE / 2., 0., -RANGE / 2., -RANGE].map(|gain| {
            small(format!("{gain:+.0}").replace("+0", "0").into())
                .absolute()
                .left_0()
                .w(px(SCALE - 8.))
                .text_right()
                .top(px(HEIGHT / 2. - half * (gain / RANGE) - 7.))
        });
        let graph = div()
            .id("equalizer-graph")
            .relative()
            .w_full()
            .h(px(HEIGHT))
            .cursor_pointer()
            .rounded(px(8.))
            .tab_stop(true)
            .aria_label(self.label.clone())
            .focus_visible(move |s| s.bg(p.accent_muted))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                let last = BANDS.len() - 1;
                let band = this.hover.unwrap_or(0);
                match event.keystroke.key.as_str() {
                    "left" => this.hover = Some(band.saturating_sub(1)),
                    "right" => this.hover = Some(this.hover.map_or(0, |band| (band + 1).min(last))),
                    "up" => this.set_band(band, this.sound.gains[band] + STEP, cx),
                    "down" => this.set_band(band, this.sound.gains[band] - STEP, cx),
                    "delete" | "backspace" => this.set_band(band, 0., cx),
                    _ => return,
                }
                cx.stop_propagation();
                cx.notify();
            }))
            .child(div().absolute().inset_0().child(self.graph(cx)))
            .children(scale)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    let (band, _) = hit(this.bounds.get(), event.position);
                    if event.click_count >= 2 {
                        this.drag = None;
                        this.set_band(band, 0., cx);
                        return;
                    }
                    this.drag = Some(band);
                    this.pull(event.position, cx);
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if event.pressed_button == Some(MouseButton::Left) {
                    return;
                }
                this.drag = None;
                let (band, _) = hit(this.bounds.get(), event.position);
                if this.hover != Some(band) {
                    this.hover = Some(band);
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.drag = None;
                    cx.notify();
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.drag = None;
                    cx.notify();
                }),
            )
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                if !over {
                    this.hover = None;
                    cx.notify();
                }
            }))
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                cx.stop_propagation();
                let turn = match event.delta {
                    ScrollDelta::Lines(lines) | ScrollDelta::Pages(lines) => lines.y,
                    ScrollDelta::Pixels(pixels) => f32::from(pixels.y),
                };
                if turn != 0. {
                    let (band, _) = hit(this.bounds.get(), event.position);
                    let gain = this.sound.gains[band] + turn.signum() * STEP;
                    this.set_band(band, gain, cx);
                }
            }));
        // Every label is centred on its point, which sits on the edge of a slot.
        let labels = div()
            .flex()
            .h(px(14.))
            .pl(px(SCALE + EDGE))
            .pr(px(EDGE))
            .children(BANDS.iter().enumerate().map(|(band, hz)| {
                let on = active == Some(band);
                let text = if on {
                    format!("{:+.1}", self.sound.gains[band])
                } else {
                    hertz(*hz)
                };
                let last = band == BANDS.len() - 1;
                div().relative().when(!last, |slot| slot.flex_1()).child(
                    small(text.into())
                        .absolute()
                        .left(px(-20.))
                        .w(px(40.))
                        .text_center()
                        .when(on, |label| {
                            label
                                .text_color(p.accent)
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                        }),
                )
            }));
        div()
            .flex()
            .flex_col()
            .gap_1()
            .w_full()
            .child(graph)
            .child(labels)
    }
}

impl PlayerView {
    /// The meter listens only while someone looks at it.
    pub(super) fn sync_equalizer(&mut self, reduced: bool, cx: &mut Context<Self>) {
        let open = self.leaving.0 == Some(MediaPanel::Equalizer);
        if !open && self.equalizer.is_none() {
            return;
        }
        let weak = cx.weak_entity();
        let palette = self.palette;
        let view = self
            .equalizer
            .get_or_insert_with(|| cx.new(|_| Equalizer::new(weak, palette)))
            .clone();
        let sound = self.controller.sound();
        let playing = self.ui.advancing && !self.ui.muted;
        let label = self.ui.label("sound.equalizer");
        view.update(cx, |view, cx| {
            let same = view.open == open
                && view.playing == playing
                && view.reduced == reduced
                && view.sound == sound
                && view.palette.accent == palette.accent
                && view.palette.text == palette.text;
            if same {
                return;
            }
            view.open = open;
            view.playing = playing;
            view.reduced = reduced;
            view.palette = palette;
            view.label = label;
            view.sound = sound;
            #[cfg(windows)]
            if !open || reduced {
                view.meter = None;
            } else if view.meter.is_none() {
                view.meter = Meter::start()
                    .map_err(|error| eprintln!("Sassy Player sound meter: {error}"))
                    .ok();
            }
            if !open {
                view.drag = None;
                view.hover = None;
            }
            cx.notify();
        });
    }

    pub(in crate::player) fn equalizer_options(&self, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let ui = &self.ui;
        let sound = self.controller.sound();
        let current = sound.preset();
        // The own sound keeps its place, or the graph would move during a pull.
        let names = PRESETS.iter().map(|(name, _)| *name).chain([OWN]);
        let presets = names.map(|name| {
            command(
                text_button(
                    item_id("sound-preset", name),
                    ui.label(&format!("sound.presets.{name}")),
                    p,
                    current == name && (sound.enabled || name == "flat"),
                )
                .rounded_full()
                .px(px(12.)),
                "soundPreset",
                json!(name),
                !sound.passthrough && (name != OWN || sound.has_own()),
                cx,
            )
        });
        let toggle = super::controls::Toggle::new(
            "equalizer-on",
            ui.label("sound.equalizer"),
            sound.enabled,
            p,
            cx,
            |view, on, _, cx| view.send("soundOn", json!(on), cx),
        );
        let hint = if sound.passthrough {
            "sound.passthroughHint"
        } else {
            "sound.hint"
        };
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(12.5))
                            .text_color(p.muted)
                            .child(ui.label(hint)),
                    )
                    .child(toggle),
            )
            .children(self.equalizer.clone())
            .child(div().flex().flex_wrap().gap(px(6.)).children(presets))
            .when_some(self.ui.sound_format.clone(), |body, format| {
                body.child(
                    div()
                        .text_size(px(12.))
                        .text_color(p.faint)
                        .child(format!("{}  {format}", ui.label("sound.playing"))),
                )
            })
    }
}

/// Only the type is needed outside.
pub(super) type EqualizerView = Option<Entity<Equalizer>>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pointer_and_curve_agree() {
        let bounds = Bounds::new(point(px(40.), px(100.)), size(px(520.), px(HEIGHT)));
        let area = plot(bounds);
        for band in 0..BANDS.len() {
            for gain in [-RANGE, -3., 0., 7.5, RANGE] {
                let at = point(band_x(area, band), gain_y(area, gain));
                let (found, value) = hit(bounds, at);
                assert_eq!(found, band);
                assert!((value - gain).abs() < 0.05);
            }
        }
        // Outside the graph the nearest value counts.
        assert_eq!(hit(bounds, point(px(0.), px(0.))), (0, RANGE));
        assert_eq!(hit(bounds, point(px(9000.), px(9000.))), (9, -RANGE));
    }

    #[test]
    fn movement_ends_at_the_target() {
        let mut value = 0.;
        let mut frames = 0;
        while approach(&mut value, 6., 1. / 60., 13.) {
            frames += 1;
            assert!(frames < 90);
        }
        assert_eq!(value, 6.);
        let mut jump = 0.;
        approach(&mut jump, 6., 0.001, f32::INFINITY);
        assert_eq!(jump, 6.);
    }
}
