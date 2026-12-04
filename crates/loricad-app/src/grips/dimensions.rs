//! The dynamic-input fields a grip edit asks its point in.
use loricad_commands::DynamicDimensions;
use loricad_core::{bulge, End, Entity, Point};

use super::{Hot, Mode};

/// The fields a point is given in, as AutoCAD shows them: for a circle
/// stretched from a grip on it, a radius and how far the edge moves; for a
/// line's end stretched, a distance and an angle from the grip and the line's
/// new length; for a line's end lengthened, how far the end moves and the new
/// length, with no angle; for an arc's end lengthened, how far the end moves
/// along the arc, the new length and the new included angle. An open
/// polyline's end lengthened reads as its end segment, a line or an arc.
/// Else a distance and an angle from the base point.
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
        (Entity::Arc { center, .. }, Mode::Lengthen, Some(which)) => {
            // Grip 0 is the start, grip 1 the end.
            match h.entity.grips().get(usize::from(which == End::Start)) {
                Some(other) => DynamicDimensions::Arc {
                    centre: *center,
                    anchor: other.at,
                    ccw: which == End::End,
                },
                None => DynamicDimensions::Polar,
            }
        }
        (Entity::Polyline { points, bulges, .. }, Mode::Lengthen, Some(which)) => {
            end_segment(points, bulges, which).unwrap_or(DynamicDimensions::Polar)
        }
        _ => DynamicDimensions::Polar,
    }
}

/// The dimensions of a polyline lengthened at `which` end: those of its end
/// segment, a line or an arc.
fn end_segment(points: &[Point], bulges: &[f64], which: End) -> Option<DynamicDimensions> {
    let n = points.len();
    // The segment's index, its fixed vertex and its moving one.
    let (i, anchor, grip) = match which {
        End::Start => (0, *points.get(1)?, *points.first()?),
        End::End => (
            n.checked_sub(2)?,
            *points.get(n.checked_sub(2)?)?,
            *points.last()?,
        ),
    };
    let b = bulge::at(bulges, i);
    if b == 0.0 {
        return Some(DynamicDimensions::Along { anchor });
    }
    let (a, z) = if which == End::End {
        (anchor, grip)
    } else {
        (grip, anchor)
    };
    let arc = bulge::arc_of(a, z, b)?;
    Some(DynamicDimensions::Arc {
        centre: arc.center,
        anchor,
        // A positive bulge turns counter-clockwise from the first vertex.
        ccw: (b > 0.0) == (which == End::End),
    })
}

/// A dimension among the objects: their grips are edited with dynamic input
/// off, its fields measuring from the grip having no meaning for them.
pub(super) fn has_dimension(hot: &[Hot]) -> bool {
    hot.iter().any(|h| matches!(h.entity, Entity::Dimension(_)))
}
