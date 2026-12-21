//! Where two lines or circles cross, as plain numbers: the base of
//! [`crate::intersect`], and of the corners that offset and fillet join.
//!
//! Two circles' crossing is measured from the smaller one, so a huge circle
//! (the carrier of a nearly straight polyline arc, with a radius in the
//! millions) does not lose it to rounding.

use crate::Point;

const EPS: f64 = 1e-9;

fn distance(a: Point, b: Point) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

pub(crate) fn line_line(a: Point, b: Point, c: Point, d: Point) -> Vec<Point> {
    let (r, s) = ((b.x - a.x, b.y - a.y), (d.x - c.x, d.y - c.y));
    let denom = r.0 * s.1 - r.1 * s.0;
    // Parallel (or the same line): no single crossing.
    if denom.abs() <= 1e-12 * r.0.hypot(r.1) * s.0.hypot(s.1) {
        return Vec::new();
    }
    let t = ((c.x - a.x) * s.1 - (c.y - a.y) * s.0) / denom;
    vec![Point::new(a.x + t * r.0, a.y + t * r.1)]
}

pub(crate) fn line_circle(a: Point, b: Point, center: Point, radius: f64) -> Vec<Point> {
    let d = (b.x - a.x, b.y - a.y);
    let f = (a.x - center.x, a.y - center.y);
    let qa = d.0 * d.0 + d.1 * d.1;
    let qb = 2.0 * (f.0 * d.0 + f.1 * d.1);
    let qc = f.0 * f.0 + f.1 * f.1 - radius * radius;
    let mut disc = qb * qb - 4.0 * qa * qc;
    // A line that just touches the circle can come out a hair short.
    if disc < 0.0 {
        if disc < -1e-12 * (qb * qb + (4.0 * qa * qc).abs()) {
            return Vec::new();
        }
        disc = 0.0;
    }
    let root = disc.sqrt();
    let at = |t: f64| Point::new(a.x + t * d.0, a.y + t * d.1);
    if root == 0.0 {
        return vec![at(-qb / (2.0 * qa))];
    }
    vec![at((-qb - root) / (2.0 * qa)), at((-qb + root) / (2.0 * qa))]
}

pub(crate) fn circle_circle(c1: Point, r1: f64, c2: Point, r2: f64) -> Vec<Point> {
    // Measured from the smaller circle: the half-chord is the square root of
    // r1² - along², which for a radius in the millions (a nearly straight
    // arc) is the difference of two numbers near 10^14 and loses a tenth.
    let (c1, r1, c2, r2) = if r1 <= r2 {
        (c1, r1, c2, r2)
    } else {
        (c2, r2, c1, r1)
    };
    let d = distance(c1, c2);
    // Concentric circles never cross (equal ones overlap everywhere).
    if d < EPS || d > r1 + r2 + EPS * (1.0 + r1 + r2) || d < (r1 - r2).abs() - EPS * (1.0 + r1 + r2)
    {
        return Vec::new();
    }
    let along = (r1 * r1 - r2 * r2 + d * d) / (2.0 * d);
    let h_sq = r1 * r1 - along * along;
    let h = if h_sq > 0.0 { h_sq.sqrt() } else { 0.0 };
    let (ux, uy) = ((c2.x - c1.x) / d, (c2.y - c1.y) / d);
    let base = Point::new(c1.x + along * ux, c1.y + along * uy);
    if h < EPS * (1.0 + r1) {
        return vec![base];
    }
    vec![
        Point::new(base.x - h * uy, base.y + h * ux),
        Point::new(base.x + h * uy, base.y - h * ux),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bulge::arc_of;

    /// A polyline corner where a nearly straight arc (a bulge of a
    /// millionth over 221 units: a radius of about 25 million) meets a
    /// real one, as a file's rounding leaves them.
    fn corner() -> (Point, (Point, f64), (Point, f64)) {
        let (a, at, c) = (
            Point::new(0.0, 0.0),
            Point::new(221.23, 0.0),
            Point::new(226.0, 1.5),
        );
        let flat = arc_of(a, at, -2.2e-6).expect("an arc");
        let bend = arc_of(at, c, 0.33).expect("an arc");
        (at, (flat.center, flat.radius), (bend.center, bend.radius))
    }

    #[test]
    fn a_huge_circle_and_a_small_one_cross_where_both_are() {
        let (at, (c1, r1), (c2, r2)) = corner();
        for found in [circle_circle(c1, r1, c2, r2), circle_circle(c2, r2, c1, r1)] {
            let nearest = found
                .iter()
                .map(|q| distance(*q, at))
                .fold(f64::INFINITY, f64::min);
            assert!(nearest < 1e-6, "{found:?}");
        }
    }
}
