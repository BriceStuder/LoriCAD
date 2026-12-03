//! The fields of a line's end stretched from its grip: a distance and an angle
//! from the grip, as for any point, and the line's new length measured from
//! its other end (`Field::Total`), which AutoCAD shows too.
use loricad_core::Point;

use super::angles::field_direction;
use super::radial::distance;
use super::{parse_field, DynamicInputState, Field};
use crate::coordinates::Reading;

/// What `field` holds: typed into it or locked. A field being typed in wins
/// over a lock; `None` for neither, or for text that is not a number.
fn given(input: &DynamicInputState, field: Field, reading: Reading) -> Option<f64> {
    if input.active == Some(field) && !input.draft.is_empty() {
        return parse_field(field, &input.draft, reading);
    }
    input.locks.get(&field).copied()
}

/// The new length the user gave, unless a distance from the grip is being
/// typed, which then counts instead.
pub(super) fn total(input: &DynamicInputState, reading: Reading) -> Option<f64> {
    if input.active == Some(Field::Distance) && !input.draft.is_empty() {
        return None;
    }
    given(input, Field::Total, reading)
}

/// The end at `total` from `anchor`: in the direction given from the grip
/// when an angle was given, else toward the pointer from the other end.
pub(super) fn point(
    input: &DynamicInputState,
    anchor: Point,
    grip: Point,
    total: f64,
    reading: Reading,
) -> Option<Point> {
    if total <= 0.0 {
        return None;
    }
    if let Some(degrees) = given(input, Field::Angle, reading) {
        // The point grip + t·u that lies `total` from the anchor, t > 0.
        let a = field_direction(degrees, false, reading);
        let (ux, uy) = (a.cos(), a.sin());
        let (wx, wy) = (grip.x - anchor.x, grip.y - anchor.y);
        let b = ux * wx + uy * wy;
        let c = wx * wx + wy * wy - total * total;
        let t = -b + (b * b - c).sqrt();
        return (t.is_finite() && t >= 0.0).then(|| Point::new(grip.x + t * ux, grip.y + t * uy));
    }
    let toward = input
        .cursor
        .filter(|c| distance(anchor, *c) > 0.0)
        .unwrap_or(grip);
    let k = total / distance(anchor, toward).max(f64::MIN_POSITIVE);
    Some(Point::new(
        anchor.x + (toward.x - anchor.x) * k,
        anchor.y + (toward.y - anchor.y) * k,
    ))
}
