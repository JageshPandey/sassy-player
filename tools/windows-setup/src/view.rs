//! Screens, words and buttons.
use std::{sync::Arc, time::Instant};

use anyhow::Result;
use gpui::{
    App, AppContext, Application, Bounds, Context, Div, FocusHandle, FontWeight, Image,
    ImageFormat, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, PathPromptOptions,
    Render, Stateful, StatefulInteractiveElement, Styled, TitlebarOptions, Window, WindowBounds,
    WindowControlArea, WindowOptions, canvas, div, img, point, prelude::FluentBuilder, px, rgb,
    rgba, size,
};

use crate::{
    engine::{self, Plan, Progress},
    scene::{self, HEIGHT, RED, Scene, WIDTH, curve, with_alpha},
    text::{self, Text},
};

const TEXT: u32 = 0xf5f3f7;
const MUTED: u32 = 0xb9b4c0;
const FAINT: u32 = 0x827c8c;
const EDGE: f32 = 56.;
/// The logo rests here before and after the work.
const REST: gpui::Point<f32> = gpui::Point { x: 672., y: 214. };
const BIG: f32 = 188.;
const SMALL: f32 = 62.;
const START: f32 = 70.;
const LINE_TIME: f32 = 1.15;

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Welcome,
    Options,
    Working,
    Done,
    Failed,
}

struct Setup {
    text: Text,
    plan: Plan,
    page: Page,
    /// When this page appeared, for its entrance.
    since: Instant,
    born: Instant,
    last: Instant,
    progress: Option<Arc<Progress>>,
    /// What the eye sees. It follows the real progress smoothly.
    shown: f32,
    /// 0 is the big logo at rest, 1 is the small one on the line.
    ride: f32,
    logo: Arc<Image>,
    focus: FocusHandle,
    calm: bool,
    /// Windows was asked about the default player.
    asked: bool,
}

#[derive(Clone, Copy)]
enum Choice {
    Default,
    Icons,
    Desktop,
}

pub fn run() -> Result<()> {
    let failure = Arc::new(std::sync::Mutex::new(None));
    let report = failure.clone();
    Application::with_platform(gpui_platform::current_platform(false)).run(move |cx: &mut App| {
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        let bounds = Bounds::centered(None, size(px(WIDTH), px(HEIGHT)), cx);
        let window = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                is_resizable: false,
                titlebar: Some(TitlebarOptions {
                    title: Some("Sassy Player".into()),
                    appears_transparent: true,
                    ..Default::default()
                }),
                ..Default::default()
            },
            |window, cx| {
                let view = cx.new(Setup::new);
                let busy = view.downgrade();
                window.on_window_should_close(cx, move |_, cx| {
                    busy.read_with(cx, |view, _| view.page != Page::Working)
                        .unwrap_or(true)
                });
                view
            },
        );
        cx.spawn(async move |cx| match window.await {
            Ok(_) => cx.update(|cx| cx.activate(true)),
            Err(error) => {
                *report.lock().unwrap() = Some(error);
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
    failure.lock().unwrap().take().map_or(Ok(()), Err)
}

/// Fast at first, soft at the end.
fn ease(t: f32) -> f32 {
    1. - (1. - t.clamp(0., 1.)).powi(4)
}

fn glide(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t
}

fn animations_are_off() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW,
    };
    let mut on = 1i32;
    unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut on).cast(), 0) };
    on == 0
}

impl Setup {
    fn new(cx: &mut Context<Self>) -> Self {
        let now = Instant::now();
        let mut text = text::load();
        // The lights go first and the carpet last. In between, every setup differs.
        let middle = 1..text.lines.len() - 1;
        let turn = std::process::id() as usize / 4 % middle.len();
        text.lines[middle].rotate_left(turn);
        let logo = include_bytes!("../../../apps/desktop/native/icons/128x128@2x.png");
        Self {
            text,
            plan: Plan::detect(),
            page: Page::Welcome,
            since: now,
            born: now,
            last: now,
            progress: None,
            shown: 0.,
            ride: 0.,
            logo: Arc::new(Image::from_bytes(ImageFormat::Png, logo.to_vec())),
            focus: cx.focus_handle(),
            calm: animations_are_off(),
            asked: false,
        }
    }

    fn go(&mut self, page: Page, cx: &mut Context<Self>) {
        self.page = page;
        self.since = Instant::now();
        cx.notify();
    }

    fn install(&mut self, cx: &mut Context<Self>) {
        self.shown = 0.;
        self.progress = Some(engine::install(&self.plan));
        self.go(Page::Working, cx);
    }

    fn primary(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.page {
            Page::Welcome | Page::Failed => self.install(cx),
            Page::Options => self.go(Page::Welcome, cx),
            Page::Working => {}
            Page::Done => {
                if engine::start_player(&self.plan).is_ok() {
                    window.remove_window();
                }
            }
        }
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.is_held {
            return;
        }
        match event.keystroke.key.as_str() {
            "enter" => self.primary(window, cx),
            "escape" => match self.page {
                Page::Options => self.go(Page::Welcome, cx),
                Page::Working => {}
                _ => window.remove_window(),
            },
            _ => return,
        }
        cx.stop_propagation();
    }

    fn pick_folder(&mut self, cx: &mut Context<Self>) {
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: None,
        });
        cx.spawn(async move |view, cx| {
            if let Ok(Ok(Some(paths))) = answer.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = view.update(cx, |view, cx| {
                    view.plan.choose(path);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Moves everything on by the time that has passed.
    fn step(&mut self, cx: &mut Context<Self>) {
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f32().min(0.05);
        self.last = now;
        // Let the good news land before Windows opens its page over it.
        if self.page == Page::Done
            && self.plan.default_player
            && !self.asked
            && self.since.elapsed().as_secs_f32() > 1.8
        {
            self.asked = true;
            let _ = engine::choose_default_player(&self.plan);
        }
        let riding = matches!(self.page, Page::Working);
        let goal = if riding { 1. } else { 0. };
        self.ride += (goal - self.ride) * (1. - (-dt * 5.5).exp());
        if (goal - self.ride).abs() < 0.001 {
            self.ride = goal;
        }
        let Some(progress) = self.progress.as_ref().filter(|_| riding) else {
            return;
        };
        let (real, finished) = (progress.share(), progress.finished());
        if finished == Some(false) {
            self.go(Page::Failed, cx);
            return;
        }
        // Let the logo land on the line before it moves off. After that it
        // follows the work, but never so fast that it looks like a jump.
        if self.ride > 0.93 {
            let pull = (real - self.shown).max(0.) * (1. - (-dt * 4.).exp());
            let least = if finished.is_some() { 0.12 * dt } else { 0. };
            self.shown = (self.shown + pull.clamp(least, 0.36 * dt)).min(1.);
        }
        if finished == Some(true) && self.shown > 0.996 {
            self.shown = 1.;
            self.go(Page::Done, cx);
        }
    }

    fn head(&self) -> f32 {
        START + (WIDTH - 2. * START) * self.shown
    }

    /// Middle and width of the logo.
    fn logo_place(&self, time: f32) -> (gpui::Point<f32>, f32) {
        let head = self.head();
        let float = 6. * (time * 1.1).sin();
        let t = self.ride;
        (
            point(
                glide(REST.x, head, t),
                glide(REST.y + float, curve(head, time), t),
            ),
            glide(BIG, SMALL, t),
        )
    }

    fn heading(&self, words: &str, big: f32) -> Div {
        div()
            .text_size(px(big))
            .line_height(px(big * 1.08))
            .font_weight(FontWeight::BOLD)
            .text_color(rgb(TEXT))
            .child(words.to_owned())
    }

    fn small(&self, words: &str) -> Div {
        div()
            .text_size(px(15.5))
            .line_height(px(24.))
            .text_color(rgb(MUTED))
            .child(words.to_owned())
    }

    fn button(&self, words: &str, cx: &mut Context<Self>) -> Stateful<Div> {
        div()
            .id("primary")
            .h(px(48.))
            .pl(px(if self.page == Page::Options { 26. } else { 20. }))
            .pr(px(26.))
            .flex()
            .items_center()
            .gap(px(11.))
            .rounded_full()
            .bg(rgb(RED))
            .text_color(rgb(0xffffff))
            .text_size(px(16.))
            .font_weight(FontWeight::SEMIBOLD)
            .cursor_pointer()
            .hover(|el| el.bg(rgb(0xff4540)))
            .active(|el| el.bg(rgb(0xd81e1e)))
            .when(self.page != Page::Options, |el| el.child(play_sign()))
            .child(words.to_owned())
            .on_click(cx.listener(|view, _, window, cx| view.primary(window, cx)))
    }

    fn quiet_button(&self, id: &'static str, words: &str) -> Stateful<Div> {
        div()
            .id(id)
            .h(px(48.))
            .px(px(18.))
            .flex()
            .items_center()
            .rounded_full()
            .text_size(px(15.))
            .text_color(rgb(MUTED))
            .cursor_pointer()
            .hover(|el| el.text_color(rgb(TEXT)).bg(rgba(0xffffff12)))
            .active(|el| el.bg(rgba(0xffffff1f)))
            .child(words.to_owned())
    }

    /// A tick box with its words.
    fn choice(&self, choice: Choice, cx: &mut Context<Self>) -> Stateful<Div> {
        let (id, words, on) = match choice {
            Choice::Default => (
                "choose-default",
                &self.text.choose_default,
                self.plan.default_player,
            ),
            Choice::Icons => ("choose-icons", &self.text.choose_icons, self.plan.icons),
            Choice::Desktop => (
                "choose-desktop",
                &self.text.choose_desktop,
                self.plan.desktop,
            ),
        };
        div()
            .id(id)
            .h(px(34.))
            .px(px(8.))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(9.))
            .rounded(px(10.))
            .text_size(px(14.))
            .text_color(rgb(if on { TEXT } else { MUTED }))
            .cursor_pointer()
            .hover(|el| el.bg(rgba(0xffffff12)))
            .child(tick(on))
            .child(words.clone())
            .on_click(cx.listener(move |view, _, _, cx| {
                let value = match choice {
                    Choice::Default => &mut view.plan.default_player,
                    Choice::Icons => &mut view.plan.icons,
                    Choice::Desktop => &mut view.plan.desktop,
                };
                *value = !*value;
                cx.notify();
            }))
    }

    fn page(&self, cx: &mut Context<Self>) -> Div {
        let text = &self.text;
        let row = || div().flex().items_center().gap(px(6.)).mt(px(26.));
        let block = div().w(px(450.)).flex().flex_col();
        match self.page {
            Page::Welcome => {
                let (title, sub, go) = if self.plan.existing {
                    (&text.back, &text.back_sub, &text.update)
                } else {
                    (&text.welcome, &text.welcome_sub, &text.install)
                };
                block
                    .child(self.heading(title, 54.))
                    .child(self.small(sub).mt(px(14.)))
                    .child(
                        row()
                            .child(self.button(go, cx))
                            .child(self.quiet_button("options", &text.options).on_click(
                                cx.listener(|view, _, _, cx| view.go(Page::Options, cx)),
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .mt(px(18.))
                            .ml(px(-8.))
                            .w(px(560.))
                            .child(self.choice(Choice::Default, cx))
                            .child(self.choice(Choice::Icons, cx))
                            .child(self.choice(Choice::Desktop, cx)),
                    )
            }
            Page::Options => block
                .w(px(470.))
                .child(self.heading(&text.options, 34.))
                .child(
                    card()
                        .mt(px(18.))
                        .child(label(
                            &text.location,
                            &self.plan.folder.display().to_string(),
                        ))
                        .child(
                            self.quiet_button("change", &text.change)
                                .h(px(34.))
                                .bg(rgba(0xffffff12))
                                .on_click(cx.listener(|view, _, _, cx| view.pick_folder(cx))),
                        ),
                )
                .when(self.plan.can_thumbnail, |el| {
                    el.child(
                        card()
                            .id("thumbnails")
                            .mt(px(8.))
                            .cursor_pointer()
                            .hover(|el| el.bg(rgb(0x211f27)))
                            .child(label(&text.thumbnails, &text.thumbnails_hint))
                            .child(switch(self.plan.thumbnails))
                            .on_click(cx.listener(|view, _, _, cx| {
                                view.plan.thumbnails = !view.plan.thumbnails;
                                cx.notify();
                            })),
                    )
                })
                .child(row().mt(px(18.)).child(self.button(&text.ready, cx))),
            Page::Working => {
                let age = self.since.elapsed().as_secs_f32();
                let last = text.lines.len() - 1;
                let line = if self.shown > 0.86 {
                    last
                } else {
                    (age / LINE_TIME) as usize % last
                };
                // Every line rises in; a new one starts from nothing.
                let fresh = if line == last {
                    1.
                } else {
                    ease((age % LINE_TIME) / 0.35)
                        * (1. - ((age % LINE_TIME) - LINE_TIME + 0.16).max(0.) / 0.16)
                };
                block
                    .w(px(560.))
                    .child(
                        div().h(px(92.)).flex().items_end().child(
                            self.heading(&text.lines[line], 36.)
                                .opacity(fresh.clamp(0., 1.))
                                .relative()
                                .top(px(10. * (1. - fresh.clamp(0., 1.)))),
                        ),
                    )
                    .child(
                        div()
                            .mt(px(12.))
                            .text_size(px(20.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(0xff5148))
                            .child(format!("{}%", (self.shown * 100.).round() as u32)),
                    )
            }
            Page::Done => block
                .child(self.heading(&text.done, 50.))
                .child(
                    self.small(if self.plan.default_player {
                        &text.done_default
                    } else {
                        &text.done_sub
                    })
                    .mt(px(14.)),
                )
                .child(
                    row().child(self.button(&text.watch, cx)).child(
                        self.quiet_button("default", &text.default_player)
                            .on_click(cx.listener(|view, _, _, _| {
                                view.asked = true;
                                let _ = engine::choose_default_player(&view.plan);
                            })),
                    ),
                ),
            Page::Failed => block
                .child(self.heading(&text.failed, 50.))
                .child(self.small(&text.failed_sub).mt(px(14.)))
                .child(row().child(self.button(&text.retry, cx))),
        }
    }

    fn top(&self) -> Div {
        let button = |id: &'static str, sign: &'static str, area| {
            div()
                .id(id)
                .w(px(46.))
                .h(px(38.))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(10.))
                .font_family("Segoe Fluent Icons")
                .font_fallbacks_mdl2()
                .text_color(rgb(MUTED))
                .hover(move |el| {
                    el.text_color(rgb(0xffffff)).bg(if id == "close" {
                        rgb(RED)
                    } else {
                        rgba(0xffffff1a)
                    })
                })
                .window_control_area(area)
                .child(sign)
        };
        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(38.))
            .flex()
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .window_control_area(WindowControlArea::Drag),
            )
            .child(button("minimize", "\u{e921}", WindowControlArea::Min))
            .child(
                button("close", "\u{e8bb}", WindowControlArea::Close)
                    .when(self.page == Page::Working, |el| el.opacity(0.35)),
            )
    }

    fn bottom(&self) -> Div {
        div()
            .absolute()
            .left(px(EDGE))
            .right(px(30.))
            .bottom(px(20.))
            .flex()
            .items_center()
            .justify_between()
            .text_size(px(12.5))
            .text_color(rgb(FAINT))
            .child(concat!("Sassy Player ", env!("CARGO_PKG_VERSION")))
            .child(
                // The name turns red and the closing credit fades in when you find it.
                div()
                    .id("credit")
                    .group("credit")
                    .flex()
                    .gap(px(8.))
                    .child(
                        div()
                            .opacity(0.)
                            .group_hover("credit", |el| el.opacity(1.))
                            .child(format!("{}  ·", self.text.credit_more)),
                    )
                    .child(
                        div()
                            .group_hover("credit", |el| el.text_color(rgb(0xff5148)))
                            .child(self.text.credit.clone()),
                    ),
            )
    }
}

trait IconFont: Styled + Sized {
    /// Windows 10 has the same signs in an older font.
    fn font_fallbacks_mdl2(mut self) -> Self {
        self.text_style().font_fallbacks = Some(gpui::FontFallbacks::from_fonts(vec![
            "Segoe MDL2 Assets".into(),
        ]));
        self
    }
}
impl<T: Styled> IconFont for T {}

fn play_sign() -> impl IntoElement {
    canvas(
        |_, _, _| {},
        |bounds, _, window, _| {
            let mut path = gpui::PathBuilder::fill();
            path.move_to(point(bounds.left() + px(2.), bounds.top()));
            path.line_to(point(bounds.right(), bounds.center().y));
            path.line_to(point(bounds.left() + px(2.), bounds.bottom()));
            path.close();
            if let Ok(path) = path.build() {
                window.paint_path(path, rgb(0xffffff));
            }
        },
    )
    .w(px(13.))
    .h(px(14.))
}

fn card() -> Div {
    div()
        .w_full()
        .px(px(16.))
        .py(px(11.))
        .flex()
        .items_center()
        .gap(px(14.))
        .rounded(px(14.))
        .border_1()
        .border_color(rgba(0xffffff14))
        .bg(rgb(0x18171d))
}

fn label(title: &str, more: &str) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .child(
            div()
                .text_size(px(14.5))
                .text_color(rgb(TEXT))
                .child(title.to_owned()),
        )
        .child(
            div()
                .mt(px(2.))
                .text_size(px(12.5))
                .text_color(rgb(FAINT))
                .truncate()
                .child(more.to_owned()),
        )
}

fn tick(on: bool) -> Div {
    let square = div()
        .size(px(19.))
        .flex_none()
        .rounded(px(6.))
        .border_1()
        .border_color(if on { rgb(RED) } else { rgba(0xffffff4d) })
        .bg(if on { rgb(RED) } else { rgba(0xffffff0d) });
    if !on {
        return square;
    }
    square.child(
        canvas(
            |_, _, _| {},
            |bounds, _, window, _| {
                let at = |x: f32, y: f32| point(bounds.left() + px(x), bounds.top() + px(y));
                let mut path = gpui::PathBuilder::stroke(px(2.));
                path.move_to(at(4.2, 8.8));
                path.line_to(at(7.4, 12.));
                path.line_to(at(13., 5.6));
                if let Ok(path) = path.build() {
                    window.paint_path(path, rgb(0xffffff));
                }
            },
        )
        .size_full(),
    )
}

fn switch(on: bool) -> Div {
    div()
        .w(px(42.))
        .h(px(24.))
        .p(px(3.))
        .flex()
        .flex_none()
        .rounded_full()
        .bg(if on { rgb(RED) } else { rgba(0xffffff2e) })
        .when(on, |el| el.justify_end())
        .child(div().size(px(18.)).rounded_full().bg(rgb(0xffffff)))
}

impl Render for Setup {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.focus.is_focused(window) {
            self.focus.focus(window, cx);
        }
        self.step(cx);
        window.request_animation_frame();
        let time = if self.calm {
            0.
        } else {
            self.born.elapsed().as_secs_f32()
        };
        let age = self.since.elapsed().as_secs_f32();
        let enter = ease(age / 0.55);
        let (place, wide) = self.logo_place(time);
        // The logo pops a little when the work is done.
        let pop = if self.page == Page::Done && !self.calm {
            1. + 0.12 * (-3.5 * age).exp() * (age * 11.).sin()
        } else {
            1.
        };
        let wide = wide * pop * ease(self.born.elapsed().as_secs_f32() / 0.7).max(0.01);
        let head = match self.page {
            Page::Welcome | Page::Options | Page::Failed => glide(-260., self.head(), self.ride),
            Page::Working => glide(-260., self.head(), self.ride),
            Page::Done => glide(WIDTH + 40., self.head(), self.ride),
        };
        let picture = Scene {
            time,
            head,
            glow: place,
            // It bursts when the logo has landed.
            party: (self.page == Page::Done && !self.calm && age > 0.32).then_some(age - 0.32),
        };
        div()
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(rgb(0x0b0a0e))
            .font_family("Segoe UI")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| picture.paint(bounds, window),
                )
                .absolute()
                .size_full(),
            )
            .child(
                div()
                    .absolute()
                    .left(px(place.x - wide / 2.))
                    .top(px(place.y - wide / 2.))
                    .size(px(wide))
                    .rounded(px(wide * 0.23))
                    .shadow(vec![gpui::BoxShadow {
                        color: with_alpha(0x000000, 0.45).into(),
                        offset: point(px(0.), px(wide * 0.07)),
                        blur_radius: px(wide * 0.2),
                        spread_radius: px(-wide * 0.06),
                        inset: false,
                    }])
                    .child(img(self.logo.clone()).size_full()),
            )
            .child(
                div()
                    .absolute()
                    .left(px(EDGE))
                    .top(px(if self.page == Page::Options { 62. } else { 92. }))
                    .opacity(enter)
                    .child(self.page(cx).relative().top(px(if self.calm {
                        0.
                    } else {
                        16. * (1. - enter)
                    }))),
            )
            .child(
                canvas(
                    |_, _, _| {},
                    |bounds, _, window, _| scene::frame(bounds, window),
                )
                .absolute()
                .size_full(),
            )
            .child(self.bottom())
            .child(self.top())
    }
}
