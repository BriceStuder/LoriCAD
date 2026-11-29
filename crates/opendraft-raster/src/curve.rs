//! Finding the circles and arcs in a traced line. A chain of pixel centres is
//! tried as a whole circle first; failing that, each stretch that a circle
//! fits within the tolerance (and that turns far enough to be a curve and not
//! a straight line) becomes an arc, and what lies between is simplified to
//! straight segments.

use crate::trace::simplify;

type P = (f64, f64);

/// The fewest points an arc is looked for in.
const MIN_POINTS: usize = 12;
/// An arc turns at least this far, in radians (about 29 degrees).
const MIN_SWEEP: f64 = 0.5;
/// An arc bulges at least this far from its chord, in pixels; less is a
/// straight line to within a pixel.
const MIN_SAGITTA: f64 = 1.0;
/// A whole circle's points go round at least this far.
const MIN_ROUND: f64 = std::f64::consts::TAU - 0.1;
/// A circle smaller than this, in pixels, is a speck.
const MIN_RADIUS: f64 = 3.0;

/// What a chain of points was found to be.
#[derive(Debug, Clone, PartialEq)]
pub enum Curve {
    /// The chain is a circle.
    Circle { center: P, radius: f64 },
    /// Points joined by straight segments and arcs: `mids[i]` is a point on
    /// the arc from `points[i]` to `points[i + 1]` (`None` for a straight
    /// segment). A closed path has one more segment, from its last point back
    /// to its first, and so one more entry in `mids`.
    Path {
        points: Vec<P>,
        mids: Vec<Option<P>>,
        closed: bool,
    },
}

struct Fit {
    center: P,
    radius: f64,
    /// How far round the points go, in radians.
    sweep: f64,
}

/// The circle through `points` (least squares), when none of them strays more
/// than `tolerance` from it and they go steadily round it.
fn fit(points: &[P], tolerance: f64) -> Option<Fit> {
    let n = points.len();
    if n < 3 {
        return None;
    }
    let nf = n as f64;
    let mx = points.iter().map(|p| p.0).sum::<f64>() / nf;
    let my = points.iter().map(|p| p.1).sum::<f64>() / nf;
    let (mut suu, mut suv, mut svv) = (0.0, 0.0, 0.0);
    let (mut suuu, mut svvv, mut suvv, mut suuv) = (0.0, 0.0, 0.0, 0.0);
    for p in points {
        let (u, v) = (p.0 - mx, p.1 - my);
        suu += u * u;
        suv += u * v;
        svv += v * v;
        suuu += u * u * u;
        svvv += v * v * v;
        suvv += u * v * v;
        suuv += u * u * v;
    }
    let det = suu * svv - suv * suv;
    if suu + svv < 1e-9 || det.abs() < 1e-9 * (suu + svv).powi(2) {
        return None;
    }
    let (bx, by) = (0.5 * (suuu + suvv), 0.5 * (suuv + svvv));
    let a = (bx * svv - by * suv) / det;
    let b = (by * suu - bx * suv) / det;
    let radius = (a * a + b * b + (suu + svv) / nf).sqrt();
    let center = (mx + a, my + b);
    if !radius.is_finite() || radius < 1.0 {
        return None;
    }
    let mut far = 0.0f64;
    let (mut signed, mut total) = (0.0, 0.0);
    let mut before = (points[0].1 - center.1).atan2(points[0].0 - center.0);
    for p in points {
        far = far.max(((p.0 - center.0).hypot(p.1 - center.1) - radius).abs());
        let now = (p.1 - center.1).atan2(p.0 - center.0);
        let mut step = now - before;
        if step > std::f64::consts::PI {
            step -= std::f64::consts::TAU;
        } else if step < -std::f64::consts::PI {
            step += std::f64::consts::TAU;
        }
        signed += step;
        total += step.abs();
        before = now;
    }
    // Steadily round: a little jitter is fine, doubling back is not.
    if far > tolerance || total - signed.abs() > 0.25 || signed.abs() > std::f64::consts::TAU + 0.2
    {
        return None;
    }
    Some(Fit {
        center,
        radius,
        sweep: signed.abs(),
    })
}

/// The longest stretch of `chain` from `from` that one circle fits.
fn longest(chain: &[P], from: usize, tolerance: f64) -> Option<(usize, Fit)> {
    let last = chain.len() - 1;
    let first = from + MIN_POINTS - 1;
    if first > last {
        return None;
    }
    let mut best = (first, fit(&chain[from..=first], tolerance)?);
    let (mut step, mut bad) = (MIN_POINTS, None);
    while best.0 < last {
        let j = (best.0 + step).min(last);
        match fit(&chain[from..=j], tolerance) {
            Some(f) => best = (j, f),
            None => {
                bad = Some(j);
                break;
            }
        }
        step *= 2;
    }
    if let Some(mut high) = bad {
        while high - best.0 > 1 {
            let j = (best.0 + high) / 2;
            match fit(&chain[from..=j], tolerance) {
                Some(f) => best = (j, f),
                None => high = j,
            }
        }
    }
    Some(best)
}

/// Whether `stretch`, which turns `sweep` round a circle of `radius`, is a
/// curve: it turns far enough, bulges far enough, and is not a corner between
/// two straight arms (which a polyline of two segments would follow to within
/// half the tolerance).
fn bends(stretch: &[P], radius: f64, sweep: f64, tolerance: f64) -> bool {
    sweep >= MIN_SWEEP
        && radius * (1.0 - (sweep / 2.0).cos()) >= MIN_SAGITTA
        && simplify(stretch, tolerance / 2.0).len() >= 4
}

/// Find the circles and arcs in `chain` (a line of pixel centres; closed when
/// its last point is its first), and straighten the rest within `tolerance`.
pub fn curves(chain: &[P], tolerance: f64) -> Curve {
    let n = chain.len();
    let closed = n > 3 && chain[0] == chain[n - 1];
    if closed {
        // The chain's last point is its first, so it goes the whole way round.
        if let Some(f) = fit(chain, tolerance) {
            if f.sweep >= MIN_ROUND && f.radius >= MIN_RADIUS {
                return Curve::Circle {
                    center: f.center,
                    radius: f.radius,
                };
            }
        }
    }
    let mut arcs: Vec<(usize, usize, P)> = Vec::new();
    let mut i = 0;
    while i + MIN_POINTS <= n {
        let Some((j, f)) = longest(chain, i, tolerance) else {
            i += 1;
            continue;
        };
        if bends(&chain[i..=j], f.radius, f.sweep, tolerance) {
            // A point halfway along, put on the circle.
            let m = chain[(i + j) / 2];
            let d = (m.0 - f.center.0).hypot(m.1 - f.center.1).max(1e-9);
            let mid = (
                f.center.0 + (m.0 - f.center.0) * f.radius / d,
                f.center.1 + (m.1 - f.center.1) * f.radius / d,
            );
            arcs.push((i, j, mid));
            i = j;
        } else {
            i += ((j - i) / 2).max(1);
        }
    }
    let mut path: (Vec<P>, Vec<Option<P>>) = (Vec::new(), Vec::new());
    let mut at = 0;
    for (from, to, mid) in arcs {
        if from > at {
            straight(&mut path, &chain[at..=from], tolerance);
        } else if path.0.is_empty() {
            add(&mut path, chain[from], None);
        }
        add(&mut path, chain[to], Some(mid));
        at = to;
    }
    if at < n - 1 || path.0.is_empty() {
        straight(&mut path, &chain[at..], tolerance);
    }
    let (mut points, mids) = path;
    let closed = closed && points.len() > 3 && points.first() == points.last();
    if closed {
        points.pop();
    }
    Curve::Path {
        points,
        mids,
        closed,
    }
}

/// Add `p` to the path, joined to the point before it by `mid`'s arc, or
/// straight.
fn add(path: &mut (Vec<P>, Vec<Option<P>>), p: P, mid: Option<P>) {
    if !path.0.is_empty() {
        path.1.push(mid);
    }
    path.0.push(p);
}

/// Add `line`, simplified, to the path; its first point is where the path is.
fn straight(path: &mut (Vec<P>, Vec<Option<P>>), line: &[P], tolerance: f64) {
    for (k, p) in simplify(line, tolerance).into_iter().enumerate() {
        if k > 0 || path.0.is_empty() {
            add(path, p, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Points every `step` radians round a circle, with a tiny wobble.
    fn round(c: P, r: f64, from: f64, to: f64, step: f64) -> Vec<P> {
        let mut out = Vec::new();
        let mut a = from;
        let mut k = 0;
        while a <= to + 1e-9 {
            let wobble = if k % 2 == 0 { 0.3 } else { -0.3 };
            out.push((c.0 + (r + wobble) * a.cos(), c.1 + (r + wobble) * a.sin()));
            a += step;
            k += 1;
        }
        out
    }

    #[test]
    fn a_closed_ring_of_points_is_a_circle() {
        let mut ring = round((50.0, 40.0), 20.0, 0.0, std::f64::consts::TAU - 0.05, 0.05);
        ring.push(ring[0]);
        let Curve::Circle { center, radius } = curves(&ring, 1.5) else {
            panic!("a circle was expected");
        };
        assert!((center.0 - 50.0).abs() < 0.5 && (center.1 - 40.0).abs() < 0.5);
        assert!((radius - 20.0).abs() < 0.5, "{radius}");
    }

    #[test]
    fn an_open_run_of_points_is_one_arc() {
        let run = round((0.0, 0.0), 30.0, 0.2, 1.8, 0.04);
        let Curve::Path {
            points,
            mids,
            closed,
        } = curves(&run, 1.5)
        else {
            panic!("a path was expected");
        };
        assert!(!closed);
        assert_eq!(points.len(), 2, "{points:?}");
        assert_eq!(mids.len(), 1);
        let mid = mids[0].expect("an arc");
        assert!((mid.0.hypot(mid.1) - 30.0).abs() < 0.1, "{mid:?}");
    }

    #[test]
    fn a_straight_line_stays_straight() {
        let line: Vec<P> = (0..100)
            .map(|k| (k as f64, 5.0 + 0.01 * k as f64))
            .collect();
        let Curve::Path { points, mids, .. } = curves(&line, 1.5) else {
            panic!("a path was expected");
        };
        assert_eq!(points.len(), 2);
        assert_eq!(mids, vec![None]);
    }

    #[test]
    fn a_line_then_an_arc_is_a_straight_segment_and_an_arc() {
        // Along the x axis to (40, 0), then a quarter circle of radius 15
        // turning up.
        let mut chain: Vec<P> = (0..=40).map(|k| (k as f64, 0.0)).collect();
        chain.extend(round(
            (40.0, 15.0),
            15.0,
            -std::f64::consts::FRAC_PI_2 + 0.04,
            0.0,
            0.04,
        ));
        let Curve::Path { points, mids, .. } = curves(&chain, 1.5) else {
            panic!("a path was expected");
        };
        assert_eq!(mids.len(), points.len() - 1);
        assert!(mids.iter().any(Option::is_some), "an arc: {points:?}");
        assert!(mids.iter().any(Option::is_none), "a line: {points:?}");
        let last = points[points.len() - 1];
        assert!(
            (last.0 - 55.0).abs() < 1.0 && (last.1 - 15.0).abs() < 1.0,
            "{last:?}"
        );
    }

    #[test]
    fn a_closed_square_is_not_a_circle() {
        let mut square: Vec<P> = (0..=20).map(|k| (k as f64, 0.0)).collect();
        square.extend((1..=20).map(|k| (20.0, k as f64)));
        square.extend((1..=20).map(|k| (20.0 - k as f64, 20.0)));
        square.extend((1..=20).map(|k| (0.0, 20.0 - k as f64)));
        let Curve::Path {
            points,
            mids,
            closed,
        } = curves(&square, 1.5)
        else {
            panic!("a path was expected");
        };
        assert!(closed);
        assert_eq!(points.len(), 4, "{points:?}");
        assert!(mids.iter().all(Option::is_none));
    }
}
