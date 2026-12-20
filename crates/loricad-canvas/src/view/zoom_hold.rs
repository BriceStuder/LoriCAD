//! A zoom that waits for its picture (`ZoomShow::WhenReady`, the default). A
//! change of zoom (a wheel notch, a pinch, ZOOM, Zoom Previous, a double click
//! of the wheel) becomes a camera of its own, `Pending::to`; the view keeps
//! showing, picking and snapping through the camera it had, and the tiles are
//! made for the new one. When every tile on screen is made the view takes the
//! new camera, picture and pointer together, in one frame: no old picture
//! scaled, no fade and no tiles landing one by one. A burst of notches moves
//! `to` again and waits once; a pan while waiting moves both cameras.
//!
//! The view changes at once instead when nothing is drawn from tiles (a small
//! drawing, the cache off, a sheet), when there is no picture of the camera
//! shown to keep (the tiles were let go over the memory limit, or were never
//! all made), and after [`MOST`], so that a stuck tile cannot hold the view. A
//! turn is not waited for: it would wait at every step of a drag.

use std::time::{Duration, Instant};

use egui::emath::TSTransform;
use egui::{Context, Painter, Pos2, Rect, Vec2};
use loricad_core::Document;

use super::{Space, View};
use crate::camera::Camera;
use crate::layer_cache::{Slot, TileStore, ZoomShow};

/// The longest a zoom waits for its picture.
const MOST: Duration = Duration::from_secs(2);

/// A zoom made but not yet shown.
#[derive(Clone, Copy, Debug)]
struct Pending {
    /// The camera the view will show once its picture is made.
    to: Camera,
    /// The camera shown (moved by pans since the wait began).
    from: Camera,
    since: Instant,
}

/// What the view knows of a zoom that waits.
#[derive(Default)]
pub(super) struct Hold {
    pending: Option<Pending>,
    /// The camera shown at the end of the last frame.
    last: Option<Camera>,
}

fn same_turn(a: &Camera, b: &Camera) -> bool {
    a.twist.to_bits() == b.twist.to_bits()
}

impl View {
    /// Zoom about `pos` by `factor`: the camera shown, or while a zoom waits,
    /// the camera it waits for (see `land_zoom`).
    pub fn zoom_by(&mut self, pos: Pos2, rect: Rect, factor: f64) {
        match &mut self.zoom_hold.pending {
            Some(pending) => pending.to.zoom_at(pos, rect, factor),
            None => self.camera.zoom_at(pos, rect, factor),
        }
    }

    /// Pan by `delta` screen points: the camera shown and the one waited for.
    pub(crate) fn pan_pixels(&mut self, delta: Vec2) {
        self.camera.pan_by_pixels(delta);
        if let Some(pending) = &mut self.zoom_hold.pending {
            pending.to.pan_by_pixels(delta);
            pending.from = self.camera;
        }
    }

    /// Whether the tiles of `slot` are made for a zoom not yet shown.
    pub(super) fn holding(&self, slot: Slot) -> bool {
        slot == Slot::Model && self.zoom_hold.pending.is_some()
    }

    /// The camera the tiles of `slot` are made for: the one a zoom waits for,
    /// else the one shown.
    pub(super) fn tile_camera(&self, slot: Slot) -> Camera {
        match self.zoom_hold.pending {
            Some(p) if slot == Slot::Model => p.to,
            _ => self.camera,
        }
    }

    /// The drawing's token, when a zoom waits for its picture: it is drawn
    /// from tiles, in the model tab, and the setting says so.
    fn waits_for_tiles(&self, document: &Document) -> Option<(u64, u64)> {
        let config = self.cache_config;
        let waits = self.space == Space::Model && config.zoom == ZoomShow::WhenReady;
        // The GPU draws every frame at its own camera: nothing to wait for.
        let waits = waits && !self.gpu_draws();
        let wanted = config.wants(document.objects().len());
        self.document_token.filter(|_| waits && wanted)
    }

    /// Make a change of zoom since the last frame wait for its picture, and
    /// show the zoom waited for once its picture is made (or it can wait no
    /// more). Called each frame after the view's input is read, before
    /// anything uses the camera.
    pub(super) fn land_zoom(&mut self, ctx: &Context, rect: Rect, document: &Document) {
        let token = self.waits_for_tiles(document);
        let (last, camera) = (self.zoom_hold.last, self.camera);
        let hold = &mut self.zoom_hold;
        match (hold.pending.as_mut(), last) {
            // Set again while waiting (ZOOM during a wait): wait for that.
            (Some(p), _) if camera != p.from && same_turn(&camera, &p.from) => {
                p.to = camera;
                self.camera = p.from;
            }
            (Some(p), _) if camera != p.from => hold.pending = None,
            (None, Some(last))
                if token.is_some()
                    && camera.zoom.to_bits() != last.zoom.to_bits()
                    && same_turn(&camera, &last) =>
            {
                hold.pending = Some(Pending {
                    to: camera,
                    from: last,
                    since: Instant::now(),
                });
                self.camera = last;
            }
            _ => {}
        }
        if let Some(pending) = self.zoom_hold.pending {
            let land = match token {
                Some(token) => {
                    let mut stores = self.tile_stores.borrow_mut();
                    self.take_tiles(&mut stores);
                    let model: Vec<&TileStore> = stores.in_slot(Slot::Model).collect();
                    let ready = model.iter().all(|s| s.ready_for(&pending.to, rect, token));
                    let held = model.iter().all(|s| s.held_picture(&self.camera).is_some());
                    ready || !held || pending.since.elapsed() >= MOST
                }
                None => true,
            };
            if land {
                self.camera = pending.to;
                self.zoom_hold.pending = None;
            } else {
                ctx.request_repaint_after(MOST.saturating_sub(pending.since.elapsed()));
            }
        }
        self.zoom_hold.last = Some(self.camera);
    }

    /// The picture of the camera shown, while a zoom waits: its tiles on
    /// screen drawn as they were before the zoom (moved only, at full
    /// strength, in the same order). True if there was one to draw.
    pub(super) fn draw_held(&self, painter: &Painter, rect: Rect, store: &TileStore) -> bool {
        let Some(held) = store.held_picture(&self.camera) else {
            return false;
        };
        let by = held.shift(&self.camera, rect);
        let shown = rect.intersect(painter.clip_rect());
        for c in held.wanted(&self.camera, rect, shown).visible {
            let place = held.rect_of(c).translate(by);
            if let Some(image) = held.entry(c).and_then(|e| e.image.as_ref()) {
                let clipped = painter.with_clip_rect(place.intersect(painter.clip_rect()));
                image.draw(&clipped, Some(TSTransform::from_translation(by)), 1.0);
            }
        }
        true
    }
}
