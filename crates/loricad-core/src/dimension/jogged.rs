//! Jogged radius dimensions: the line heads for a centre shown elsewhere,
//! with a jog where the real centre is too far off the drawing to reach.
//!
//! As in AutoCAD, the line is two lines parallel to the radius, one from the
//! circle and one from the centre shown, joined by the jog.

use std::f64::consts::FRAC_PI_2;

use super::font;
use super::sketch::{
    along, cross, direction, dist, dot, left, outside_box, readable, sub, unit, words_width, Sketch,
};
use super::{Arrow, Built, DimKind, Dimension};

pub(super) fn build(dim: &Dimension) -> Option<Built> {
    let DimKind::Radial {
        center,
        chord_point,
        jog: Some((shown, at)),
        ..
    } = &dim.kind
    else {
        return None;
    };
    let s = dim.style.resolved();
    let label = dim.label();
    let (h, g) = (s.text_height, s.text_gap);
    // The arrowhead on the circle is the second one, as on any radius.
    let [_, arrow] = s.arrows();
    let size = if arrow == Arrow::None {
        0.0
    } else {
        s.arrow_size
    };
    // Words after AutoCAD's `\X` go below the line, the rest above it.
    let (contents, below) = dim.contents_parts();
    let width = words_width(&contents, below.as_deref(), h);
    let pt = *chord_point;
    if dist(*shown, pt) < 1e-12 {
        return None;
    }
    let dir = unit(sub(*center, pt))?;
    let to_shown = sub(*shown, pt);
    let (reach, aside) = (dot(to_shown, dir), cross(dir, to_shown));
    // The jog crosses at 45 degrees (`DIMJOGANG`), its middle level with the
    // point given for it, and leans back over the two lines.
    let half = aside.abs() / 2.0;
    let jog = dot(sub(*at, pt), dir).clamp(size + half, (reach - half).max(size + half));
    let end = along(pt, dir, jog + half);
    let start = along(along(pt, dir, jog - half), left(dir), aside);

    let has_text = !label.is_empty();
    let horizontal = s.inside_horizontal;
    let angle = dim.text_angle.unwrap_or(if horizontal {
        0.0
    } else {
        readable(dir.1.atan2(dir.0))
    });
    let tall = font::contents_height(&contents, h) / 2.0 + g;
    let lift = if s.text_above == 0 || below.is_some() {
        (0.0, 0.0)
    } else {
        let rise = if s.text_above == 4 { -tall } else { tall };
        let up = direction(angle + FRAC_PI_2);
        (up.0 * rise, up.1 * rise)
    };
    // The text goes midway between the arrowhead and the jog.
    let centre = dim
        .text_pos
        .unwrap_or_else(|| along(pt, dir, (size + jog + half) / 2.0).translated(lift.0, lift.1));

    let mut out = Sketch::default();
    out.arrow(arrow, pt, dir, size);
    // The line stops on both sides of text that is on it or across it.
    if has_text && below.is_none() && (s.text_above == 0 || horizontal) {
        for (a, b) in [(pt, end), (end, start), (start, *shown)] {
            for (a, b) in outside_box(a, b, centre, angle, (width / 2.0 + g, tall)) {
                out.line(a, b);
            }
        }
    } else {
        let mut path = vec![pt, end, start, *shown];
        path.dedup();
        out.polyline(path);
    }
    if has_text {
        out.words(&s, &contents, below.as_deref(), width, centre, angle);
    }
    Some(Built {
        pieces: out.pieces,
        text_centre: centre,
        // Text left free (`DIMTMOVE` 2) is where the file says.
        text_lift: if s.text_move == 2 { (0.0, 0.0) } else { lift },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DimStyle, Entity, Point};

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn jogged() -> Dimension {
        Dimension::jogged(
            p(0.0, 0.0),
            p(50.0, 0.0),
            p(30.0, 4.0),
            p(40.0, 2.0),
            &DimStyle::default(),
        )
    }

    #[test]
    fn it_still_measures_the_real_radius() {
        assert_eq!(jogged().measurement(), Some(50.0));
        assert_eq!(jogged().label(), "R50.00");
    }

    /// The first jogged radius of a drawing AutoCAD 2018 saved, as it drew it.
    #[test]
    fn the_lines_and_the_text_are_where_autocad_draws_them() {
        let style = DimStyle {
            arrow_size: 2.5,
            text_height: 2.5,
            text_gap: 0.625,
            text_above: 1,
            inside_horizontal: false,
            ..DimStyle::default()
        };
        let d = Dimension::jogged(
            p(350.0, 50.0),
            p(314.4543577846481, 14.83599397824267),
            p(331.390253575777, 20.50513459098784),
            p(324.9288702133848, 19.65558531476111),
            &style,
        );
        let pieces = d.picture();
        let points = pieces
            .iter()
            .find_map(|e| match e {
                Entity::Polyline { points, .. } if points.len() == 4 => Some(points.clone()),
                _ => None,
            })
            .expect("a jogged polyline");
        let drawn = [
            p(314.4543577846481, 14.83599397824267),
            p(324.9589447252379, 25.22779830117708),
            p(324.8987957015318, 14.08337232834515),
            p(331.390253575777, 20.50513459098784),
        ];
        for (ours, theirs) in points.iter().zip(drawn) {
            assert!(dist(*ours, theirs) < 1e-6, "{ours:?} {theirs:?}");
        }
        let text = d.text_centre().unwrap();
        assert!(dist(text, p(319.2580526543152, 22.26274905526461)) < 0.05);
    }

    #[test]
    fn text_on_the_line_cuts_it() {
        let mut d = jogged();
        d.style.text_above = 0;
        d.style.text_height = 0.5;
        d.style.arrow_size = 0.5;
        let centre = d.text_centre().unwrap();
        let lines = d.picture().into_iter().filter_map(|e| match e {
            Entity::Line { start, end } => Some((start, end)),
            _ => None,
        });
        let lines: Vec<_> = lines.collect();
        assert_eq!(lines.len(), 4, "the first line in two, the jog, the last");
        let middle = |(a, b): &(Point, Point)| p((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
        assert!(lines.iter().all(|l| dist(middle(l), centre) > 0.5));
    }

    #[test]
    fn it_moves_with_its_points_and_shows_grips_for_the_jog() {
        let moved = jogged().translated(10.0, 0.0);
        assert_eq!(moved.points()[2], p(40.0, 4.0));
        assert_eq!(jogged().grips().len(), 5, "four points and the text");
        let dragged = jogged().with_grip_moved(3, p(41.0, 2.0)).unwrap();
        assert_eq!(dragged.points()[3], p(41.0, 2.0));
    }

    #[test]
    fn a_shown_centre_on_the_circle_point_draws_nothing() {
        let d = Dimension::jogged(
            p(0.0, 0.0),
            p(50.0, 0.0),
            p(50.0, 0.0),
            p(40.0, 2.0),
            &DimStyle::default(),
        );
        assert!(d.picture().is_empty());
    }
}
