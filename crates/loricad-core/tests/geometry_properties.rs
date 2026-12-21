//! Property tests for the geometry the editing commands stand on: offset,
//! splitting (Trim and Break), extend, intersections and fillet. Each states
//! a rule that holds for every shape, and proptest tries it on many made at
//! random, shrinking a failure to the smallest shape that still breaks it.
//!
//! Shapes are kept within a drawing's usual range (coordinates to a few
//! thousand units, lengths from a hundredth up) and away from the cases each
//! operation refuses by design (a line too short to have a side, a fillet
//! radius that does not fit); the tolerance grows with the size of the
//! numbers, as a drawing's own accuracy does.

use std::f64::consts::{PI, TAU};

use loricad_core::{fillet, End, Entity, Point};
use proptest::prelude::*;

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn dist(a: Point, b: Point) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

fn along(from: Point, angle: f64, length: f64) -> Point {
    p(from.x + angle.cos() * length, from.y + angle.sin() * length)
}

/// How near two results must be: a millionth of the size of the numbers.
fn tol(scale: f64) -> f64 {
    1e-6 * (1.0 + scale.abs())
}

/// Distance from `q` to the infinite line through `a` and `b`.
fn to_carrier(a: Point, b: Point, q: Point) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    ((q.x - a.x) * dy - (q.y - a.y) * dx).abs() / dx.hypot(dy)
}

fn ends(e: &Entity) -> Option<(Point, Point)> {
    match e {
        Entity::Line { start, end } => Some((*start, *end)),
        Entity::Arc {
            center,
            radius,
            start,
            end,
        } => Some((
            along(*center, *start, *radius),
            along(*center, *end, *radius),
        )),
        _ => None,
    }
}

fn coordinate() -> impl Strategy<Value = f64> {
    -2000.0..2000.0
}

fn point() -> impl Strategy<Value = Point> {
    (coordinate(), coordinate()).prop_map(|(x, y)| p(x, y))
}

fn angle() -> impl Strategy<Value = f64> {
    0.0..TAU
}

/// A line from a point, at an angle, of a length.
fn line() -> impl Strategy<Value = (Point, Point)> {
    (point(), angle(), 0.5..800.0).prop_map(|(a, turn, length)| (a, along(a, turn, length)))
}

/// An arc: centre, radius, start angle and a sweep short of a full turn.
fn arc() -> impl Strategy<Value = (Point, f64, f64, f64)> {
    (point(), 1.0..500.0, angle(), 0.2..(TAU - 0.2))
}

fn arc_entity(center: Point, radius: f64, start: f64, sweep: f64) -> Entity {
    Entity::Arc {
        center,
        radius,
        start,
        end: (start + sweep) % TAU,
    }
}

proptest! {
    /// A line offset by d and back by d is the line it was.
    #[test]
    fn a_line_offset_and_back_is_itself((a, b) in line(), d in 0.01..200.0, left in any::<bool>()) {
        let original = Entity::Line { start: a, end: b };
        let mid = p((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
        let normal = (b.y - a.y).atan2(b.x - a.x) + if left { PI / 2.0 } else { -PI / 2.0 };
        let moved = original.offset(d, along(mid, normal, d * 2.0)).expect("an offset");
        let (c, e) = ends(&moved).expect("a line");
        let scale = a.x.abs().max(a.y.abs()) + d;
        prop_assert!((to_carrier(a, b, c) - d).abs() < tol(scale));
        prop_assert!((to_carrier(a, b, e) - d).abs() < tol(scale));
        let back = moved.offset(d, mid).expect("an offset back");
        let (a2, b2) = ends(&back).expect("a line");
        prop_assert!(dist(a, a2) < tol(scale) && dist(b, b2) < tol(scale), "{a:?} {b:?} -> {a2:?} {b2:?}");
    }

    /// A circle or arc offset outward by d keeps its centre and angles, grows
    /// by d, and offset inward by d is itself again.
    #[test]
    fn an_arc_offset_out_and_back_is_itself((center, radius, start, sweep) in arc(), share in 0.01..0.9) {
        let d = radius * share;
        let original = arc_entity(center, radius, start, sweep);
        let mid = along(center, start + sweep / 2.0, radius * 3.0);
        let out = original.offset(d, mid).expect("an outward offset");
        let Entity::Arc { center: c2, radius: r2, start: s2, end: e2 } = out else {
            panic!("an arc: {out:?}");
        };
        let scale = center.x.abs().max(center.y.abs()) + radius;
        prop_assert!(dist(center, c2) < tol(scale));
        prop_assert!((r2 - radius - d).abs() < tol(scale));
        let Entity::Arc { start: s0, end: e0, .. } = original else { unreachable!() };
        prop_assert!((s2 - s0).abs() < 1e-9 && (e2 - e0).abs() < 1e-9);
        let back = out.offset(d, center).expect("an inward offset");
        let Entity::Arc { center: c3, radius: r3, start: s3, end: e3 } = back else { panic!("an arc") };
        prop_assert!(dist(center, c3) < tol(scale) && (r3 - radius).abs() < tol(scale));
        prop_assert!((s3 - s0).abs() < 1e-9 && (e3 - e0).abs() < 1e-9);
    }

    /// A closed convex polygon offset outward by d has every side d from
    /// the original, and offset inward by d gives back its corners.
    #[test]
    fn a_convex_polygon_offset_out_and_back_is_itself(
        center in point(),
        radius in 5.0..500.0,
        sides in 3usize..9,
        turn in angle(),
        share in 0.01..0.4,
    ) {
        let corners: Vec<Point> = (0..sides)
            .map(|i| along(center, turn + TAU * i as f64 / sides as f64, radius))
            .collect();
        let d = radius * share;
        let polygon = Entity::Polyline { points: corners.clone(), closed: true, bulges: Vec::new(), widths: Vec::new() };
        let outside = along(center, turn, radius * 3.0);
        let out = polygon.offset(d, outside).expect("an outward offset");
        let Entity::Polyline { points: grown, .. } = &out else { panic!("a polyline") };
        prop_assert_eq!(grown.len(), sides);
        let scale = center.x.abs().max(center.y.abs()) + radius;
        for i in 0..sides {
            let (a, b) = (grown[i], grown[(i + 1) % sides]);
            let mid = p((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
            prop_assert!((polygon.distance_to(mid) - d).abs() < tol(scale), "side {i}");
        }
        let back = out.offset(d, center).expect("an inward offset");
        let Entity::Polyline { points: again, .. } = &back else { panic!("a polyline") };
        prop_assert_eq!(again.len(), sides);
        for (q, r) in again.iter().zip(&corners) {
            prop_assert!(dist(*q, *r) < tol(scale), "{q:?} {r:?}");
        }
    }

    /// An open polyline with arc segments, offset by a little to one side
    /// and back again, has its points and bulges again.
    #[test]
    fn a_polyline_with_arcs_offset_and_back_is_itself(
        start in point(),
        heading in angle(),
        legs in prop::collection::vec((-1.2..1.2f64, 5.0..300.0f64, -0.6..0.6f64), 1..6),
        left in any::<bool>(),
    ) {
        // Each leg turns from the last one's direction at its end by `turn`
        // (so a corner is never a hairpin); an arc leaves its chord turned
        // by half its angle, 2 atan(bulge), and arrives turned as much the
        // other way.
        let mut points = vec![start];
        let mut bulges = Vec::new();
        let mut tangent = heading;
        for (turn, length, bulge) in &legs {
            let half = 2.0 * bulge.atan();
            let chord = tangent + turn + half;
            let last = *points.last().expect("a point");
            points.push(along(last, chord, *length));
            bulges.push(*bulge);
            tangent = chord + half;
        }
        bulges.push(0.0);
        let shortest = legs.iter().map(|l| l.1).fold(f64::INFINITY, f64::min);
        let d = shortest * 0.002;
        let original = Entity::Polyline { points: points.clone(), closed: false, bulges: bulges.clone(), widths: Vec::new() };
        // Beside the start, square to the first segment's direction there
        // (an arc leaves its chord turned by half its angle).
        let first = heading + legs[0].0;
        let side = if left { PI / 2.0 } else { -PI / 2.0 };
        // The points that choose the side are a hundredth of d from the
        // line they offset, so no other part of a polyline that curls back
        // is nearer.
        let toward = along(along(start, first, d), first + side, d * 0.01);
        let moved = original.offset(d, toward).expect("an offset");
        let back_toward = along(along(start, first, d), first + side, d * 0.99);
        let back = moved.offset(d, back_toward).expect("an offset back");
        let Entity::Polyline { points: again, bulges: again_bulges, .. } = &back else { panic!("a polyline") };
        let scale = start.x.abs().max(start.y.abs()) + legs.iter().map(|l| l.1).sum::<f64>();
        prop_assert_eq!(again.len(), points.len(), "{:?} -> {:?}", original, back);
        for (q, r) in again.iter().zip(&points) {
            prop_assert!(dist(*q, *r) < tol(scale) * 10.0, "{q:?} {r:?}");
        }
        for (q, r) in again_bulges.iter().zip(&bulges[..bulges.len() - 1]) {
            prop_assert!((q - r).abs() < 1e-6, "bulge {q} {r}");
        }
    }

    /// Cut at points along it, a line or an arc falls into one more piece
    /// than there are points, every piece on the original, the lengths
    /// adding up to the whole.
    #[test]
    fn cut_pieces_lie_on_the_original_and_add_up(
        (a, b) in line(),
        (center, radius, start, sweep) in arc(),
        mut shares in prop::collection::vec(0.05..0.95f64, 1..5),
    ) {
        shares.sort_by(f64::total_cmp);
        shares.dedup_by(|x, y| (*x - *y).abs() < 0.02);
        let line = Entity::Line { start: a, end: b };
        let on_line: Vec<Point> = shares.iter().map(|t| p(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)).collect();
        let arc = arc_entity(center, radius, start, sweep);
        let on_arc: Vec<Point> = shares.iter().map(|t| along(center, start + sweep * t, radius)).collect();
        for (whole, cuts) in [(line, on_line), (arc, on_arc)] {
            let pieces = whole.split_at(&cuts);
            prop_assert_eq!(pieces.len(), cuts.len() + 1, "{:?}", whole);
            let total: f64 = pieces.iter().map(|e| e.curve_length().expect("a length")).sum();
            let length = whole.curve_length().expect("a length");
            let scale = a.x.abs().max(center.x.abs()) + length;
            prop_assert!((total - length).abs() < tol(scale), "{total} {length}");
            for piece in &pieces {
                let (s, e) = ends(piece).expect("a line or an arc");
                prop_assert!(whole.distance_to(s) < tol(scale) && whole.distance_to(e) < tol(scale));
            }
        }
    }

    /// A line extended to a line across its path keeps its start and
    /// direction and ends on the boundary.
    #[test]
    fn a_line_extends_to_the_boundary_in_its_own_direction(
        (a, b) in line(),
        gap in 0.5..500.0,
        crossing in 0.25..(PI - 0.25),
    ) {
        let heading = (b.y - a.y).atan2(b.x - a.x);
        let met = along(b, heading, gap);
        let wall = Entity::Line { start: along(met, heading + crossing, 3000.0), end: along(met, heading + crossing + PI, 3000.0) };
        let line = Entity::Line { start: a, end: b };
        let longer = line.extended_to(End::End, &[wall]).expect("it reaches the wall");
        let (s, e) = ends(&longer).expect("a line");
        let scale = a.x.abs().max(a.y.abs()) + dist(a, met);
        prop_assert_eq!(s, a);
        prop_assert!(dist(e, met) < tol(scale) / (crossing.sin()), "{e:?} {met:?}");
        prop_assert!(to_carrier(a, b, e) < tol(scale));
    }

    /// An arc extended to a line ahead of its end stays on its circle,
    /// keeps its start, turns further, and ends on the line.
    #[test]
    fn an_arc_extends_round_its_circle_to_the_boundary(
        (center, radius, start) in (point(), 1.0..500.0, angle()),
        sweep in 0.2..(TAU - 1.2),
        more in 0.1..1.0,
        lean in -1.0..1.0f64,
    ) {
        let original = arc_entity(center, radius, start, sweep);
        let target = start + sweep + more;
        let met = along(center, target, radius);
        // Across the circle there, leaning at most about 57 degrees from
        // the radius so it is not a tangent.
        let wall = Entity::Line { start: along(met, target + lean, 3000.0), end: along(met, target + lean + PI, 3000.0) };
        let longer = original.extended_to(End::End, std::slice::from_ref(&wall)).expect("it reaches the wall");
        let Entity::Arc { center: c2, radius: r2, start: s2, .. } = longer else { panic!("an arc") };
        let scale = center.x.abs().max(center.y.abs()) + radius;
        prop_assert!(dist(center, c2) < tol(scale) && (radius - r2).abs() < tol(scale));
        let Entity::Arc { start: s0, .. } = original else { unreachable!() };
        prop_assert!((s0 - s2).abs() < 1e-9);
        let (_, e) = ends(&longer).expect("an arc");
        prop_assert!(wall.distance_to(e) < tol(scale), "{}", wall.distance_to(e));
        let grown = longer.curve_length().expect("a length");
        prop_assert!(grown > original.curve_length().expect("a length"));
    }

    /// Where two lines, circles or arcs meet is the same both ways round,
    /// and every such point is on both. The shapes are placed to cross:
    /// the first circle's centre is near the line (from well inside to a
    /// little past touching it), the second's near the first circle.
    #[test]
    fn intersections_are_on_both_and_the_same_both_ways(
        (a, b) in line(),
        (r1, r2) in (1.0..500.0, 1.0..500.0),
        (t, reach) in (0.0..1.0, 0.0..1.2),
        (turn, apart) in (angle(), 0.0..1.2),
        (s1, w1, s2, w2) in (angle(), 0.2..(TAU - 0.2), angle(), 0.2..(TAU - 0.2)),
        whole in any::<bool>(),
    ) {
        let heading = (b.y - a.y).atan2(b.x - a.x);
        let foot = p(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
        let c1 = along(foot, heading + PI / 2.0, r1 * reach);
        let c2 = along(c1, turn, (r1 + r2) * apart);
        let shapes = [
            Entity::Line { start: a, end: b },
            arc_entity(c1, r1, s1, w1),
            if whole { Entity::Circle { center: c2, radius: r2 } } else { arc_entity(c2, r2, s2, w2) },
        ];
        let scale = [a.x, a.y, c1.x, c1.y, c2.x, c2.y].iter().fold(0.0f64, |m, v| m.max(v.abs())) + r1 + r2;
        for i in 0..shapes.len() {
            for j in 0..shapes.len() {
                if i == j {
                    continue;
                }
                let (one, other) = (&shapes[i], &shapes[j]);
                let met = one.intersections(other);
                let back = other.intersections(one);
                for q in &met {
                    prop_assert!(one.distance_to(*q) < tol(scale), "{q:?} off {one:?}");
                    prop_assert!(other.distance_to(*q) < tol(scale), "{q:?} off {other:?}");
                    prop_assert!(back.iter().any(|r| dist(*q, *r) < tol(scale)), "{q:?} only one way: {met:?} {back:?}");
                }
            }
        }
    }

    /// Two lines meeting at a corner, filleted with a radius that fits: the
    /// arc has that radius, touches both lines (its centre is the radius
    /// from each), and each line now ends where the arc begins, its far end
    /// unchanged.
    #[test]
    fn a_fillet_of_two_lines_is_tangent_to_both(
        corner in point(),
        heading in angle(),
        opening in 0.35..(PI - 0.35),
        (la, lb) in (5.0..500.0, 5.0..500.0),
        share in 0.05..0.9,
    ) {
        let far_a = along(corner, heading, la);
        let far_b = along(corner, heading + opening, lb);
        // The tangent points sit r / tan(opening / 2) from the corner.
        let room = la.min(lb) * (opening / 2.0).tan();
        let radius = room * share;
        let a = Entity::Line { start: far_a, end: corner };
        let b = Entity::Line { start: far_b, end: corner };
        let joined = fillet(&a, &b, radius, along(corner, heading, la * 0.95), along(corner, heading + opening, lb * 0.95))
            .expect("the radius fits");
        let Some(Entity::Arc { center, radius: r, .. }) = &joined.joint else { panic!("an arc: {:?}", joined.joint) };
        let scale = corner.x.abs().max(corner.y.abs()) + la.max(lb);
        prop_assert!((r - radius).abs() < tol(scale));
        prop_assert!((to_carrier(far_a, corner, *center) - radius).abs() < tol(scale));
        prop_assert!((to_carrier(far_b, corner, *center) - radius).abs() < tol(scale));
        let (arc_s, arc_e) = ends(joined.joint.as_ref().expect("an arc")).expect("an arc");
        for (kept, far) in [(&joined.a, far_a), (&joined.b, far_b)] {
            let (s, e) = ends(kept).expect("a line");
            prop_assert!(dist(s, far) < tol(scale) || dist(e, far) < tol(scale), "far end moved");
            let near = if dist(s, far) < tol(scale) { e } else { s };
            prop_assert!(dist(near, arc_s).min(dist(near, arc_e)) < tol(scale), "the line stops short of the arc");
        }
    }
}
