//! How the picture is placed in the window: aspect ratio, rotation, zoom and
//! pan. Everything is undone when another video opens.
use anyhow::Result;
use libmpv2::Mpv;

use super::Controller;

/// Offered in this order by the shortcut. Zero keeps the video's own shape.
pub(in crate::player) const ASPECTS: [(&str, f64); 6] = [
    ("", 0.),
    ("16:9", 16. / 9.),
    ("4:3", 4. / 3.),
    ("21:9", 64. / 27.),
    ("1:1", 1.),
    ("9:16", 9. / 16.),
];

/// Zoom is a power of two, as in mpv: 1 doubles the size.
const MIN_ZOOM: f64 = -1.;
const MAX_ZOOM: f64 = 3.;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(in crate::player) struct Geometry {
    pub aspect: usize,
    /// Clockwise, in quarter turns.
    pub turns: u8,
    pub zoom: f64,
    /// Offset of the picture in fractions of its own scaled size.
    pub pan: [f64; 2],
}

/// The window and the unzoomed picture inside it, in the same unit.
#[derive(Clone, Copy, Debug)]
pub(in crate::player) struct Stage {
    pub window: [f64; 2],
    pub aspect: f64,
    pub fill: bool,
}

impl Stage {
    fn picture(&self, zoom: f64) -> [f64; 2] {
        let [width, height] = self.window;
        let wide = width / height > self.aspect;
        // Fit shows everything, fill covers the window.
        let fitted = if wide != self.fill {
            [height * self.aspect, height]
        } else {
            [width, width / self.aspect]
        };
        fitted.map(|side| side * zoom.exp2())
    }

    fn valid(&self) -> bool {
        self.window
            .iter()
            .all(|side| side.is_finite() && *side > 0.)
            && self.aspect.is_finite()
            && self.aspect > 0.
    }
}

impl Geometry {
    pub fn zoomed(&self) -> bool {
        self.zoom.abs() > 0.001
    }

    pub fn percent(&self) -> i64 {
        (self.zoom.exp2() * 100.).round() as i64
    }

    pub fn degrees(&self) -> i64 {
        i64::from(self.turns) * 90
    }

    /// Never drag the picture past its own edge.
    fn hold(&mut self, stage: Stage) {
        let picture = stage.picture(self.zoom);
        for axis in 0..2 {
            let limit = ((picture[axis] - stage.window[axis]) / 2. / picture[axis]).max(0.);
            self.pan[axis] = self.pan[axis].clamp(-limit, limit);
        }
    }

    /// Zoom while the point under the cursor stays where it is. `at` is
    /// measured from the centre of the window.
    pub fn zoom_at(&mut self, delta: f64, at: [f64; 2], stage: Stage) {
        if !stage.valid() || !delta.is_finite() {
            return;
        }
        let before = stage.picture(self.zoom);
        let mut zoom = (self.zoom + delta).clamp(MIN_ZOOM, MAX_ZOOM);
        // Make the original size easy to hit from either side.
        if zoom.abs() < delta.abs() / 2. || (self.zoom * zoom) < 0. {
            zoom = 0.;
        }
        self.zoom = zoom;
        let after = stage.picture(self.zoom);
        for axis in 0..2 {
            let content = (at[axis] - self.pan[axis] * before[axis]) / before[axis];
            self.pan[axis] = (at[axis] - content * after[axis]) / after[axis];
        }
        self.hold(stage);
    }

    pub fn drag(&mut self, delta: [f64; 2], stage: Stage) {
        if !stage.valid() || delta.iter().any(|d| !d.is_finite()) {
            return;
        }
        let picture = stage.picture(self.zoom);
        for axis in 0..2 {
            self.pan[axis] += delta[axis] / picture[axis];
        }
        self.hold(stage);
    }
}

impl Controller {
    pub(in crate::player) fn set_geometry(&mut self, next: Geometry) -> Result<()> {
        let before = std::mem::replace(&mut self.ui.geometry, next);
        if let Some(mpv) = self.mpv.clone() {
            apply(&mpv, before, next)?;
        }
        if (before.aspect, before.turns) != (next.aspect, next.turns) {
            // The new shape arrives with the next decoded frame.
            self.shape_due = Some(std::time::Instant::now() + std::time::Duration::from_secs(1));
        }
        Ok(())
    }
}

fn apply(mpv: &Mpv, before: Geometry, next: Geometry) -> libmpv2::Result<()> {
    if before.aspect != next.aspect {
        // -1 returns to the shape stored in the file.
        let ratio = ASPECTS[next.aspect].1;
        mpv.set_property(
            "video-aspect-override",
            if ratio > 0. { ratio } else { -1. },
        )?;
    }
    if before.turns != next.turns {
        mpv.set_property("video-rotate", next.degrees())?;
    }
    if before.zoom != next.zoom {
        mpv.set_property("video-zoom", next.zoom)?;
    }
    for (axis, name) in ["video-pan-x", "video-pan-y"].into_iter().enumerate() {
        if before.pan[axis] != next.pan[axis] {
            mpv.set_property(name, next.pan[axis])?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const STAGE: Stage = Stage {
        window: [1600., 900.],
        aspect: 16. / 9.,
        fill: false,
    };

    #[test]
    fn zooming_keeps_the_point_under_the_cursor() {
        let mut view = Geometry::default();
        view.zoom_at(1., [400., -200.], STAGE);
        assert_eq!(view.percent(), 200);
        // The point was a quarter of the way right of the centre.
        let picture = STAGE.picture(view.zoom);
        let content = (400. - view.pan[0] * picture[0]) / picture[0];
        assert!((content - 0.25).abs() < 1e-9);
        view.zoom_at(-1., [400., -200.], STAGE);
        assert_eq!(view, Geometry::default());
    }

    #[test]
    fn panning_stops_at_the_edge_and_needs_a_larger_picture() {
        let mut view = Geometry::default();
        view.drag([500., 0.], STAGE);
        assert_eq!(view.pan, [0., 0.]);
        view.zoom_at(1., [0., 0.], STAGE);
        view.drag([1e6, -1e6], STAGE);
        assert_eq!(view.pan, [0.25, -0.25]);
        // An upright video at double size still fits across a wide window.
        let tall = Stage {
            aspect: 9. / 16.,
            ..STAGE
        };
        view.drag([300., 0.], tall);
        assert_eq!(view.pan[0], 0.);
    }

    #[test]
    fn zoom_is_bounded_and_stops_at_the_original_size() {
        let mut view = Geometry::default();
        for _ in 0..100 {
            view.zoom_at(0.1, [0., 0.], STAGE);
        }
        assert_eq!(view.zoom, MAX_ZOOM);
        view.zoom = 0.04;
        view.zoom_at(-0.1, [0., 0.], STAGE);
        assert_eq!(view.zoom, 0.);
        view.zoom_at(f64::NAN, [0., 0.], STAGE);
        assert_eq!(view.zoom, 0.);
        for _ in 0..100 {
            view.zoom_at(-0.1, [0., 0.], STAGE);
        }
        assert_eq!(view.zoom, MIN_ZOOM);
    }
}
