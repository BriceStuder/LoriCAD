//! A zoom that waits for its picture (`ZoomShow::WhenReady`): the view keeps
//! the camera it shows until every tile on screen of the new one is made, and
//! meanwhile shows the picture it has, unscaled, rather than an old one scaled
//! or a mix of old and new tiles. What the store answers for that.

use egui::Rect;

use super::tiles::{Generation, TileStore};
use crate::camera::Camera;

/// A pan is a whole pixel when it is within this of a whole number.
const WHOLE: f32 = 1e-3;

impl Generation {
    /// Whether this generation's tiles show `camera`, drawn moved only (same
    /// zoom and turn); its pan may be any amount.
    pub(crate) fn shows(&self, camera: &Camera) -> bool {
        self.camera.zoom.to_bits() == camera.zoom.to_bits()
            && self.camera.twist.to_bits() == camera.twist.to_bits()
    }

    /// Whether every tile `camera` puts on `canvas` is made for the drawing as
    /// `token`, at a pan of whole pixels from the tiles' own.
    fn whole_for(&self, camera: &Camera, canvas: Rect, token: (u64, u64)) -> bool {
        let shift = self.shift(camera, canvas) * self.scale;
        let on_grid = [shift.x, shift.y]
            .iter()
            .all(|v| (v - v.round()).abs() < WHOLE);
        self.shows(camera)
            && self.rect.size() == canvas.size()
            && on_grid
            && self
                .wanted(camera, canvas, canvas)
                .visible
                .iter()
                .all(|c| self.entry(*c).is_some_and(|e| e.token == token))
    }
}

impl TileStore {
    /// Whether the picture for `camera` is all made, in the current
    /// generation or one made ahead of the zoom.
    pub fn ready_for(&self, camera: &Camera, canvas: Rect, token: (u64, u64)) -> bool {
        self.current
            .iter()
            .chain(&self.ahead)
            .any(|g| g.whole_for(camera, canvas, token))
    }

    /// The picture to show while a zoom waits: the generation, current or the
    /// one before, made for the camera still shown, if there is one.
    pub fn held_picture(&self, camera: &Camera) -> Option<&Generation> {
        self.current
            .iter()
            .chain(&self.previous)
            .find(|g| g.shows(camera) && g.entries().next().is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layer_cache::tiles_tests::{entry as made, key};
    use loricad_core::Point;

    fn canvas() -> Rect {
        Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600.0, 400.0))
    }

    fn camera(zoom: f64) -> Camera {
        Camera {
            center: Point::new(0.0, 0.0),
            zoom,
            twist: 0.0,
        }
    }

    #[test]
    fn a_zoom_is_ready_only_when_every_tile_on_screen_is_made() {
        let (shown, next) = (camera(1.0), camera(1.25));
        let mut store = TileStore {
            holding: true,
            ..Default::default()
        };
        store.sync(&key((1, 0), canvas(), &shown), &shown, canvas(), 1.0);
        let now = store.current().map(|g| g.id).unwrap_or_default();
        for c in store.wanted(&shown, canvas(), canvas()).visible {
            store.install(now, c, made((1, 0)));
        }
        let visible = store.wanted(&shown, canvas(), canvas()).visible;
        store.trim(&visible, &visible, (1, 0), usize::MAX);
        assert!(store.ready_for(&shown, canvas(), (1, 0)));
        assert!(!store.ready_for(&next, canvas(), (1, 0)), "no tiles yet");
        assert!(
            !store.ready_for(&shown, canvas(), (1, 1)),
            "made for another drawing"
        );

        store.sync(&key((1, 0), canvas(), &next), &next, canvas(), 1.0);
        let held = store.held_picture(&shown).map(|g| g.id);
        assert_eq!(held, Some(now), "the old picture is kept to show");
        let id = store.current().map(|g| g.id).unwrap_or_default();
        let visible = store.wanted(&next, canvas(), canvas()).visible;
        let (last, rest) = visible.split_last().expect("tiles on screen");
        for c in rest {
            store.install(id, *c, made((1, 0)));
        }
        assert!(!store.ready_for(&next, canvas(), (1, 0)), "one tile short");
        store.install(id, *last, made((1, 0)));
        assert!(store.ready_for(&next, canvas(), (1, 0)));
    }

    #[test]
    fn a_picture_made_ahead_counts_as_ready_and_the_shown_one_is_kept() {
        let (shown, next) = (camera(1.0), camera(1.25));
        let mut store = TileStore {
            holding: true,
            ..Default::default()
        };
        let k = key((1, 0), canvas(), &shown);
        store.sync(&k, &shown, canvas(), 1.0);
        let now = store.current().map(|g| g.id).unwrap_or_default();
        for c in store.wanted(&shown, canvas(), canvas()).visible {
            store.install(now, c, made((1, 0)));
        }
        let visible = store.wanted(&shown, canvas(), canvas()).visible;
        store.trim(&visible, &visible, (1, 0), usize::MAX);
        store.plan_ahead(&[next], &k, canvas(), 1.0);
        let ahead = store.ahead()[0].id;
        for c in store.ahead()[0].wanted(&next, canvas(), canvas()).visible {
            store.install(ahead, c, made((1, 0)));
        }
        assert!(store.ready_for(&next, canvas(), (1, 0)));
        store.sync(&key((1, 0), canvas(), &next), &next, canvas(), 1.0);
        assert_eq!(store.current().map(|g| g.id), Some(ahead));
        assert_eq!(
            store.held_picture(&shown).map(|g| g.id),
            Some(now),
            "while holding, the picture shown is not let go"
        );
    }
}
