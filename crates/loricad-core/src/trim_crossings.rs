//! Where cutting edges divide an object for TRIM: the exact crossings, plus
//! the edge ends that touch the object to within drawing accuracy. A line
//! drawn to a tangent snap ends a hair short of or across the circle, and
//! its exact crossing is then none or two points almost on top of each other;
//! the user means one cut there.

use crate::{Curve, Entity, Point};

/// How close an edge's end must come to the object to count as touching it.
fn touch_tolerance(at: Point) -> f64 {
    1e-6 * (1.0 + at.x.abs().max(at.y.abs()))
}

fn gap(a: Point, b: Point) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

/// The ends of the curves `cutter` is made of.
fn ends(cutter: &Entity) -> Vec<Point> {
    cutter
        .curves()
        .into_iter()
        .flat_map(|curve| match curve {
            Curve::Segment { a, b } => vec![a, b],
            Curve::Arc {
                center,
                radius,
                start,
                end,
            } => vec![
                crate::arc::point_at(center, radius, start),
                crate::arc::point_at(center, radius, end),
            ],
            Curve::Circle { .. } | Curve::Ellipse(_) => Vec::new(),
        })
        .collect()
}

/// Every point where `cutters` divide `target`: crossings, and the nearest
/// point of `target` to any edge end that touches it within tolerance (which
/// replaces the crossings next to it).
pub fn crossings(target: &Entity, cutters: &[Entity]) -> Vec<Point> {
    let mut found: Vec<Point> = cutters
        .iter()
        .flat_map(|cutter| target.intersections(cutter))
        .collect();
    // A spline's crossings are found along short segments already.
    if matches!(target, Entity::Spline(_)) {
        return found;
    }
    for end in cutters.iter().flat_map(ends) {
        let Some(near) = target.nearest_point(end) else {
            continue;
        };
        let tolerance = touch_tolerance(end);
        if gap(end, near) <= tolerance {
            found.retain(|p| gap(*p, near) > tolerance);
            found.push(near);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    #[test]
    fn an_edge_ending_a_hair_off_a_circle_still_cuts_it() {
        let circle = Entity::Circle {
            center: p(0.0, 0.0),
            radius: 2.0,
        };
        let short = Entity::Line {
            start: p(-5.0, 2.0),
            end: p(0.0, 2.0 + 3e-7),
        };
        assert!(circle.intersections(&short).is_empty());
        let cuts = crossings(&circle, &[short]);
        assert_eq!(cuts.len(), 1);
        assert!(circle.distance_to(cuts[0]) < 1e-12);
    }

    #[test]
    fn a_far_edge_end_cuts_nothing() {
        let circle = Entity::Circle {
            center: p(0.0, 0.0),
            radius: 2.0,
        };
        let far = Entity::Line {
            start: p(-5.0, 2.5),
            end: p(0.0, 2.5),
        };
        assert!(crossings(&circle, &[far]).is_empty());
    }
}
