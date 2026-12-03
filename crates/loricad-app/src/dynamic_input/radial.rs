//! The fields of a circle resized from a grip on its edge, as AutoCAD shows
//! them: the new radius, and how far the edge moves (the new radius less the
//! old one), both along the line from the centre to the pointer.
use loricad_core::Point;

use super::{parse_field, DynamicInputState, Field};
use crate::coordinates::Reading;

/// The number `field` holds when the circle centred on `centre` is resized
/// from the grip at `grip`: typed, locked, worked out from the other field,
/// or read from the pointer.
pub(super) fn value(
    input: &DynamicInputState,
    field: Field,
    centre: Point,
    grip: Point,
    reading: Reading,
) -> Option<f64> {
    let old = distance(centre, grip);
    // A radius in the terms of `field`, and back.
    let as_field = |radius: f64| match field {
        Field::Stretch => radius - old,
        _ => radius,
    };
    let as_radius = |of: Field, value: f64| match of {
        Field::Stretch => value + old,
        _ => value,
    };
    let other = match field {
        Field::Stretch => Field::Distance,
        _ => Field::Stretch,
    };
    for of in [field, other] {
        if input.active == Some(of) && !input.draft.is_empty() {
            if let Some(value) = parse_field(of, &input.draft, reading) {
                return Some(as_field(as_radius(of, value)));
            }
        }
    }
    for of in [field, other] {
        if let Some(value) = input.locks.get(&of) {
            return Some(as_field(as_radius(of, *value)));
        }
    }
    Some(as_field(distance(centre, input.cursor?)))
}

/// The point the fields give: on the line from the centre to the pointer (or
/// to the grip while the pointer is on the centre), at the radius.
pub(super) fn point(
    input: &DynamicInputState,
    centre: Point,
    grip: Point,
    reading: Reading,
) -> Option<Point> {
    let radius = value(input, Field::Distance, centre, grip, reading)?;
    let toward = input
        .cursor
        .filter(|c| distance(centre, *c) > 0.0)
        .unwrap_or(grip);
    let length = distance(centre, toward);
    if radius <= 0.0 || length <= 0.0 {
        return None;
    }
    let k = radius / length;
    Some(Point::new(
        centre.x + (toward.x - centre.x) * k,
        centre.y + (toward.y - centre.y) * k,
    ))
}

fn distance(a: Point, b: Point) -> f64 {
    (b.x - a.x).hypot(b.y - a.y)
}
