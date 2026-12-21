//! Property tests for the curved shapes and corners `geometry_properties.rs`
//! leaves out: ellipses and splines (offset, extend, crossings), fillet with
//! arcs and circles, chamfer, closed polylines with arcs and the cutting of
//! polylines. The same method: a rule that holds for every shape, tried on
//! shapes made at random.
//!
//! The offset of an ellipse or a spline is itself a spline fitted to the
//! true parallel curve within a hundred-thousandth of the shapes' size
//! (`offset_fit.rs`), and a spline's crossings are found to within a
//! ten-thousandth of its size: those are the tolerances here.

mod common;

use std::f64::consts::{PI, TAU};

use common::*;
use loricad_core::bulge;
use loricad_core::{
    chamfer_lines, fillet, Chamfer, Ellipse, End, Entity, KnotParameterization, Point, Spline,
};
use proptest::prelude::*;

/// Size of a shape: the diagonal of its bounds.
fn size(e: &Entity) -> f64 {
    let b = e.bounds();
    (b.max.x - b.min.x).hypot(b.max.y - b.min.y)
}

/// Points spread along a spline, by parameter.
fn samples(s: &Spline, count: usize) -> Vec<Point> {
    let (u0, u1) = s.domain();
    (0..=count)
        .map(|i| s.point_at(u0 + (u1 - u0) * i as f64 / count as f64))
        .collect()
}

/// A smooth open spline through points that turn gently: no tight loops.
fn gentle_spline() -> impl Strategy<Value = Spline> {
    (
        point(),
        angle(),
        prop::collection::vec((-0.6..0.6f64, 20.0..200.0f64), 2..6),
    )
        .prop_map(|(start, heading, legs)| {
            let mut points = vec![start];
            let mut toward = heading;
            for (turn, length) in legs {
                toward += turn;
                let last = *points.last().expect("a point");
                points.push(along(last, toward, length));
            }
            Spline::from_fit_points(points, KnotParameterization::Chord).expect("a spline")
        })
}

/// An open polyline whose corners turn by under 70 degrees from tangent to
/// tangent, with arc segments: its points and bulges.
fn polyline_with_arcs() -> impl Strategy<Value = (Vec<Point>, Vec<f64>)> {
    (
        point(),
        angle(),
        prop::collection::vec((-1.2..1.2f64, 5.0..300.0f64, -0.6..0.6f64), 1..6),
    )
        .prop_map(|(start, heading, legs)| {
            let mut points = vec![start];
            let mut bulges = Vec::new();
            let mut tangent = heading;
            for (turn, length, b) in legs {
                let half = 2.0 * b.atan();
                let chord = tangent + turn + half;
                let last = *points.last().expect("a point");
                points.push(along(last, chord, length));
                bulges.push(b);
                tangent = chord + half;
            }
            bulges.push(0.0);
            (points, bulges)
        })
}

/// Whether `q` is d from `shape`, within `tolerance`.
fn at_distance(shape: &Entity, q: Point, d: f64, tolerance: f64) -> bool {
    (shape.distance_to(q) - d).abs() < tolerance
}

proptest! {
    /// A full ellipse offset outward, or inward by less than its tightest
    /// curve allows, is a curve d from the ellipse everywhere, and the
    /// ellipse is d from it everywhere.
    #[test]
    fn an_ellipse_offset_is_its_distance_away(
        center in point(),
        (major, turn) in (5.0..500.0, angle()),
        ratio in 0.2..1.0,
        (share, outward) in (0.01..0.8, any::<bool>()),
    ) {
        let ellipse = Ellipse::full(center, along(p(0.0, 0.0), turn, major), ratio).expect("an ellipse");
        let shape = Entity::Ellipse(ellipse);
        // The tightest curve is at the ends of the major axis: b² / a.
        let tightest = major * ratio * ratio;
        let d = if outward { major * share } else { tightest * share };
        let toward = if outward { along(center, turn + 0.3, major * 3.0) } else { center };
        let moved = shape.offset(d, toward).expect("an offset");
        let Entity::Spline(s) = &moved else { panic!("a spline: {moved:?}") };
        let tolerance = 2e-5 * (size(&shape) + d);
        for q in samples(s, 200) {
            prop_assert!(at_distance(&shape, q, d, tolerance), "{} from the ellipse", shape.distance_to(q));
        }
        for i in 0..100 {
            let q = ellipse.point_at(TAU * i as f64 / 100.0);
            prop_assert!(at_distance(&moved, q, d, tolerance), "{} from the offset", moved.distance_to(q));
        }
    }

    /// A gentle spline offset by a little to either side is d from the
    /// spline everywhere, and the spline is d from it.
    #[test]
    fn a_spline_offset_is_its_distance_away(s in gentle_spline(), share in 0.0005..0.005, left in any::<bool>()) {
        let shape = Entity::Spline(Box::new(s.clone()));
        let d = size(&shape) * share;
        let (u0, u1) = s.domain();
        let mid = s.point_at((u0 + u1) / 2.0);
        let ahead = s.point_at((u0 + u1) / 2.0 + (u1 - u0) * 1e-4);
        let heading = (ahead.y - mid.y).atan2(ahead.x - mid.x);
        let toward = along(mid, heading + if left { PI / 2.0 } else { -PI / 2.0 }, d * 0.5);
        let moved = shape.offset(d, toward).expect("an offset");
        let Entity::Spline(o) = &moved else { panic!("a spline: {moved:?}") };
        let tolerance = 2e-5 * (size(&shape) + d);
        for q in samples(o, 200) {
            prop_assert!(at_distance(&shape, q, d, tolerance), "{} from the spline", shape.distance_to(q));
        }
        for q in samples(&s, 200) {
            prop_assert!(at_distance(&moved, q, d, tolerance), "{} from the offset", moved.distance_to(q));
        }
    }

    /// An elliptical arc extended to a line ahead of its end stays on its
    /// ellipse, keeps its start, and ends on the line.
    #[test]
    fn an_elliptical_arc_extends_round_its_ellipse(
        center in point(),
        (major, turn, ratio) in (5.0..500.0, angle(), 0.2..1.0),
        (start, sweep, more) in (angle(), 0.3..4.0, 0.1..1.0),
        lean in -0.8..0.8f64,
    ) {
        let axis = along(p(0.0, 0.0), turn, major);
        let arc = Ellipse::new(center, axis, ratio, start, start + sweep).expect("an arc");
        let whole = Ellipse::full(center, axis, ratio).expect("an ellipse");
        let met = whole.point_at(start + sweep + more);
        // Across the ellipse there: the line leans from the way out from
        // the centre, so it is never a tangent.
        let out = (met.y - center.y).atan2(met.x - center.x) + lean;
        let wall = Entity::Line { start: along(met, out, 3000.0), end: along(met, out + PI, 3000.0) };
        let shape = Entity::Ellipse(arc);
        let longer = shape.extended_to(End::End, std::slice::from_ref(&wall)).expect("it reaches the wall");
        let Entity::Ellipse(e) = &longer else { panic!("an elliptical arc") };
        let scale = center.x.abs().max(center.y.abs()) + major;
        prop_assert!(dist(e.center, center) < tol(scale) && dist(e.major_axis, axis) < tol(scale));
        prop_assert!((e.radius_ratio - ratio).abs() < 1e-9);
        prop_assert!(dist(e.start_point(), arc.start_point()) < tol(scale));
        prop_assert!(wall.distance_to(e.end_point()) < tol(scale) * 10.0, "{}", wall.distance_to(e.end_point()));
        prop_assert!(longer.curve_length().expect("a length") > shape.curve_length().expect("a length"));
    }

    /// Where a line, an ellipse and a spline cross each other is on both,
    /// and the same whichever is asked.
    #[test]
    fn crossings_with_ellipses_and_splines_are_on_both(
        (a, b) in line(),
        (major, turn, ratio) in (5.0..500.0, angle(), 0.2..1.0),
        (t, reach) in (0.0..1.0, 0.0..1.2),
        s in gentle_spline(),
    ) {
        let heading = (b.y - a.y).atan2(b.x - a.x);
        let foot = p(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
        let center = along(foot, heading + PI / 2.0, major * ratio * reach);
        let ellipse = Entity::Ellipse(Ellipse::full(center, along(p(0.0, 0.0), turn, major), ratio).expect("an ellipse"));
        // The spline is moved so it starts at the ellipse's centre.
        let first = s.start_point();
        let moved: Vec<Point> = s
.fit
            .as_ref()
            .map(|f| f.points.iter().map(|q| p(q.x - first.x + center.x, q.y - first.y + center.y)).collect())
            .expect("fit points");
        let spline = Entity::Spline(Box::new(Spline::from_fit_points(moved, KnotParameterization::Chord).expect("a spline")));
        let shapes = [Entity::Line { start: a, end: b }, ellipse, spline];
        let scale = shapes.iter().map(size).fold(0.0, f64::max) + a.x.abs().max(a.y.abs()).max(center.x.abs()).max(center.y.abs());
        for i in 0..3 {
            for j in 0..3 {
                if i == j {
                    continue;
                }
                let (one, other) = (&shapes[i], &shapes[j]);
                // A spline's crossings are found to a ten-thousandth of its size.
                let tolerance = if i == 2 || j == 2 { 1e-4 * scale } else { tol(scale) };
                let met = one.intersections(other);
                let back = other.intersections(one);
                for q in &met {
                    prop_assert!(one.distance_to(*q) < tolerance, "{q:?} off {one:?}");
                    prop_assert!(other.distance_to(*q) < tolerance, "{q:?} off {other:?}");
                    prop_assert!(back.iter().any(|r| dist(*q, *r) < tolerance), "{q:?} only one way: {met:?} {back:?}");
                }
            }
        }
    }

    /// A fillet between a line and a circle or arc, or two arcs, crossing:
    /// the arc has the radius, touches both (its centre is the radius from
    /// the line, and the radius from the circle's edge), and starts and ends
    /// on what is kept of each.
    #[test]
    fn a_fillet_with_arcs_is_tangent_to_both(
        (center, radius) in (point(), 10.0..500.0),
        (turn, reach, cross) in (angle(), -0.8..0.8f64, 0.0..1.0f64),
        (share, whole) in (0.01..0.1, any::<bool>()),
        second in any::<bool>(),
    ) {
        // A line across the circle, `reach` of the radius from its centre.
        let foot = along(center, turn, radius * reach);
        let (a0, a1) = (along(foot, turn + PI / 2.0, radius * 3.0), along(foot, turn - PI / 2.0, radius * 3.0));
        let line = Entity::Line { start: a0, end: a1 };
        let r = radius * share;
        let round = if whole {
            Entity::Circle { center, radius }
        } else {
            Entity::Arc { center, radius, start: turn - PI / 2.0, end: turn + 2.5 }
        };
        // Or a second arc instead of the line, its centre across the edge.
        let other_center = along(center, turn + cross, radius * 1.2);
        let other = Entity::Arc { center: other_center, radius, start: 0.0, end: TAU - 0.1 };
        let (first, first_pick) = if second {
            (other.clone(), along(other_center, turn + cross + 0.4, radius))
        } else {
            (line.clone(), along(foot, turn + PI / 2.0, radius * 2.5))
        };
        let pick = along(center, turn + 0.3, radius);
        let Ok(joined) = fillet(&first, &round, r, first_pick, pick) else {
            // Some picks name a corner with no room: the rule is for the
            // fillets that are made.
            return Ok(());
        };
        let Some(Entity::Arc { center: c, radius: rr, .. }) = &joined.joint else { panic!("an arc: {:?}", joined.joint) };
        let scale = center.x.abs().max(center.y.abs()) + radius * 3.0;
        prop_assert!((rr - r).abs() < tol(scale));
        let touches_circle = |cc: Point, big: f64| {
            let gap = dist(*c, cc);
            (gap - (big + r)).abs().min((gap - (big - r)).abs()) < tol(scale)
        };
        prop_assert!(touches_circle(center, radius), "not tangent to the circle");
        if second {
            prop_assert!(touches_circle(other_center, radius), "not tangent to the other arc");
        } else {
            prop_assert!((to_carrier(a0, a1, *c) - r).abs() < tol(scale), "not tangent to the line");
        }
        let (s, e) = ends(joined.joint.as_ref().expect("an arc")).expect("an arc");
        for kept in [&joined.a, &joined.b] {
            let on = kept.distance_to(s).min(kept.distance_to(e));
            prop_assert!(on < tol(scale), "the fillet does not start on {kept:?}: {on}");
        }
    }

    /// A chamfer of two lines by two distances cuts each line that far from
    /// the corner, and each line now ends where the cut begins.
    #[test]
    fn a_chamfer_cuts_each_line_at_its_distance(
        corner in point(),
        (heading, opening) in (angle(), 0.35..(PI - 0.35)),
        (la, lb) in (5.0..500.0, 5.0..500.0),
        (sa, sb) in (0.05..0.9, 0.05..0.9),
    ) {
        let far_a = along(corner, heading, la);
        let far_b = along(corner, heading + opening, lb);
        let (da, db) = (la * sa, lb * sb);
        let a = Entity::Line { start: far_a, end: corner };
        let b = Entity::Line { start: far_b, end: corner };
        let joined = chamfer_lines(&a, &b, Chamfer::Distances(da, db), along(corner, heading, la * 0.95), along(corner, heading + opening, lb * 0.95))
            .expect("the distances fit");
        let Some(Entity::Line { start, end }) = &joined.joint else { panic!("a line: {:?}", joined.joint) };
        let scale = corner.x.abs().max(corner.y.abs()) + la.max(lb);
        let (cut_a, cut_b) = (along(corner, heading, da), along(corner, heading + opening, db));
        let matches = |x: Point, y: Point| dist(x, cut_a) < tol(scale) && dist(y, cut_b) < tol(scale);
        prop_assert!(matches(*start, *end) || matches(*end, *start), "{start:?} {end:?} {cut_a:?} {cut_b:?}");
        for (kept, far, cut) in [(&joined.a, far_a, cut_a), (&joined.b, far_b, cut_b)] {
            let (s, e) = ends(kept).expect("a line");
            let whole = (dist(s, far) < tol(scale) && dist(e, cut) < tol(scale)) || (dist(e, far) < tol(scale) && dist(s, cut) < tol(scale));
            prop_assert!(whole, "{kept:?}");
        }
    }

    /// A closed polygon whose sides are arcs (bulging out or in), offset out
    /// and back, is itself.
    #[test]
    fn a_closed_polyline_with_arcs_offset_out_and_back_is_itself(
        center in point(),
        (radius, turn) in (5.0..500.0, angle()),
        bulges in prop::collection::vec(-0.2..0.2f64, 5..9),
        share in 0.001..0.01,
    ) {
        let sides = bulges.len();
        let points: Vec<Point> = (0..sides).map(|i| along(center, turn + TAU * i as f64 / sides as f64, radius)).collect();
        let d = radius * share;
        let shape = Entity::Polyline { points: points.clone(), closed: true, bulges: bulges.clone(), widths: Vec::new() };
        // Beside the middle of the first side, out from the centre.
        let mid = bulge::point_at(points[0], points[1], bulges[0], 0.5);
        let out = (mid.y - center.y).atan2(mid.x - center.x);
        let moved = shape.offset(d, along(mid, out, d * 0.01)).expect("an offset");
        let back = moved.offset(d, along(mid, out, d * 0.99)).expect("an offset back");
        let Entity::Polyline { points: again, bulges: again_bulges, .. } = &back else { panic!("a polyline") };
        let scale = center.x.abs().max(center.y.abs()) + radius;
        prop_assert_eq!(again.len(), sides, "{:?}", back);
        for (q, r) in again.iter().zip(&points) {
            prop_assert!(dist(*q, *r) < tol(scale) * 10.0, "{q:?} {r:?}");
        }
        let again_bulges = if again_bulges.is_empty() { vec![0.0; sides] } else { again_bulges.clone() };
        for (q, r) in again_bulges.iter().zip(&bulges) {
            prop_assert!((q - r).abs() < 1e-6, "bulge {q} {r}");
        }
    }

    /// Cut at points along it, an open polyline with arcs falls into one more
    /// piece than there are points; the pieces lie on it and their lengths
    /// add up to its length.
    #[test]
    fn cut_polyline_pieces_lie_on_it_and_add_up(
        (points, bulges) in polyline_with_arcs(),
        picks in prop::collection::vec((any::<prop::sample::Index>(), 0.1..0.9f64), 1..4),
    ) {
        let segments = points.len() - 1;
        let mut cuts: Vec<(usize, f64)> = picks.iter().map(|(i, t)| (i.index(segments), *t)).collect();
        cuts.sort_by(|x, y| x.0.cmp(&y.0).then(x.1.total_cmp(&y.1)));
        cuts.dedup_by(|x, y| x.0 == y.0 && (x.1 - y.1).abs() < 0.05);
        let at: Vec<Point> = cuts.iter().map(|(i, t)| bulge::point_at(points[*i], points[i + 1], bulges[*i], *t)).collect();
        let shape = Entity::Polyline { points: points.clone(), closed: false, bulges: bulges.clone(), widths: Vec::new() };
        let pieces = shape.split_at(&at);
        prop_assert_eq!(pieces.len(), at.len() + 1, "{:?}", pieces);
        let length = shape.curve_length().expect("a length");
        let total: f64 = pieces.iter().map(|e| e.curve_length().expect("a length")).sum();
        let scale = points[0].x.abs().max(points[0].y.abs()) + length;
        prop_assert!((total - length).abs() < tol(scale), "{total} {length}");
        for piece in &pieces {
            let Entity::Polyline { points: inside, bulges: own, .. } = piece else { panic!("a polyline: {piece:?}") };
            for q in inside {
                prop_assert!(shape.distance_to(*q) < tol(scale), "{q:?}");
            }
            // The middle of each piece's segments is on the original too.
            for k in 0..inside.len() - 1 {
                let b = own.get(k).copied().unwrap_or(0.0);
                let q = bulge::point_at(inside[k], inside[k + 1], b, 0.5);
                prop_assert!(shape.distance_to(q) < tol(scale), "{q:?} off the original");
            }
        }
    }
}
