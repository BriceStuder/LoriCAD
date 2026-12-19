//! The look of the VP Freeze switch in the ribbon's layer list and the Layers
//! panel: the Freeze switch's sun or snowflake, framed by four corners.

use eframe::egui::{self, Align2, Color32, Painter, Pos2, Rect, Stroke};
use loricad_ui::icons;

use crate::ribbon_slots::SWITCH_ON;

/// The VP Freeze switch's glyph and colour: the sun and snowflake of the
/// Freeze switch, framed by corners by `paint_vp_switch`.
pub(crate) fn vp_glyph(frozen: bool, weak: Color32) -> (char, Color32) {
    if frozen {
        (icons::LAYER_LIST_FROZEN, weak)
    } else {
        (icons::LAYER_LIST_THAWED, SWITCH_ON)
    }
}

/// How much smaller the sun or snowflake is in its square: just enough not
/// to touch it.
const VP_GLYPH_SCALE: f32 = 0.9;

/// How far each corner mark runs along a side of the square.
const VP_CORNER: f32 = 0.25;

/// The VP Freeze switch: the sun or snowflake, a little smaller, framed by
/// the four corners of a square `size` wide, so it reads apart from the
/// Freeze switch beside it. The corners are one screen pixel wide, on whole
/// pixels so they stay sharp.
pub(crate) fn paint_vp_switch(
    painter: &Painter,
    center: Pos2,
    size: f32,
    (glyph, color): (char, Color32),
) {
    let ppp = painter.ctx().pixels_per_point();
    let snap = |v: f32| (v * ppp).round() / ppp;
    let side = snap(size);
    let min = egui::pos2(snap(center.x - side / 2.0), snap(center.y - side / 2.0));
    let square = Rect::from_min_size(min, egui::vec2(side, side));
    let stroke = Stroke::new(1.0 / ppp, color);
    for corner in corner_marks(square, 1.0 / ppp, snap(side * VP_CORNER)) {
        painter.add(egui::Shape::line(corner.to_vec(), stroke));
    }
    loricad_ui::icon_set::paint(
        painter,
        square.center(),
        Align2::CENTER_CENTER,
        glyph,
        size * VP_GLYPH_SCALE,
        color,
    );
}

/// The four corner marks of `square`, each an L of three points with arms
/// `arm` long, running down the middle of the edge pixels (`pixel` wide) so
/// a one-pixel line fills them exactly.
fn corner_marks(square: Rect, pixel: f32, arm: f32) -> [[Pos2; 3]; 4] {
    let inner = square.shrink(pixel / 2.0);
    let (l, r, t, b) = (inner.left(), inner.right(), inner.top(), inner.bottom());
    let p = egui::pos2;
    [
        [p(l, t + arm), p(l, t), p(l + arm, t)],
        [p(r - arm, t), p(r, t), p(r, t + arm)],
        [p(r, b - arm), p(r, b), p(r - arm, b)],
        [p(l + arm, b), p(l, b), p(l, b - arm)],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_vp_freeze_switch_is_a_yellow_sun_or_a_grey_snowflake() {
        let grey = Color32::GRAY;
        assert_eq!(vp_glyph(false, grey), (icons::LAYER_LIST_THAWED, SWITCH_ON));
        assert_eq!(vp_glyph(true, grey), (icons::LAYER_LIST_FROZEN, grey));
    }

    #[test]
    fn the_vp_corners_run_down_the_middle_of_the_edge_pixels() {
        let square = Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(14.0, 14.0));
        let [top_left, top_right, bottom_right, bottom_left] = corner_marks(square, 1.0, 3.0);
        let p = egui::pos2;
        assert_eq!(top_left, [p(10.5, 23.5), p(10.5, 20.5), p(13.5, 20.5)]);
        assert_eq!(top_right, [p(20.5, 20.5), p(23.5, 20.5), p(23.5, 23.5)]);
        assert_eq!(bottom_right, [p(23.5, 30.5), p(23.5, 33.5), p(20.5, 33.5)]);
        assert_eq!(bottom_left, [p(13.5, 33.5), p(10.5, 33.5), p(10.5, 30.5)]);
    }
}
