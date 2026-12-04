//! The fields of an arc lengthened from the grip on one end: how far the end
//! moves along the arc (`Field::Stretch`), the arc's new length
//! (`Field::Distance`) and its new included angle (`Field::Sweep`), all
//! counted from its other end. Any one of them gives the other two.
use std::f64::consts::TAU;

use loricad_core::Point;

use super::radial::distance;
use super::{parse_field, DynamicInputState, Field};
use crate::coordinates::Reading;

/// The arc being lengthened: its centre, the end that stays, the grip, and
/// whether it turns counter-clockwise from the one to the other.
#[derive(Clone, Copy)]
pub(super) struct Turn {
    pub centre: Point,
    pub anchor: Point,
    pub grip: Point,
    pub ccw: bool,
}

impl Turn {
    fn radius(&self) -> f64 {
        distance(self.centre, self.grip)
    }

    /// How far round from the anchor `p` lies, the arc's way, in [0, 2π).
    fn sweep_to(&self, p: Point) -> f64 {
        let angle = |q: Point| (q.y - self.centre.y).atan2(q.x - self.centre.x);
        let turn = angle(p) - angle(self.anchor);
        (if self.ccw { turn } else { -turn }).rem_euclid(TAU)
    }

    /// The sweep a value of `field` stands for.
    fn sweep_of(&self, field: Field, value: f64) -> f64 {
        let r = self.radius();
        match field {
            Field::Sweep => value.to_radians(),
            Field::Stretch => self.sweep_to(self.grip) + value / r,
            _ => value / r,
        }
    }

    /// `field`'s value for an arc turning through `sweep`.
    fn field_of(&self, field: Field, sweep: f64) -> f64 {
        let r = self.radius();
        match field {
            Field::Sweep => sweep.to_degrees(),
            Field::Stretch => r * (sweep - self.sweep_to(self.grip)),
            _ => r * sweep,
        }
    }
}

const FIELDS: [Field; 3] = [Field::Stretch, Field::Distance, Field::Sweep];

/// The sweep the fields give: typed, locked, or read from the pointer.
fn sweep(input: &DynamicInputState, turn: &Turn, reading: Reading) -> Option<f64> {
    if turn.radius() <= 0.0 {
        return None;
    }
    // A field being typed wins over a lock; the active one comes first.
    let order = input
        .active
        .into_iter()
        .chain(FIELDS)
        .filter(|f| FIELDS.contains(f));
    for field in order.clone() {
        if input.active == Some(field) && !input.draft.is_empty() {
            if let Some(value) = parse_field(field, &input.draft, reading) {
                return Some(turn.sweep_of(field, value));
            }
        }
    }
    for field in order {
        if let Some(value) = input.locks.get(&field) {
            return Some(turn.sweep_of(field, *value));
        }
    }
    Some(turn.sweep_to(input.cursor?))
}

/// The number `field` holds.
pub(super) fn value(
    input: &DynamicInputState,
    field: Field,
    turn: &Turn,
    reading: Reading,
) -> Option<f64> {
    Some(turn.field_of(field, sweep(input, turn, reading)?))
}

/// The arc's new end the fields give; `None` for a sweep of nothing or of a
/// whole turn or more.
pub(super) fn point(input: &DynamicInputState, turn: &Turn, reading: Reading) -> Option<Point> {
    let sweep = sweep(input, turn, reading)?;
    if !(sweep > 0.0 && sweep < TAU) {
        return None;
    }
    let from = (turn.anchor.y - turn.centre.y).atan2(turn.anchor.x - turn.centre.x);
    let at = if turn.ccw { from + sweep } else { from - sweep };
    let r = turn.radius();
    Some(Point::new(
        turn.centre.x + r * at.cos(),
        turn.centre.y + r * at.sin(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use loricad_core::Units;

    /// A quarter of a circle of radius 10 about the origin, from (10, 0)
    /// counter-clockwise to the grip at (0, 10).
    fn quarter() -> Turn {
        Turn {
            centre: Point::new(0.0, 0.0),
            anchor: Point::new(10.0, 0.0),
            grip: Point::new(0.0, 10.0),
            ccw: true,
        }
    }

    fn typed(field: Field, text: &str) -> DynamicInputState {
        let mut input = DynamicInputState {
            cursor: Some(Point::new(-10.0, 0.0)),
            ..Default::default()
        };
        input.begin(field);
        input.draft = text.into();
        input
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn the_pointer_gives_all_three_fields() {
        let units = Units::default();
        let input = typed(Field::Stretch, "");
        let half_turn = std::f64::consts::PI * 10.0;
        let reading = Reading::from(&units);
        assert!(close(
            value(&input, Field::Distance, &quarter(), reading).unwrap(),
            half_turn
        ));
        assert!(close(
            value(&input, Field::Stretch, &quarter(), reading).unwrap(),
            half_turn / 2.0
        ));
        assert!(close(
            value(&input, Field::Sweep, &quarter(), reading).unwrap(),
            180.0
        ));
    }

    #[test]
    fn an_included_angle_places_the_end() {
        let units = Units::default();
        let input = typed(Field::Sweep, "45");
        let end = point(&input, &quarter(), Reading::from(&units)).unwrap();
        let k = 10.0 / 2f64.sqrt();
        assert!(close(end.x, k) && close(end.y, k));
    }

    #[test]
    fn a_stretch_or_a_length_turns_the_arc_on() {
        let units = Units::default();
        let reading = Reading::from(&units);
        let quarter_length = std::f64::consts::FRAC_PI_2 * 10.0;
        // Lengthened by a quarter: half a circle, ending at (-10, 0).
        let input = typed(Field::Stretch, &quarter_length.to_string());
        let end = point(&input, &quarter(), reading).unwrap();
        assert!(close(end.x, -10.0) && close(end.y, 0.0));
        assert!(close(
            value(&input, Field::Sweep, &quarter(), reading).unwrap(),
            180.0
        ));
        // A negative stretch shortens it.
        let input = typed(Field::Stretch, &(-quarter_length / 2.0).to_string());
        assert!(close(
            value(&input, Field::Sweep, &quarter(), reading).unwrap(),
            45.0
        ));
        // From the start grip the arc runs clockwise: three quarters of a
        // turn from (0, 10) end at (-10, 0).
        let mut clockwise = quarter();
        (clockwise.anchor, clockwise.grip, clockwise.ccw) =
            (clockwise.grip, clockwise.anchor, false);
        let input = typed(Field::Distance, &(3.0 * quarter_length).to_string());
        let end = point(&input, &clockwise, reading).unwrap();
        assert!(close(end.x, -10.0) && close(end.y, 0.0));
    }

    #[test]
    fn a_whole_turn_or_none_places_no_end() {
        let units = Units::default();
        let reading = Reading::from(&units);
        assert!(point(&typed(Field::Sweep, "360"), &quarter(), reading).is_none());
        assert!(point(&typed(Field::Sweep, "0"), &quarter(), reading).is_none());
        assert!(point(&typed(Field::Distance, "-5"), &quarter(), reading).is_none());
    }
}
