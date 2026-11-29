//! Painting placed raster pictures: each as a textured mesh behind the
//! drawing's lines (a picture is something to draw over, as AutoCAD's
//! pictures are by default), from the textures the app keeps. The frame is
//! stroked with the other entities (`paint.rs`).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use egui::{Color32, Mesh, Pos2, Rect, Shape};
use opendraft_core::{
    Document, Entity, ImageEntity, LayerId, LayoutId, RasterImageDefId, NEUTRAL_LEVEL,
};

use super::*;
use crate::picture_mesh::PictureMesh;

/// What the app has for a picture's definition.
#[derive(Clone, Debug, PartialEq)]
pub enum ImageSlot {
    /// Being read; nothing to show yet.
    Loading,
    /// Ready to draw.
    Ready(egui::TextureId),
    /// Could not be shown, with the reason as the app words it.
    Failed(String),
}

/// Which texture a picture needs: its definition, with the brightness and
/// contrast it is shown at and whether its background is cleared (the file's
/// pixels are changed once for each combination). Fade is not here: it is a
/// colour on the mesh, so a texture serves every fade.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ImageKey {
    pub def: RasterImageDefId,
    pub brightness: u8,
    pub contrast: u8,
    pub transparent: bool,
}

impl ImageKey {
    /// The texture of `image` as it is shown.
    pub fn of(image: &ImageEntity) -> Self {
        Self {
            def: image.def,
            brightness: image.brightness,
            contrast: image.contrast,
            transparent: image.transparency,
        }
    }

    /// The same definition with no change to its pixels.
    pub fn plain(def: RasterImageDefId) -> Self {
        Self {
            def,
            brightness: NEUTRAL_LEVEL,
            contrast: NEUTRAL_LEVEL,
            transparent: false,
        }
    }

    pub fn is_plain(&self) -> bool {
        *self == Self::plain(self.def)
    }
}

/// What the app has, by picture.
pub type ImageSlots = Arc<HashMap<ImageKey, ImageSlot>>;

/// What a view keeps for its pictures.
#[derive(Default)]
pub(super) struct Pictures {
    /// The textures the app has ready, for this frame.
    images: ImageSlots,
    /// The definitions drawn since the app last asked.
    used: std::cell::RefCell<HashSet<ImageKey>>,
    meshes: std::cell::RefCell<crate::picture_mesh::PictureMeshes>,
}

impl View {
    /// The pictures the app has ready, for this frame.
    pub fn set_images(&mut self, images: ImageSlots) {
        self.pictures.images = images;
    }

    /// The definitions drawn since this was last asked, so the app can keep
    /// what is in use and let the rest go.
    pub fn take_used_images(&self) -> HashSet<ImageKey> {
        std::mem::take(&mut *self.pictures.used.borrow_mut())
    }

    /// The pictures of `space` that show in `rect`, behind everything else.
    pub(super) fn paint_pictures(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        document: &Document,
        space: Option<LayoutId>,
        frozen: &[LayerId],
    ) {
        if document.raster_defs().is_empty() {
            return;
        }
        let visible = self.camera.visible_world(rect);
        for object in document.visible_in_rect(space, frozen, visible) {
            let Entity::Image(image) = &object.entity else {
                continue;
            };
            if !image.show || self.hidden == Some(object.id) {
                continue;
            }
            let key = ImageKey::of(image);
            self.pictures.used.borrow_mut().insert(key);
            match self.slot_for(key) {
                Some(ImageSlot::Ready(texture)) => {
                    let mut meshes = self.pictures.meshes.borrow_mut();
                    if let Some(mesh) = meshes.get(object.id, image) {
                        painter.add(Shape::mesh(self.textured(*texture, image, mesh, rect)));
                    }
                }
                Some(ImageSlot::Failed(why)) => self.say_failed(painter, rect, image, why),
                Some(ImageSlot::Loading) | None => {}
            }
        }
    }

    /// The texture for `key`; while an adjusted one is being made, the
    /// picture's plain one stands in, so a change does not blink it out.
    fn slot_for(&self, key: ImageKey) -> Option<&ImageSlot> {
        let images = &self.pictures.images;
        match images.get(&key) {
            Some(ImageSlot::Loading) | None if !key.is_plain() => {
                images.get(&ImageKey::plain(key.def))
            }
            other => other,
        }
    }

    /// `mesh` of `image` on the screen, with the picture's own texture
    /// coordinates (the texture's first row is the picture's top).
    fn textured(
        &self,
        texture: egui::TextureId,
        image: &ImageEntity,
        mesh: &PictureMesh,
        rect: Rect,
    ) -> Mesh {
        let (w, h) = (image.size_px.0 as f32, image.size_px.1 as f32);
        // Fade lets the drawing's background through: 0 none, 100 all of it.
        let kept = 1.0 - f32::from(image.fade.min(100)) / 100.0;
        let tint = Color32::from_white_alpha((kept * 255.0).round() as u8);
        let mut out = Mesh::with_texture(texture);
        out.vertices.reserve(mesh.vertices.len());
        for v in &mesh.vertices {
            let world = image.world_from_pixel(Point::new(f64::from(v[0]), f64::from(v[1])));
            out.vertices.push(egui::epaint::Vertex {
                pos: self.camera.world_to_screen(world, rect),
                uv: Pos2::new(v[0] / w, 1.0 - v[1] / h),
                color: tint,
            });
        }
        out.indices.extend_from_slice(&mesh.indices);
        out
    }

    /// The reason a picture is not shown, in the middle of its frame, when
    /// the frame is big enough to hold it.
    fn say_failed(&self, painter: &egui::Painter, rect: Rect, image: &ImageEntity, why: &str) {
        let [a, _, c, _] = image
            .corners()
            .map(|p| self.camera.world_to_screen(p, rect));
        let frame = Rect::from_two_pos(a, c);
        if frame.width() < 80.0 || frame.height() < 24.0 {
            return;
        }
        let colour = painter.ctx().style().visuals.weak_text_color();
        painter
            .with_clip_rect(frame.intersect(painter.clip_rect()))
            .text(
                frame.center(),
                egui::Align2::CENTER_CENTER,
                why,
                egui::FontId::proportional(13.0),
                colour,
            );
    }
}
