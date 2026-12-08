//! The fills of a table's cells, painted under its grid and text, and the
//! borders its style gives it.

use egui::{Color32, Painter, Rect, Shape, Stroke};
use loricad_core::{Color, Document, Entity, Object, Table};

use super::entity_paint::lineweight_px;
use super::{CanvasStyle, View};

impl View {
    /// Fill each filled cell of `table` (a merged block as one) in its colour.
    pub(super) fn paint_table_fills(
        &self,
        painter: &Painter,
        rect: Rect,
        style: &CanvasStyle,
        table: &Table,
    ) {
        for (corners, colour) in table.fill_quads() {
            let fill = match colour {
                Color::Foreground => style.entity,
                Color::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
            };
            let points = corners
                .iter()
                .map(|p| self.camera.world_to_screen(*p, rect))
                .collect();
            painter.add(Shape::convex_polygon(points, fill, Stroke::NONE));
        }
    }

    /// A table's fills, and if it is plain on screen and has borders of its
    /// own, all of it: true then. Selected, hovered or being edited, it is
    /// stroked like any other object.
    pub(super) fn paint_table(
        &self,
        painter: &Painter,
        rect: Rect,
        style: &CanvasStyle,
        (document, object, line, plain): (&Document, &Object, Color32, bool),
        table: &Table,
    ) -> bool {
        self.paint_table_fills(painter, rect, style, table);
        plain && self.paint_table_borders(painter, rect, (document, object, line), table)
    }

    /// A table with borders of its own: each border run in its colour and
    /// weight (the table's own where it has none), then the text. False,
    /// and nothing drawn, for a table without.
    pub(super) fn paint_table_borders(
        &self,
        painter: &Painter,
        rect: Rect,
        (document, object, line): (&Document, &Object, Color32),
        table: &Table,
    ) -> bool {
        if table.borders.is_none() {
            return false;
        }
        for piece in table.border_strokes() {
            let colour = match piece.colour {
                None => line,
                Some(Color::Foreground) => line,
                Some(Color::Rgb(r, g, b)) => Color32::from_rgb(r, g, b),
            };
            let width = match (piece.weight, self.lineweights) {
                (Some(weight), true) => lineweight_px(weight),
                _ => self.line_px(document, object),
            };
            let segment = Entity::Line {
                start: piece.start,
                end: piece.end,
            };
            self.stroke_entity(painter, rect, &segment, Stroke::new(width, colour));
        }
        let text = Stroke::new(self.line_px(document, object), line);
        for piece in table.plain_picture() {
            self.stroke_entity(painter, rect, &piece, text);
        }
        true
    }
}
