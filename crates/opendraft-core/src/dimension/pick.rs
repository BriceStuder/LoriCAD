//! Turning what the user picks into dimension points: the ends of an object
//! to dimension, and which way a linear dimension should run.

use std::f64::consts::FRAC_PI_2;

use super::sketch::{along, dist, sub, unit};
use super::{DimStyle, Dimension};
use crate::{arc, Curve, Entity, Point};

fn distance_to_segment(p: Point, a: Point, b: Point) -> f64 {
    let v = sub(b, a);
    let len_sq = v.0 * v.0 + v.1 * v.1;
    if len_sq == 0.0 {
        return dist(p, a);
    }
    let t = (((p.x - a.x) * v.0 + (p.y - a.y) * v.1) / len_sq).clamp(0.0, 1.0);
    dist(p, along(a, v, t))
}

/// The two points to measure between for an object clicked at `at`: a line's
/// ends, an arc's ends, or the nearest straight segment of a polyline or
/// rectangle. `None` for anything else (a circle, a curved polyline
/// segment, another dimension).
pub fn object_ends(entity: &Entity, at: Point) -> Option<(Point, Point)> {
    match entity {
        Entity::Arc {
            center,
            radius,
            start,
            end,
        } => Some((
            arc::point_at(*center, *radius, *start),
            arc::point_at(*center, *radius, *end),
        )),
        Entity::Dimension(_) | Entity::Circle { .. } => None,
        other => other
            .curves()
            .into_iter()
            .filter_map(|c| match c {
                Curve::Segment { a, b } => Some((a, b)),
                _ => None,
            })
            .min_by(|x, y| {
                distance_to_segment(at, x.0, x.1).total_cmp(&distance_to_segment(at, y.0, y.1))
            }),
    }
}

/// Where the lines through `first` and `second` cross, and for each the end
/// farther from the crossing (the point that names its ray): the vertex and
/// the two points an angular dimension between the lines is built on.
/// `None` for parallel lines or a line of no length.
pub fn lines_angle_points(
    first: (Point, Point),
    second: (Point, Point),
) -> Option<(Point, Point, Point)> {
    let (d1, d2) = (sub(first.1, first.0), sub(second.1, second.0));
    let cross = d1.0 * d2.1 - d1.1 * d2.0;
    let scale = (d1.0.hypot(d1.1) * d2.0.hypot(d2.1)).max(f64::MIN_POSITIVE);
    if !(cross.is_finite() && (cross / scale).abs() > 1e-9) {
        return None;
    }
    let between = sub(second.0, first.0);
    let t = (between.0 * d2.1 - between.1 * d2.0) / cross;
    let vertex = along(first.0, d1, t);
    let far = |(a, b): (Point, Point)| {
        if dist(vertex, a) >= dist(vertex, b) {
            a
        } else {
            b
        }
    };
    Some((vertex, far(first), far(second)))
}

/// Which way a linear dimension of `p1` to `p2` runs when its line is put
/// through `at`: horizontal (0) when `at` is above or below the points,
/// vertical (a quarter turn) when it is to the side. The diagonals of the
/// box the points span divide the two.
pub fn auto_rotation(p1: Point, p2: Point, at: Point) -> f64 {
    let centre = ((p1.x + p2.x) / 2.0, (p1.y + p2.y) / 2.0);
    let half = ((p1.x - p2.x).abs() / 2.0, (p1.y - p2.y).abs() / 2.0);
    let rel = ((at.x - centre.0).abs(), (at.y - centre.1).abs());
    if rel.0 * half.1 > rel.1 * half.0 || (half == (0.0, 0.0) && rel.0 > rel.1) {
        FRAC_PI_2
    } else {
        0.0
    }
}

impl Dimension {
    /// A radius or diameter of the circle of `radius` about `center`, its
    /// line pointing toward `toward`. Text clicked outside the circle stays
    /// where it was clicked; horizontal text starts there, after the turn of
    /// the line, as in AutoCAD. `None` for a radius that is not positive.
    pub fn radial_toward(
        center: Point,
        radius: f64,
        toward: Point,
        diameter: bool,
        style: &DimStyle,
    ) -> Option<Dimension> {
        if !(radius.is_finite() && radius > 1e-12) {
            return None;
        }
        let u = unit(sub(toward, center)).unwrap_or((1.0, 0.0));
        let chord = along(center, u, radius);
        let mut dim = if diameter {
            Dimension::diameter(center, chord, style)
        } else {
            Dimension::radius(center, chord, style)
        };
        if dist(center, toward) > radius {
            let dx = if u.0 < 0.0 { -1.0 } else { 1.0 };
            dim.text_pos =
                Some(super::radial::horizontal_text_after(&dim, toward, dx).unwrap_or(toward));
        }
        Some(dim)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    #[test]
    fn two_lines_give_their_crossing_and_far_ends() {
        let (v, a, b) =
            lines_angle_points((p(0.0, 0.0), p(4.0, 0.0)), (p(5.0, 1.0), p(5.0, 9.0))).unwrap();
        assert_eq!((v, a, b), (p(5.0, 0.0), p(0.0, 0.0), p(5.0, 9.0)));
        assert!(
            lines_angle_points((p(0.0, 0.0), p(1.0, 0.0)), (p(0.0, 1.0), p(5.0, 1.0))).is_none()
        );
        assert!(
            lines_angle_points((p(0.0, 0.0), p(0.0, 0.0)), (p(0.0, 1.0), p(5.0, 1.0))).is_none()
        );
    }

    #[test]
    fn a_line_gives_its_ends() {
        let line = Entity::Line {
            start: p(1.0, 2.0),
            end: p(5.0, 6.0),
        };
        assert_eq!(
            object_ends(&line, p(3.0, 4.0)),
            Some((p(1.0, 2.0), p(5.0, 6.0)))
        );
    }

    #[test]
    fn a_rectangle_gives_the_side_nearest_the_click() {
        let rect = Entity::Rectangle {
            min: p(0.0, 0.0),
            max: p(10.0, 4.0),
        };
        let (a, b) = object_ends(&rect, p(5.0, 3.9)).unwrap();
        assert!((a.y - 4.0).abs() < 1e-12 && (b.y - 4.0).abs() < 1e-12);
    }

    #[test]
    fn a_circle_has_no_ends() {
        let circle = Entity::Circle {
            center: p(0.0, 0.0),
            radius: 1.0,
        };
        assert_eq!(object_ends(&circle, p(1.0, 0.0)), None);
    }

    #[test]
    fn an_arc_gives_its_end_points() {
        let a = Entity::Arc {
            center: p(0.0, 0.0),
            radius: 10.0,
            start: 0.0,
            end: FRAC_PI_2,
        };
        let (s, e) = object_ends(&a, p(7.0, 7.0)).unwrap();
        assert!((s.x - 10.0).abs() < 1e-9 && (e.y - 10.0).abs() < 1e-9);
    }

    #[test]
    fn the_line_goes_across_the_way_the_cursor_is() {
        let (a, b) = (p(0.0, 0.0), p(10.0, 10.0));
        assert_eq!(auto_rotation(a, b, p(5.0, 30.0)), 0.0);
        assert_eq!(auto_rotation(a, b, p(30.0, 5.0)), FRAC_PI_2);
        assert_eq!(auto_rotation(p(0.0, 0.0), p(10.0, 0.0), p(5.0, 5.0)), 0.0);
        assert_eq!(
            auto_rotation(p(0.0, 0.0), p(0.0, 10.0), p(5.0, 5.0)),
            FRAC_PI_2
        );
    }

    #[test]
    fn a_click_outside_keeps_the_text_there() {
        let style = DimStyle::default();
        let inside =
            Dimension::radial_toward(p(0.0, 0.0), 10.0, p(3.0, 0.0), false, &style).unwrap();
        assert_eq!(inside.text_pos, None);
        assert_eq!(inside.measurement(), Some(10.0));
        let outside =
            Dimension::radial_toward(p(0.0, 0.0), 10.0, p(30.0, 0.0), true, &style).unwrap();
        // Horizontal text starts after the turn of the line at the click.
        let text = outside.text_pos.unwrap();
        assert!(text.y == 0.0 && text.x > 30.0, "{text:?}");
        assert_eq!(outside.measurement(), Some(20.0));
        assert!(Dimension::radial_toward(p(0.0, 0.0), 0.0, p(1.0, 0.0), false, &style).is_none());
    }
}
