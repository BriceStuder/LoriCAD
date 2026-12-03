//! The dynamic-input fields a grip edit asks its point in.
use loricad_commands::DynamicDimensions;
use loricad_core::{End, Entity, Point};

use super::{Hot, Mode};

/// The fields a point is given in, as AutoCAD shows them: for a circle
/// stretched from a grip on it, a radius and how far the edge moves; for a
/// line's end stretched, a distance and an angle from the grip and the line's
/// new length; for a line's end lengthened, how far the end moves and the new
/// length, with no angle. Else a distance and an angle from the base point.
pub(super) fn point_dimensions(mode: Mode, base: Point, hot: &[Hot]) -> DynamicDimensions {
    let ([h], Mode::Stretch | Mode::Lengthen) = (hot, mode) else {
        return DynamicDimensions::Polar;
    };
    let [index] = h.grips.as_slice() else {
        return DynamicDimensions::Polar;
    };
    // A base point picked elsewhere measures from there, as usual.
    if !h.entity.grips().get(*index).is_some_and(|g| g.at == base) {
        return DynamicDimensions::Polar;
    }
    match (&h.entity, mode, h.entity.end_grip(*index)) {
        (Entity::Circle { center, .. }, Mode::Stretch, _) if *index > 0 => {
            DynamicDimensions::Radial { centre: *center }
        }
        (Entity::Line { start, end }, _, Some(which)) => {
            let anchor = if which == End::Start { *end } else { *start };
            if mode == Mode::Stretch {
                DynamicDimensions::Anchored { anchor }
            } else {
                DynamicDimensions::Along { anchor }
            }
        }
        _ => DynamicDimensions::Polar,
    }
}

/// A dimension among the objects: their grips are edited with dynamic input
/// off, its fields measuring from the grip having no meaning for them.
pub(super) fn has_dimension(hot: &[Hot]) -> bool {
    hot.iter().any(|h| matches!(h.entity, Entity::Dimension(_)))
}
