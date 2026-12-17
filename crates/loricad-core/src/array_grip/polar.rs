//! The grips of a polar array: see the parent module.
//!
//! From the point it is arrayed from (`anchor`) a polar array offers:
//!
//! - a base grip there, which moves the whole array;
//! - a grip at its centre, which moves the centre (the base stays);
//! - a grip on the last item, which sets the number of items round the
//!   centre, keeping the angle between them;
//! - a grip on the second item, shown with three or more, which sets that
//!   angle, keeping the count;
//! - when it has a distance between rows, a grip on the last row and one on
//!   the second row (three or more), which set the number of rows and the
//!   distance, along the line out from the centre through the base.

use std::f64::consts::TAU;

use super::{count_at, grip, ArrayGrip, ArrayGripKind};
use crate::array::polar_step;
use crate::{ArrayShape, Point};

/// Closer than this to the centre, an item has no direction to go round by.
const MIN_RADIUS: f64 = 1e-9;

/// The unit vector out from the centre through the base, as the layout takes it.
fn outward(center: Point, anchor: Point) -> (f64, f64) {
    let (dx, dy) = (anchor.x - center.x, anchor.y - center.y);
    let out = dx.hypot(dy);
    if out > 1e-12 {
        (dx / out, dy / out)
    } else {
        (1.0, 0.0)
    }
}

/// `anchor` turned about `center` by `angle`.
fn turned(center: Point, anchor: Point, angle: f64) -> Point {
    anchor.rotated(center, angle)
}

/// The signed angle (-pi, pi] from the base about `center` to `to`; `None`
/// when either is at the centre.
fn angle_to(center: Point, anchor: Point, to: Point) -> Option<f64> {
    let (ax, ay) = (anchor.x - center.x, anchor.y - center.y);
    let (bx, by) = (to.x - center.x, to.y - center.y);
    if ax.hypot(ay) < MIN_RADIUS || bx.hypot(by) < MIN_RADIUS {
        return None;
    }
    let a = (ax * by - ay * bx).atan2(ax * bx + ay * by);
    a.is_finite().then_some(a)
}

pub(super) fn grips(shape: &ArrayShape, anchor: Point) -> Vec<ArrayGrip> {
    let ArrayShape::Polar {
        center,
        items,
        fill,
        rows,
        row_spacing,
        ..
    } = *shape
    else {
        return Vec::new();
    };
    use ArrayGripKind::{Angle, Base, Center, Items, RowSpacing, Rows};
    let step = polar_step(items, fill);
    let mut all = vec![grip(anchor, Base), grip(center, Center)];
    if items >= 2 {
        let last = turned(center, anchor, step * (items - 1) as f64);
        all.push(grip(last, Items));
    }
    if items >= 3 {
        all.push(grip(turned(center, anchor, step), Angle));
    }
    if row_spacing.is_finite() && row_spacing.abs() > 1e-12 {
        let (ux, uy) = outward(center, anchor);
        let at = |n: f64| {
            Point::new(
                anchor.x + ux * n * row_spacing,
                anchor.y + uy * n * row_spacing,
            )
        };
        all.push(grip(at(rows.saturating_sub(1).max(1) as f64), Rows));
        if rows >= 3 {
            all.push(grip(at(1.0), RowSpacing));
        }
    }
    all
}

pub(super) fn dragged(
    shape: &ArrayShape,
    anchor: Point,
    kind: ArrayGripKind,
    to: Point,
) -> Option<ArrayShape> {
    let ArrayShape::Polar {
        center,
        items,
        fill,
        rotate,
        rows,
        row_spacing,
    } = *shape
    else {
        return None;
    };
    let (mut c, mut n, mut f, mut r, mut rs) = (center, items, fill, rows, row_spacing);
    let step = polar_step(items, fill);
    // How far `to` is out along the line through the base, for the rows.
    let (ux, uy) = outward(center, anchor);
    let along = (to.x - anchor.x) * ux + (to.y - anchor.y) * uy;
    match kind {
        ArrayGripKind::Center => {
            if !(to.x.is_finite() && to.y.is_finite()) {
                return None;
            }
            c = to;
        }
        ArrayGripKind::Items => {
            if step.abs() < 1e-12 {
                return None;
            }
            // Turns made in the direction the items go, one lap at most.
            let turn = (angle_to(center, anchor, to)? * step.signum()).rem_euclid(TAU);
            let most = (TAU / step.abs() - 1e-9).ceil().max(1.0) as usize;
            n = (count_at(turn, step.abs())?).min(most);
            // A count that fills the circle spaces its items round it.
            f = if (n as f64 * step.abs() - TAU).abs() < 1e-9 {
                TAU * step.signum()
            } else {
                step * (n - 1) as f64
            };
        }
        ArrayGripKind::Angle => {
            let between = angle_to(center, anchor, to)?;
            if between.abs() < 1e-12 || n < 2 {
                return None;
            }
            // As the Angle between option does: a step that fits the circle
            // exactly spaces the items round all of it.
            f = if (between * n as f64).abs() - TAU > -1e-9
                && (between * n as f64).abs() - TAU < 1e-9
            {
                TAU * between.signum()
            } else {
                (between * (n - 1) as f64).clamp(-TAU, TAU)
            };
        }
        ArrayGripKind::Rows => r = count_at(along, row_spacing)?,
        ArrayGripKind::RowSpacing => {
            if !(along.is_finite() && along.abs() > 1e-12) {
                return None;
            }
            rs = along;
        }
        _ => return None,
    }
    Some(ArrayShape::Polar {
        center: c,
        items: n,
        fill: f,
        rotate,
        rows: r,
        row_spacing: rs,
    })
}

#[cfg(test)]
mod tests {
    use std::f64::consts::{FRAC_PI_2, FRAC_PI_3, PI};

    use super::*;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn near(a: Point, b: Point) -> bool {
        (a.x - b.x).hypot(a.y - b.y) < 1e-9
    }

    fn at(all: &[ArrayGrip], kind: ArrayGripKind) -> Option<Point> {
        all.iter().find(|g| g.kind == kind).map(|g| g.at)
    }

    fn ring(items: usize, fill: f64) -> ArrayShape {
        ArrayShape::polar(p(0.0, 0.0), items, fill, true)
    }

    fn parts(shape: Option<ArrayShape>) -> (usize, f64, usize, f64) {
        let Some(ArrayShape::Polar {
            items,
            fill,
            rows,
            row_spacing,
            ..
        }) = shape
        else {
            panic!("a polar shape");
        };
        (items, fill, rows, row_spacing)
    }

    #[test]
    fn a_polar_array_has_grips_at_its_centre_and_on_its_items() {
        // Six items over a whole turn, 60 degrees apart, from (10, 0).
        let all = grips(&ring(6, TAU), p(10.0, 0.0));
        let kinds: Vec<_> = all.iter().map(|g| g.kind).collect();
        use ArrayGripKind::{Angle, Base, Center, Items};
        assert_eq!(kinds, [Base, Center, Items, Angle]);
        assert!(near(at(&all, Center).unwrap(), p(0.0, 0.0)));
        // The last of six is five steps round: one step back from the base.
        assert!(near(
            at(&all, Items).unwrap(),
            p(10.0 * FRAC_PI_3.cos(), -10.0 * FRAC_PI_3.sin())
        ));
        assert!(near(
            at(&all, Angle).unwrap(),
            p(10.0 * FRAC_PI_3.cos(), 10.0 * FRAC_PI_3.sin())
        ));
    }

    #[test]
    fn two_items_have_no_angle_grip_and_one_has_no_items_grip() {
        assert_eq!(grips(&ring(2, TAU), p(5.0, 0.0)).len(), 3);
        assert_eq!(grips(&ring(1, TAU), p(5.0, 0.0)).len(), 2);
    }

    #[test]
    fn row_grips_run_out_from_the_centre_through_the_base() {
        let rows = ArrayShape::Polar {
            center: p(0.0, 0.0),
            items: 4,
            fill: TAU,
            rotate: true,
            rows: 3,
            row_spacing: 2.0,
        };
        let all = grips(&rows, p(0.0, 10.0));
        assert!(near(at(&all, ArrayGripKind::Rows).unwrap(), p(0.0, 14.0)));
        assert!(near(
            at(&all, ArrayGripKind::RowSpacing).unwrap(),
            p(0.0, 12.0)
        ));
        let (_, _, r, s) = parts(dragged(
            &rows,
            p(0.0, 10.0),
            ArrayGripKind::Rows,
            p(3.0, 16.1),
        ));
        assert_eq!((r, s), (4, 2.0));
        let (_, _, r, s) = parts(dragged(
            &rows,
            p(0.0, 10.0),
            ArrayGripKind::RowSpacing,
            p(0.0, 13.0),
        ));
        assert_eq!((r, s), (3, 3.0));
    }

    #[test]
    fn dragging_the_items_grip_keeps_the_angle_and_sets_the_count() {
        // 90 degrees apart, partial: drag to 180 degrees round: three items.
        let shape = ring(4, 3.0 * FRAC_PI_2);
        let (n, fill, ..) = parts(dragged(
            &shape,
            p(10.0, 0.0),
            ArrayGripKind::Items,
            p(-10.0, 0.5),
        ));
        assert_eq!(n, 3);
        assert!((fill - PI).abs() < 1e-9);
    }

    #[test]
    fn the_count_stops_at_a_full_circle() {
        let shape = ring(3, 2.0 * FRAC_PI_2);
        // Dragged almost all the way round, past the last item that fits.
        let (n, fill, ..) = parts(dragged(
            &shape,
            p(10.0, 0.0),
            ArrayGripKind::Items,
            p(10.0, -0.1),
        ));
        assert_eq!(n, 4);
        assert!(
            (fill - TAU).abs() < 1e-9,
            "four 90 degree steps fill the circle"
        );
    }

    #[test]
    fn a_clockwise_array_counts_clockwise() {
        let shape = ring(3, -FRAC_PI_2);
        let (n, fill, ..) = parts(dragged(
            &shape,
            p(10.0, 0.0),
            ArrayGripKind::Items,
            p(0.0, -10.0),
        ));
        // 45 degrees apart the other way: 90 degrees round is three items.
        assert_eq!(n, 3);
        assert!((fill + FRAC_PI_2).abs() < 1e-9);
    }

    #[test]
    fn dragging_the_angle_grip_sets_the_angle_between_items() {
        let shape = ring(4, TAU);
        // 60 degrees apart for four items: three steps.
        let (n, fill, ..) = parts(dragged(
            &shape,
            p(10.0, 0.0),
            ArrayGripKind::Angle,
            p(10.0 * FRAC_PI_3.cos(), 10.0 * FRAC_PI_3.sin()),
        ));
        assert_eq!(n, 4);
        assert!((fill - PI).abs() < 1e-9);
        // 90 degrees apart for four items fills the circle, as the Angle
        // between option does.
        let (_, fill, ..) = parts(dragged(
            &shape,
            p(10.0, 0.0),
            ArrayGripKind::Angle,
            p(0.0, 10.0),
        ));
        assert!((fill - TAU).abs() < 1e-9);
        // Too far for the count: the circle is full.
        let (_, fill, ..) = parts(dragged(
            &shape,
            p(10.0, 0.0),
            ArrayGripKind::Angle,
            p(-10.0, 1.0),
        ));
        assert!((fill - TAU).abs() < 1e-9);
    }

    #[test]
    fn dragging_the_centre_grip_moves_only_the_centre() {
        let shape = ring(4, TAU);
        let Some(ArrayShape::Polar { center, items, .. }) =
            dragged(&shape, p(10.0, 0.0), ArrayGripKind::Center, p(2.0, 3.0))
        else {
            panic!("a polar shape");
        };
        assert_eq!((center, items), (p(2.0, 3.0), 4));
    }

    #[test]
    fn a_drag_with_no_direction_changes_nothing() {
        let shape = ring(4, TAU);
        // The pointer on the centre, or the base on it, has no angle.
        let on_centre = dragged(&shape, p(10.0, 0.0), ArrayGripKind::Items, p(0.0, 0.0));
        assert_eq!(on_centre, None);
        let no_radius = dragged(&shape, p(0.0, 0.0), ArrayGripKind::Angle, p(5.0, 5.0));
        assert_eq!(no_radius, None);
        let nan = dragged(
            &shape,
            p(10.0, 0.0),
            ArrayGripKind::Center,
            p(f64::NAN, 0.0),
        );
        assert_eq!(nan, None);
    }
}
