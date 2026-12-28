//! The small window of picture in picture. It floats above other programs in
//! the corner of the screen and returns to exactly where it was.
use gpui::{Pixels, Size, Window, px, size};

/// About a tenth of a full HD screen, whatever the shape of the video.
const AREA: f32 = 420. * 236.;
const LONGEST: f32 = 460.;
const SHORTEST: f32 = 150.;
#[cfg(windows)]
const MARGIN: f32 = 18.;
/// The shorter side while resizing. Play and the timeline still fit.
#[cfg(windows)]
const SMALLEST: f32 = 130.;

/// Every size of the small window has the shape of the video.
fn shape(aspect: f64) -> f64 {
    aspect.clamp(0.3, 4.)
}

/// Very long shapes stop at a usable window and keep their margins.
pub(in crate::player) fn holds(aspect: f64) -> bool {
    shape(aspect) == aspect
}

/// Correct the frame Windows suggests while an edge or a corner is dragged.
/// `edges` are the dragged sides, `fixed` the sides that stay put when a drag
/// only decides the other direction. All lengths are pixels of the screen.
#[cfg(any(windows, test))]
struct Shaping {
    aspect: f64,
    frame: [i32; 2],
    shortest: f64,
    longest: [f64; 2],
}

#[cfg(any(windows, test))]
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
struct Sides {
    left: bool,
    right: bool,
    top: bool,
    bottom: bool,
}

#[cfg(any(windows, test))]
impl Shaping {
    fn size(&self, width: f64, height: f64, dragged: Sides) -> [i32; 2] {
        let a = self.aspect;
        let sideways = dragged.left || dragged.right;
        let upright = dragged.top || dragged.bottom;
        let wanted = match (sideways, upright) {
            (true, false) => width / a,
            (false, true) => height,
            // The nearest size on the diagonal follows the pointer smoothly.
            _ => (width * a + height) / (a * a + 1.),
        };
        let least = self.shortest / a.min(1.);
        let most = self.longest[1].min(self.longest[0] / a).max(least);
        let height = wanted.clamp(least, most);
        [(height * a).round() as i32, height.round() as i32]
    }

    /// `rect` is left, top, right, bottom.
    fn apply(&self, rect: [i32; 4], dragged: Sides, fixed: Sides) -> [i32; 4] {
        let [left, top, right, bottom] = rect;
        let [width, height] = self.size(
            f64::from(right - left - self.frame[0]),
            f64::from(bottom - top - self.frame[1]),
            dragged,
        );
        let (width, height) = (width + self.frame[0], height + self.frame[1]);
        let from_right = dragged.left || !dragged.right && fixed.right;
        let from_bottom = dragged.top || !dragged.bottom && fixed.bottom;
        let left = if from_right { right - width } else { left };
        let top = if from_bottom { bottom - height } else { top };
        [left, top, left + width, top + height]
    }
}

fn picture_size(aspect: f64, area: f32) -> Size<Pixels> {
    let aspect = shape(aspect) as f32;
    let width = (area * aspect).sqrt();
    let height = width / aspect;
    let scale = (LONGEST / width.max(height))
        .min(1.)
        .max(SHORTEST / width.min(height));
    size(px((width * scale).round()), px((height * scale).round()))
}

#[cfg(windows)]
mod native {
    use std::cell::Cell;

    use windows_sys::Win32::{
        Foundation::{HWND, RECT},
        Graphics::Gdi::{
            GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
        },
        UI::WindowsAndMessaging::{
            GetClientRect, GetWindowPlacement, GetWindowRect, HWND_NOTOPMOST, HWND_TOPMOST,
            IsZoomed, MINMAXINFO, SW_RESTORE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
            SetWindowPlacement, SetWindowPos, ShowWindow, WINDOWPLACEMENT, WMSZ_BOTTOM,
            WMSZ_BOTTOMLEFT, WMSZ_BOTTOMRIGHT, WMSZ_LEFT, WMSZ_RIGHT, WMSZ_TOP, WMSZ_TOPLEFT,
            WMSZ_TOPRIGHT,
        },
    };

    use super::*;
    use crate::player::hwnd;

    thread_local! {
        /// Shape and display scale of the small window while it is open.
        static SMALL: Cell<Option<(f64, f32)>> = const { Cell::new(None) };
        /// The screen corner the window leans on. Known for a whole drag, so
        /// it cannot jump to the other side halfway.
        static FIXED: Cell<Sides> = const {
            Cell::new(Sides {
                left: false,
                right: false,
                top: false,
                bottom: false,
            })
        };
    }

    /// A drag of the frame begins.
    pub(in crate::player::window_layout) fn resize_started(handle: HWND) {
        let mut now = RECT::default();
        let known = unsafe { GetWindowRect(handle, &mut now) } != 0;
        if let Some(work) = work_area(handle).filter(|_| known) {
            FIXED.set(nearest(&now, &work));
        }
    }

    fn nearest(now: &RECT, work: &RECT) -> Sides {
        Sides {
            right: now.left + now.right > work.left + work.right,
            bottom: now.top + now.bottom > work.top + work.bottom,
            ..Sides::default()
        }
    }

    /// Returns whether the suggested frame was changed.
    pub(in crate::player::window_layout) unsafe fn keep_shape(
        handle: HWND,
        edge: u32,
        rect: *mut RECT,
    ) -> bool {
        let Some((aspect, scale)) = SMALL.get() else {
            return false;
        };
        let (Some(work), false) = (work_area(handle), rect.is_null()) else {
            return false;
        };
        let any = |edges: [u32; 3]| edges.contains(&edge);
        let dragged = Sides {
            left: any([WMSZ_LEFT, WMSZ_TOPLEFT, WMSZ_BOTTOMLEFT]),
            right: any([WMSZ_RIGHT, WMSZ_TOPRIGHT, WMSZ_BOTTOMRIGHT]),
            top: any([WMSZ_TOP, WMSZ_TOPLEFT, WMSZ_TOPRIGHT]),
            bottom: any([WMSZ_BOTTOM, WMSZ_BOTTOMLEFT, WMSZ_BOTTOMRIGHT]),
        };
        let shaping = Shaping {
            aspect,
            frame: frame(handle),
            shortest: f64::from(SMALLEST * scale),
            longest: [work.right - work.left, work.bottom - work.top].map(f64::from),
        };
        let rect = unsafe { &mut *rect };
        [rect.left, rect.top, rect.right, rect.bottom] = shaping.apply(
            [rect.left, rect.top, rect.right, rect.bottom],
            dragged,
            FIXED.get(),
        );
        true
    }

    /// The invisible resize border belongs to the window but shows no video.
    fn frame(handle: HWND) -> [i32; 2] {
        let (mut outer, mut inner) = (RECT::default(), RECT::default());
        let known = unsafe {
            GetWindowRect(handle, &mut outer) != 0 && GetClientRect(handle, &mut inner) != 0
        };
        if !known {
            return [0; 2];
        }
        [
            outer.right - outer.left - inner.right,
            outer.bottom - outer.top - inner.bottom,
        ]
    }

    fn work_area(handle: HWND) -> Option<RECT> {
        let mut monitor = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let known = unsafe {
            GetMonitorInfoW(
                MonitorFromWindow(handle, MONITOR_DEFAULTTONEAREST),
                &mut monitor,
            )
        };
        (known != 0).then_some(monitor.rcWork)
    }

    /// Called after the regular minimum was stored in the message.
    pub(in crate::player::window_layout) unsafe fn allow_small_window(info: *mut MINMAXINFO) {
        if SMALL.get().is_some() && !info.is_null() {
            unsafe {
                (*info).ptMinTrackSize = windows_sys::Win32::Foundation::POINT { x: 100, y: 100 }
            };
        }
    }

    #[derive(Clone, Copy)]
    pub(in crate::player) struct Floating {
        handle: HWND,
        saved: WINDOWPLACEMENT,
        topmost: bool,
        scale: f32,
    }

    /// Window calls dispatch messages at once, so none of these may run
    /// while the view is being updated.
    impl Floating {
        pub(in crate::player) fn new(window: &Window, topmost: bool) -> Option<Self> {
            let handle = hwnd(window).ok()? as HWND;
            let mut saved = WINDOWPLACEMENT {
                length: size_of::<WINDOWPLACEMENT>() as u32,
                ..Default::default()
            };
            (unsafe { GetWindowPlacement(handle, &mut saved) } != 0).then_some(Self {
                handle,
                saved,
                topmost,
                scale: window.scale_factor(),
            })
        }

        pub(in crate::player) fn topmost(&self) -> bool {
            self.topmost
        }

        pub(in crate::player) fn enter(&self, aspect: f64) {
            SMALL.set(Some((shape(aspect), self.scale)));
            unsafe {
                if IsZoomed(self.handle) != 0 {
                    ShowWindow(self.handle, SW_RESTORE);
                }
            }
            if let Some(work) = work_area(self.handle) {
                let side = |length: Pixels| (f32::from(length) * self.scale).round() as i32;
                let wanted = picture_size(aspect, AREA);
                let margin = (MARGIN * self.scale) as i32;
                let frame = frame(self.handle);
                let (width, height) = (
                    side(wanted.width) + frame[0],
                    side(wanted.height) + frame[1],
                );
                unsafe {
                    SetWindowPos(
                        self.handle,
                        HWND_TOPMOST,
                        work.right - width - margin,
                        work.bottom - height - margin,
                        width,
                        height,
                        SWP_NOACTIVATE,
                    );
                }
            }
        }

        /// The next video may have another shape. Keep the size the user
        /// chose and the nearest corner.
        pub(in crate::player) fn reshape(&self, aspect: f64) {
            SMALL.set(Some((shape(aspect), self.scale)));
            let mut now = RECT::default();
            let Some(work) = work_area(self.handle) else {
                return;
            };
            if unsafe { GetWindowRect(self.handle, &mut now) } == 0 {
                return;
            }
            let (width, height) = (now.right - now.left, now.bottom - now.top);
            let frame = frame(self.handle);
            let area =
                (width - frame[0]) as f32 * (height - frame[1]) as f32 / (self.scale * self.scale);
            let wanted = picture_size(aspect, area);
            let next = [(wanted.width, frame[0]), (wanted.height, frame[1])]
                .map(|(length, edge)| (f32::from(length) * self.scale).round() as i32 + edge);
            let near = nearest(&now, &work);
            let x = if near.right {
                now.right - next[0]
            } else {
                now.left
            };
            let y = if near.bottom {
                now.bottom - next[1]
            } else {
                now.top
            };
            unsafe {
                SetWindowPos(
                    self.handle,
                    std::ptr::null_mut(),
                    x.max(work.left),
                    y.max(work.top),
                    next[0],
                    next[1],
                    SWP_NOACTIVATE | SWP_NOZORDER,
                );
            }
        }

        pub(in crate::player) fn leave(&self) {
            SMALL.set(None);
            unsafe {
                if !self.topmost {
                    SetWindowPos(
                        self.handle,
                        HWND_NOTOPMOST,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
                    );
                }
                SetWindowPlacement(self.handle, &self.saved);
            }
        }
    }
}

#[cfg(windows)]
pub(in crate::player) use native::*;

/// Other desktops decide the position themselves.
#[cfg(unix)]
#[derive(Clone, Copy)]
pub(in crate::player) struct Floating {
    saved: Size<Pixels>,
    topmost: bool,
}

#[cfg(unix)]
impl Floating {
    pub(in crate::player) fn new(window: &Window, topmost: bool) -> Option<Self> {
        Some(Self {
            saved: window.viewport_size(),
            topmost,
        })
    }

    pub(in crate::player) fn topmost(&self) -> bool {
        self.topmost
    }

    pub(in crate::player) fn enter(&self, aspect: f64, window: &mut Window) {
        window.resize(picture_size(aspect, AREA));
        let _ = crate::player::unix_window::set_above(window, true);
    }

    pub(in crate::player) fn reshape(&self, aspect: f64, window: &mut Window) {
        let now = window.viewport_size();
        window.resize(picture_size(
            aspect,
            f32::from(now.width) * f32::from(now.height),
        ));
    }

    pub(in crate::player) fn leave(&self, window: &mut Window) {
        window.resize(self.saved);
        let _ = crate::player::unix_window::set_above(window, self.topmost);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHAPING: Shaping = Shaping {
        aspect: 16. / 9.,
        frame: [16, 9],
        shortest: 160.,
        longest: [1920., 1040.],
    };

    fn ratio(rect: [i32; 4]) -> f64 {
        f64::from(rect[2] - rect[0] - 16) / f64::from(rect[3] - rect[1] - 9)
    }

    #[test]
    fn dragging_any_side_keeps_the_shape_and_the_opposite_side() {
        let start = [1000, 500, 1656, 869];
        let fixed = Sides {
            right: true,
            bottom: true,
            ..Default::default()
        };
        for side in 1..16u8 {
            let dragged = Sides {
                left: side & 1 != 0,
                right: side & 2 != 0,
                top: side & 4 != 0,
                bottom: side & 8 != 0,
            };
            if dragged.left && dragged.right || dragged.top && dragged.bottom {
                continue;
            }
            for by in -400..400 {
                let mut rect = start;
                rect[0] += by * i32::from(dragged.left);
                rect[1] += by / 3 * i32::from(dragged.top);
                rect[2] += by * i32::from(dragged.right);
                rect[3] += by / 3 * i32::from(dragged.bottom);
                let now = SHAPING.apply(rect, dragged, fixed);
                assert!((ratio(now) - SHAPING.aspect).abs() < 0.012, "{now:?}");
                let held = if dragged.right { 0 } else { 2 };
                assert_eq!(now[held], start[held]);
                let held = if dragged.bottom { 1 } else { 3 };
                assert_eq!(now[held], start[held]);
            }
        }
    }

    #[test]
    fn the_small_window_stops_at_a_usable_size_and_at_the_screen() {
        let dragged = Sides {
            right: true,
            bottom: true,
            ..Default::default()
        };
        for aspect in [0.3, 0.5625, 1., 1.778, 4.] {
            let shaping = Shaping { aspect, ..SHAPING };
            let [width, height] = shaping.size(5., 5., dragged);
            assert_eq!(width.min(height), 160);
            let [width, height] = shaping.size(9000., 9000., dragged);
            assert!(width <= 1920 && height <= 1040);
            assert!(width == 1920 || height == 1040);
        }
    }

    #[test]
    fn every_shape_gets_a_small_window_of_similar_area() {
        assert_eq!(picture_size(16. / 9., AREA), size(px(420.), px(236.)));
        let upright = picture_size(9. / 16., AREA);
        assert_eq!(upright, size(px(236.), px(420.)));
        let wide = picture_size(3.5, AREA);
        assert!(wide.width <= px(530.) && wide.height >= px(150.));
        // Reshaping back and forth keeps the size the user chose.
        let area = f32::from(upright.width) * f32::from(upright.height);
        assert_eq!(picture_size(16. / 9., area), size(px(420.), px(236.)));
    }
}
