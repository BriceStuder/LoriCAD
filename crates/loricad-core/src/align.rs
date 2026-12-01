//! `ALIGN` in the plane: the move, turn and scale that take a pair of source
//! points onto a pair of destination points. Pure; the command only asks
//! for the points and applies it.

use crate::Point;

/// How to take objects from where they are to where they are wanted: shift,
/// then turn about `pivot`, then scale about it. The pivot is the first
/// destination point, which the shift brings the first source point to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Alignment {
    pub shift: (f64, f64),
    pub pivot: Point,
    /// Radians, counterclockwise.
    pub turn: f64,
    pub factor: f64,
}

/// The alignment of the first source point onto the first destination point,
/// and, when a second pair is given, the turn that takes the line between
/// the sources onto the line between the destinations, with the scale that
/// makes them the same length when `scale` is set. `None` when a pair's two
/// points are the same, so there is no line to follow.
pub fn alignment(
    first: (Point, Point),
    second: Option<(Point, Point)>,
    scale: bool,
) -> Option<Alignment> {
    let (s1, d1) = first;
    let shift = (d1.x - s1.x, d1.y - s1.y);
    let Some((s2, d2)) = second else {
        return Some(Alignment {
            shift,
            pivot: d1,
            turn: 0.0,
            factor: 1.0,
        });
    };
    let (sx, sy) = (s2.x - s1.x, s2.y - s1.y);
    let (dx, dy) = (d2.x - d1.x, d2.y - d1.y);
    let (from, to) = (sx.hypot(sy), dx.hypot(dy));
    if !(from.is_finite() && to.is_finite()) || from == 0.0 || to == 0.0 {
        return None;
    }
    Some(Alignment {
        shift,
        pivot: d1,
        turn: dy.atan2(dx) - sy.atan2(sx),
        factor: if scale { to / from } else { 1.0 },
    })
}

impl Alignment {
    /// Where a point goes.
    pub fn apply(&self, p: Point) -> Point {
        p.translated(self.shift.0, self.shift.1)
            .rotated(self.pivot, self.turn)
            .scaled(self.pivot, self.factor)
    }

    /// An entity taken the same way.
    pub fn apply_to(&self, entity: &crate::Entity) -> crate::Entity {
        let mut moved = entity.translated(self.shift.0, self.shift.1);
        if self.turn != 0.0 {
            moved = moved.rotated(self.pivot, self.turn);
        }
        if self.factor != 1.0 {
            moved = moved.scaled(self.pivot, self.factor);
        }
        moved
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: Point, b: Point) -> bool {
        (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9
    }

    #[test]
    fn one_pair_is_a_move() {
        let a = alignment((Point::new(1.0, 1.0), Point::new(5.0, 3.0)), None, false).unwrap();
        assert!(near(a.apply(Point::new(1.0, 1.0)), Point::new(5.0, 3.0)));
        assert!(near(a.apply(Point::new(2.0, 1.0)), Point::new(6.0, 3.0)));
    }

    #[test]
    fn two_pairs_turn_the_line_onto_the_line() {
        // Sources along x; destinations along y from (10, 0).
        let a = alignment(
            (Point::new(0.0, 0.0), Point::new(10.0, 0.0)),
            Some((Point::new(4.0, 0.0), Point::new(10.0, 3.0))),
            false,
        )
        .unwrap();
        assert!(near(a.apply(Point::new(0.0, 0.0)), Point::new(10.0, 0.0)));
        // Not scaled: the second source lands on the line, 4 along it.
        assert!(near(a.apply(Point::new(4.0, 0.0)), Point::new(10.0, 4.0)));
        assert!((a.factor - 1.0).abs() < 1e-12);
    }

    #[test]
    fn scaling_makes_the_second_pair_meet_exactly() {
        let a = alignment(
            (Point::new(2.0, 2.0), Point::new(0.0, 0.0)),
            Some((Point::new(4.0, 2.0), Point::new(0.0, 10.0))),
            true,
        )
        .unwrap();
        assert!(near(a.apply(Point::new(2.0, 2.0)), Point::new(0.0, 0.0)));
        assert!(near(a.apply(Point::new(4.0, 2.0)), Point::new(0.0, 10.0)));
        assert!((a.factor - 5.0).abs() < 1e-12);
    }

    #[test]
    fn a_pair_with_one_point_twice_has_no_line() {
        let same = Point::new(1.0, 1.0);
        let other = Point::new(2.0, 2.0);
        assert_eq!(alignment((same, other), Some((same, other)), true), None);
        assert_eq!(alignment((same, other), Some((other, other)), false), None);
    }

    #[test]
    fn an_entity_follows_its_points() {
        let a = alignment(
            (Point::new(0.0, 0.0), Point::new(1.0, 1.0)),
            Some((Point::new(1.0, 0.0), Point::new(1.0, 3.0))),
            true,
        )
        .unwrap();
        let line = crate::Entity::Line {
            start: Point::new(0.0, 0.0),
            end: Point::new(1.0, 0.0),
        };
        let crate::Entity::Line { start, end } = a.apply_to(&line) else {
            panic!("a line");
        };
        assert!(near(start, Point::new(1.0, 1.0)));
        assert!(near(end, Point::new(1.0, 3.0)));
    }
}
