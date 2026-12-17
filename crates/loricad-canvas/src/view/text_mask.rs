//! The mask behind a text.

use egui::{Color32, Painter, Rect, Shape, Stroke};
use loricad_core::mtext::BackgroundFill;
use loricad_core::text::TextLayout;
use loricad_core::{Color, MText};

use crate::camera::Camera;

/// Paint the mask behind `text`, if it has one: in its own colour, or in the
/// `window`'s; `foreground` is what the drawing foreground looks like there.
pub fn paint_mask(
    painter: &Painter,
    camera: &Camera,
    rect: Rect,
    text: &MText,
    layout: &TextLayout,
    (window, foreground): (Color32, Color32),
) {
    let Some((corners, fill)) = text.mask(layout) else {
        return;
    };
    let colour = match fill {
        BackgroundFill::Window => window,
        BackgroundFill::Color(Color::Foreground) => foreground,
        BackgroundFill::Color(Color::Rgb(r, g, b)) => Color32::from_rgb(r, g, b),
    };
    let points = corners.map(|p| camera.world_to_screen(p, rect)).to_vec();
    painter.add(Shape::convex_polygon(points, colour, Stroke::NONE));
}
