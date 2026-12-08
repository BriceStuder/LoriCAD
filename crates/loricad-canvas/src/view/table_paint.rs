//! The fills of a table's cells, painted under its grid and text.

use egui::{Color32, Painter, Rect, Shape, Stroke};
use loricad_core::{Color, Table};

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
}
