//! Remembers where the buttons of the player bar are, so a menu can open right
//! above the button that belongs to it.
use std::{cell::RefCell, collections::HashMap, rc::Rc};

use gpui::{IntoElement, Pixels, SharedString, Window, canvas, prelude::*, px};

use super::PlayerView;
use crate::player::{toolbar::NativePlaybackControl, window_layout::COMPACT_WIDTH};

pub(in crate::player) const MORE: &str = "more-playback-controls";
/// Width of the playlist, which keeps its place at the right.
pub(in crate::player) const PLAYLIST_WIDTH: f32 = 396.;

pub(super) type Spots = Rc<RefCell<HashMap<SharedString, f32>>>;

pub(in crate::player) fn panel_edge(width: Pixels) -> f32 {
    if width < COMPACT_WIDTH { 10. } else { 24. }
}

/// Left edge of a menu that is centred on `button` and stays inside the window.
fn above(button: Option<f32>, width: f32, edge: f32, viewport: f32, playlist: bool) -> f32 {
    let mut end = viewport - edge;
    if playlist {
        let free = end - PLAYLIST_WIDTH - 10.;
        // Without room beside the list, the menu opens over it.
        if free - width >= edge {
            end = free;
        }
    }
    let wanted = button.map_or(end - width, |centre| centre - width / 2.);
    wanted.min(end - width).max(edge)
}

impl PlayerView {
    pub(in crate::player) fn mark_spot(&self, id: impl Into<SharedString>) -> impl IntoElement {
        let (id, spots) = (id.into(), self.spots.clone());
        canvas(
            move |bounds, _, _| {
                spots.borrow_mut().insert(id, f32::from(bounds.center().x));
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full()
    }

    /// Where a menu of this width opens. A button that moved into More gives
    /// its place to the More button.
    pub(in crate::player) fn menu_left(&self, id: &str, width: Pixels, window: &Window) -> Pixels {
        let viewport = window.viewport_size().width;
        let layout = self.playback_toolbar_layout(viewport);
        let hidden =
            NativePlaybackControl::from_action(id).is_some_and(|control| !layout.holds(control));
        let spots = self.spots.borrow();
        let button = if hidden {
            spots.get(MORE).filter(|_| layout.has_overflow)
        } else {
            spots.get(id)
        };
        px(above(
            button.copied(),
            width.into(),
            panel_edge(viewport),
            viewport.into(),
            self.ui.playlist && viewport >= COMPACT_WIDTH,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menus_open_over_their_button_and_stay_in_the_window() {
        assert_eq!(above(Some(600.), 400., 24., 1200., false), 400.);
        assert_eq!(above(Some(1150.), 400., 24., 1200., false), 776.);
        assert_eq!(above(Some(40.), 400., 24., 1200., false), 24.);
        assert_eq!(above(None, 400., 24., 1200., false), 776.);
        // The playlist keeps its place.
        assert_eq!(above(Some(1150.), 400., 24., 1200., true), 370.);
        assert_eq!(above(Some(700.), 400., 24., 800., true), 376.);
        assert_eq!(above(Some(150.), 320., 10., 330., false), 10.);
    }
}
