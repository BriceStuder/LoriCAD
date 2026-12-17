//! The grips of an array selected whole: squares at its base point and its
//! far ends, painted like an object's.

use std::collections::BTreeSet;

use egui::{Rect, Stroke, StrokeKind};
use loricad_core::{Document, EntityId};

use super::paint::{GripMarks, WARM_GRIP};
use super::{CanvasStyle, GripHit, View};
use crate::grips::array_grips;

impl View {
    pub(super) fn paint_array_grips(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        style: &CanvasStyle,
        document: &Document,
        selection: &BTreeSet<EntityId>,
        marks: &GripMarks<'_>,
    ) {
        let Some((id, grips)) = array_grips(document, selection) else {
            return;
        };
        let half = self.sizes.grip as f32 / 2.0;
        for (n, grip) in grips.iter().enumerate() {
            let at = self.camera.world_to_screen(grip.at, rect);
            if !rect.expand(half).contains(at) {
                continue;
            }
            let this = GripHit::array(id, n);
            let fill = if marks.hovered == Some(this) {
                style.snap
            } else if marks.warm.contains(&this) {
                WARM_GRIP
            } else {
                style.selected
            };
            let square = Rect::from_center_size(at, egui::vec2(2.0 * half, 2.0 * half));
            painter.rect_filled(square, 0.0, fill);
            painter.rect_stroke(
                square,
                0.0,
                Stroke::new(1.0_f32, style.background),
                StrokeKind::Middle,
            );
        }
    }
}
