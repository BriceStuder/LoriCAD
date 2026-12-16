//! Radius and diameter dimensions.

use std::f64::consts::FRAC_PI_2;

use super::centre::centre_segments;
use super::font;
use super::sketch::{
    along, direction, dist, dot, outside_box, readable, sub, unit, words_width, Sketch,
};
use super::{Arrow, Built, DimKind, DimStyle, Dimension};
use crate::Point;

/// The arrowheads at the far end of the line and at the point on the circle,
/// and the length they take. In AutoCAD the point has the second one, on a
/// radius too, which has no other.
fn arrowheads(dim: &Dimension, s: &DimStyle) -> ([Arrow; 2], f64) {
    let [first, second] = s.arrows();
    match &dim.kind {
        DimKind::Radial { diameter: true, .. } => ([first, second], s.arrow_room()),
        _ if second == Arrow::None => ([Arrow::None; 2], 0.0),
        _ => ([Arrow::None, second], s.arrow_size),
    }
}

pub(super) fn build(dim: &Dimension) -> Option<Built> {
    let DimKind::Radial {
        center,
        chord_point,
        diameter,
        leader_length,
        jog,
    } = &dim.kind
    else {
        return None;
    };
    if jog.is_some() {
        return super::jogged::build(dim);
    }
    let (c, pt) = (*center, *chord_point);
    let r = dist(c, pt);
    let u = unit(sub(pt, c))?;
    let s = dim.style.resolved();
    let label = dim.label();
    let (h, g) = (s.text_height, s.text_gap);
    let ([at_far, at_point], size) = arrowheads(dim, &s);
    // Words after AutoCAD's `\X` go below the line, the rest above it.
    let (contents, below) = dim.contents_parts();
    let width = words_width(&contents, below.as_deref(), h);
    // Several lines of text stand taller than one.
    let th = font::contents_height(&contents, h);
    let clearance = if label.is_empty() {
        0.0
    } else {
        width + 2.0 * g
    };
    let has_text = !label.is_empty();
    let far = Point::new(2.0 * c.x - pt.x, 2.0 * c.y - pt.y);

    // Room for the text on the line inside the circle.
    let room = if *diameter {
        2.0 * r - 2.0 * size
    } else {
        r - size
    };
    let text_in = match dim.text_pos {
        Some(pos) => dist(c, pos) <= r,
        None => s.text_inside || room >= clearance,
    };
    let horizontal = if text_in {
        s.inside_horizontal
    } else {
        s.outside_horizontal
    };
    // Long enough for an arrowhead outside the circle to lie on it: AutoCAD
    // writes a length of 0 for a line it places itself.
    let leader = leader_length.max(size);
    let line_angle = u.1.atan2(u.0);
    let sx = |dx: f64| if dx < 0.0 { -1.0 } else { 1.0 };

    let (centre, text_angle) = match (dim.text_pos, text_in) {
        (Some(pos), _) => {
            let angle = if horizontal {
                0.0
            } else {
                readable(line_angle)
            };
            (pos, angle)
        }
        (None, true) => {
            let angle = if horizontal {
                0.0
            } else {
                readable(line_angle)
            };
            let on_line = if *diameter {
                c
            } else {
                along(c, u, (r - size) / 2.0)
            };
            let up = direction(angle + FRAC_PI_2);
            let lift = match s.text_above {
                // Split words sit on both sides of the line.
                _ if below.is_some() => 0.0,
                0 => 0.0,
                4 => -(g + th / 2.0),
                _ => g + th / 2.0,
            };
            (along(on_line, up, lift), angle)
        }
        (None, false) => {
            let reach = r + leader;
            let end = along(c, u, reach);
            if horizontal {
                let dx = sx(u.0);
                let landing = Point::new(end.x + dx * size, end.y);
                (
                    Point::new(landing.x + dx * (g + width / 2.0), landing.y),
                    0.0,
                )
            } else {
                let angle = readable(line_angle);
                (along(end, u, g + width / 2.0), angle)
            }
        }
    };

    let text_angle = dim.text_angle.unwrap_or(text_angle);
    let mut out = Sketch::default();
    let back = (-u.0, -u.1);
    // A style that moves the text out first (DIMATFIT 2) leaves them inside,
    // with the line between them, in a circle with room for them.
    let left_in = !text_in && s.fit == 2 && r >= size;
    // Text across the circle from the point: the line to it runs back
    // through the circle, from an arrowhead inside.
    let across = dot(u, sub(centre, pt)) <= 0.0;
    if text_in || left_in || across {
        // Arrows touch the circle from inside.
        out.arrow(at_point, pt, back, size);
        out.arrow(at_far, far, u, size);
    } else {
        out.arrow(at_point, pt, u, size);
        // The far end has one only when a line goes there (DIMTOFL), with a
        // piece of line behind it.
        if *diameter && s.force_line {
            out.arrow(at_far, far, back, size);
            if at_far != Arrow::Tick {
                out.line(far, along(far, back, 2.0 * size));
            }
        }
    }
    // Centre mark.
    // Text centred on a diameter would sit on top of the mark.
    if !(*diameter && text_in && has_text && dim.text_pos.is_none()) {
        for (a, b) in centre_segments(c, r, s.centre_mark) {
            out.line(a, b);
        }
    }

    let breaks =
        text_in && has_text && s.text_above == 0 && dim.text_pos.is_none() && below.is_none();
    let draw = |out: &mut Sketch, a: Point, b: Point| {
        if breaks {
            for (x, y) in outside_box(a, b, centre, text_angle, (width / 2.0 + g, th / 2.0 + g)) {
                out.line(x, y);
            }
        } else {
            out.line(a, b);
        }
    };
    let inner_start = if *diameter { far } else { c };
    if text_in || left_in || s.force_line {
        draw(&mut out, inner_start, pt);
    }
    // Text left free (DIMTMOVE 2) has no line to it.
    let free = dim.text_pos.is_some() && s.text_move == 2;
    if !text_in && !free {
        // From the circle out to the text, with a landing for horizontal text.
        let stop = |toward: Point| {
            let dir = unit(sub(toward, pt)).unwrap_or(u);
            along(centre, dir, -(width / 2.0 + g))
        };
        if horizontal {
            let dx = sx(centre.x - pt.x);
            let edge = Point::new(centre.x - dx * (width / 2.0 + g), centre.y);
            if dim.text_pos.is_some() {
                // The line goes on from the circle as the dimension line,
                // then turns along the text, as in AutoCAD.
                match knee(c, u, r, centre.y, edge.x, dx) {
                    Some(k) => out.polyline(vec![pt, k, edge]),
                    None => out.line(pt, edge),
                }
            } else {
                out.polyline(vec![pt, Point::new(edge.x - dx * size, edge.y), edge]);
            }
        } else {
            out.line(
                pt,
                if dim.text_pos.is_some() {
                    stop(centre)
                } else {
                    along(c, u, r + leader)
                },
            );
        }
    }
    if has_text {
        out.words(&s, &contents, below.as_deref(), width, centre, text_angle);
    }
    Some(Built {
        pieces: out.pieces,
        text_centre: centre,
    })
}

/// Where the line from the circle along `u` meets the row of the text at
/// height `y`, if it does so outside the circle and before the text's near
/// `edge`, which lies on the `dx` side of it.
fn knee(c: Point, u: (f64, f64), r: f64, y: f64, edge: f64, dx: f64) -> Option<Point> {
    if u.1.abs() < 1e-9 {
        return None;
    }
    let t = (y - c.y) / u.1;
    let k = along(c, u, t);
    (t >= r && (edge - k.x) * dx >= 0.0).then_some(k)
}

/// How far the centre of horizontal text outside the circle sits from the
/// turn of its line: the landing, the gap and half the text. `None` when
/// the style puts outside text along the line instead.
fn landing_reach(dim: &Dimension) -> Option<f64> {
    let s = dim.style.resolved();
    if !s.outside_horizontal {
        return None;
    }
    let (_, size) = arrowheads(dim, &s);
    let (above, below) = dim.contents_parts();
    let width = below
        .iter()
        .fold(font::contents_width(&above, s.text_height), |w, below| {
            w.max(font::contents_width(below, s.text_height))
        });
    Some(size + s.text_gap + width / 2.0)
}

/// The side, left (-1) or right (1), that a landing runs toward.
fn side(dx: f64) -> f64 {
    if dx < 0.0 {
        -1.0
    } else {
        1.0
    }
}

/// The centre of horizontal text outside the circle whose line turns at
/// `knee`, the landing running toward `dx`. `None` when the style puts
/// outside text along the line instead.
pub(super) fn horizontal_text_after(dim: &Dimension, knee: Point, dx: f64) -> Option<Point> {
    let reach = landing_reach(dim)?;
    Some(Point::new(knee.x + side(dx) * reach, knee.y))
}

/// With the text moved to `to` and, while the text moves the dimension
/// line (DIMTMOVE 0), the line turned about the centre to stay in line
/// with the line to the text, as in AutoCAD. `None` for a dimension that
/// is not a radius or diameter without a jog.
pub(super) fn text_moved(dim: &Dimension, to: Point) -> Option<Dimension> {
    let DimKind::Radial {
        center,
        chord_point,
        jog: None,
        ..
    } = &dim.kind
    else {
        return None;
    };
    let (c, r) = (*center, dist(*center, *chord_point));
    let mut out = dim.clone();
    out.text_pos = Some(to);
    if dim.style.resolved().text_move != 0 {
        return Some(out);
    }
    // Horizontal text outside the circle: the line points at the turn
    // before the landing; otherwise at the text itself.
    let toward = match landing_reach(dim) {
        Some(reach) if dist(c, to) > r => {
            let knee = Point::new(to.x - side(to.x - c.x) * reach, to.y);
            if dist(c, knee) > r {
                knee
            } else {
                to
            }
        }
        _ => to,
    };
    if let (Some(u), DimKind::Radial { chord_point, .. }) = (unit(sub(toward, c)), &mut out.kind) {
        *chord_point = along(c, u, r);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Entity;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn has_line(d: &Dimension, f: impl Fn(Point, Point) -> bool) -> bool {
        d.picture().into_iter().any(|e| match e {
            Entity::Line { start, end } => f(start, end),
            _ => false,
        })
    }

    #[test]
    fn the_point_on_the_circle_has_the_second_arrowhead() {
        type Make = fn(Point, Point, &DimStyle) -> Dimension;
        // Where the filled arrowheads, tapering to their tip, have it.
        let tips_of = |make: Make, arrow, arrow2| -> Vec<f64> {
            let style = DimStyle {
                arrow,
                arrow2,
                ..DimStyle::default()
            };
            let d = make(p(0.0, 0.0), p(50.0, 0.0), &style);
            let tip = |e: Entity| match e {
                Entity::Polyline { points, widths, .. } if !widths.is_empty() => {
                    points.last().map(|p| p.x)
                }
                _ => None,
            };
            d.picture().into_iter().filter_map(tip).collect()
        };
        let tips = |arrow, arrow2| tips_of(Dimension::diameter, arrow, arrow2);
        let far: Vec<f64> = tips(Arrow::Closed, Some(Arrow::None));
        assert!(far.len() == 1 && (far[0] + 50.0).abs() < 1e-9, "{far:?}");
        let near: Vec<f64> = tips(Arrow::None, Some(Arrow::Closed));
        assert!(near.len() == 1 && (near[0] - 50.0).abs() < 1e-9, "{near:?}");
        assert_eq!(tips(Arrow::Closed, None).len(), 2);
        let radius = |arrow, arrow2| tips_of(Dimension::radius, arrow, arrow2).len();
        assert_eq!(radius(Arrow::Closed, Some(Arrow::None)), 0);
        assert_eq!(radius(Arrow::None, Some(Arrow::Closed)), 1);
    }

    /// The base and the tip of each filled arrowhead.
    fn arrowheads_of(d: &Dimension) -> Vec<(Point, Point)> {
        let ends = |e: Entity| match e {
            Entity::Polyline { points, widths, .. } if !widths.is_empty() => {
                Some((points[0], points[1]))
            }
            _ => None,
        };
        d.picture().into_iter().filter_map(ends).collect()
    }

    /// AutoCAD's own pictures of a circle of radius 10 about (195, 5) and of
    /// a radius to (314, 9), with arrowheads 4 long.
    #[test]
    fn text_outside_takes_one_arrowhead_outside_with_it() {
        let near = |a: Point, b: Point| dist(a, b) < 1e-3;
        let style = DimStyle {
            arrow_size: 4.0,
            ..DimStyle::default()
        };
        let mut d = Dimension::diameter(p(195.0, 5.0), p(205.0, 5.0), &style);
        let heads = arrowheads_of(&d);
        assert_eq!(heads.len(), 1, "none at the far end");
        assert!(near(heads[0].0, p(209.0, 5.0)) && near(heads[0].1, p(205.0, 5.0)));

        // With DIMTOFL both, outside, and a piece of line past the far one.
        d.style.force_line = true;
        let heads = arrowheads_of(&d);
        assert_eq!(heads.len(), 2);
        assert!(near(heads[1].0, p(181.0, 5.0)) && near(heads[1].1, p(185.0, 5.0)));
        assert!(has_line(&d, |a, b| near(a, p(185.0, 5.0)) && near(b, p(177.0, 5.0))));
        assert!(has_line(&d, |a, b| near(a, p(185.0, 5.0)) && near(b, p(205.0, 5.0))));

        let mut d = Dimension::radius(p(300.0, 5.0), p(314.0, 9.0), &style);
        let heads = arrowheads_of(&d);
        assert_eq!(heads.len(), 1);
        assert!(near(heads[0].0, p(317.846, 10.099)) && near(heads[0].1, p(314.0, 9.0)));
        // AutoCAD writes no length for the line: the arrowhead stays on it.
        if let DimKind::Radial { leader_length, .. } = &mut d.kind {
            *leader_length = 0.0;
        }
        assert!(near(leader(&d)[1], p(317.846, 10.099)));
    }

    /// AutoCAD's own pictures with DIMATFIT 2: circles of radius 10 and 3,
    /// arrowheads 4 long.
    #[test]
    fn moving_the_text_out_first_leaves_the_arrowheads_where_they_fit() {
        let style = DimStyle {
            arrow_size: 4.0,
            fit: 2,
            ..DimStyle::default()
        };
        let across = |a: Point, b: Point| (b.x - a.x).abs() > 19.0;
        let wide = Dimension::diameter(p(0.0, 0.0), p(10.0, 0.0), &style);
        let bases: Vec<f64> = arrowheads_of(&wide).iter().map(|h| h.0.x).collect();
        assert_eq!(bases, [6.0, -6.0]);
        assert!(has_line(&wide, across), "the line between them");
        let small = Dimension::diameter(p(0.0, 0.0), p(3.0, 0.0), &style);
        let bases: Vec<f64> = arrowheads_of(&small).iter().map(|h| h.0.x).collect();
        assert_eq!(bases, [7.0]);
        let radius = Dimension::radius(p(0.0, 0.0), p(10.0, 0.0), &style);
        assert_eq!(arrowheads_of(&radius)[0].0.x, 6.0);
    }

    #[test]
    fn ticks_have_no_line_behind_the_far_one() {
        let style = DimStyle {
            arrow: Arrow::Tick,
            force_line: true,
            ..DimStyle::default()
        };
        let d = Dimension::diameter(p(0.0, 0.0), p(3.0, 0.0), &style);
        assert!(d.text_centre().unwrap().x > 3.0);
        assert!(!has_line(&d, |a, b| a.y == 0.0 && b.y == 0.0 && b.x < -3.1));
    }

    /// The text across the circle: the line runs back through it, from an
    /// arrowhead inside.
    #[test]
    fn text_across_the_circle_leaves_the_arrowhead_inside() {
        let style = DimStyle::default();
        let mut d = Dimension::radius(p(0.0, 0.0), p(-12.0, 0.0), &style);
        d.text_pos = Some(p(30.0, 0.0));
        let heads = arrowheads_of(&d);
        assert!(heads.len() == 1 && heads[0].0.x > -12.0, "{heads:?}");
        d.text_pos = Some(p(-30.0, 0.0));
        assert!(arrowheads_of(&d)[0].0.x < -12.0);
    }

    #[test]
    fn a_radius_dimension_has_a_line_to_the_centre() {
        let d = Dimension::radius(p(0.0, 0.0), p(50.0, 0.0), &DimStyle::default());
        assert!(has_line(&d, |a, b| {
            let (lo, hi) = (a.x.min(b.x), a.x.max(b.x));
            a.y.abs() < 1e-9 && b.y.abs() < 1e-9 && lo.abs() < 1e-9 && (hi - 50.0).abs() < 1e-9
        }));
        let c = d.text_centre().unwrap();
        assert!(c.x > 0.0 && c.x < 50.0, "text between centre and circle");
    }

    #[test]
    fn a_small_circle_puts_the_text_outside() {
        let d = Dimension::radius(p(0.0, 0.0), p(3.0, 0.0), &DimStyle::default());
        let c = d.text_centre().unwrap();
        assert!(c.x > 3.0, "outside the circle: {c:?}");
    }

    #[test]
    fn a_diameter_has_two_arrows_and_text_at_the_centre() {
        let style = DimStyle {
            text_above: 0,
            ..DimStyle::default()
        };
        let d = Dimension::diameter(p(10.0, 10.0), p(40.0, 10.0), &style);
        let arrows = d
            .picture()
            .iter()
            .filter(|e| matches!(e, Entity::Polyline { widths, .. } if widths.first().is_some_and(|w| w.0 > 0.0)))
            .count();
        assert_eq!(arrows, 2);
        let c = d.text_centre().unwrap();
        assert!((c.x - 10.0).abs() < 1e-9 && (c.y - 10.0).abs() < 1e-9);
    }

    #[test]
    fn the_centre_mark_can_be_turned_off() {
        let on = Dimension::radius(p(0.0, 0.0), p(50.0, 0.0), &DimStyle::default());
        let off = Dimension::radius(
            p(0.0, 0.0),
            p(50.0, 0.0),
            &DimStyle {
                centre_mark: 0.0,
                ..DimStyle::default()
            },
        );
        assert!(on.picture().len() > off.picture().len());
    }

    #[test]
    fn text_moved_freely_has_no_line_to_it() {
        let mut d = Dimension::radius(p(0.0, 0.0), p(50.0, 0.0), &DimStyle::default());
        d.text_pos = Some(p(80.0, 30.0));
        d.style.text_move = 2;
        assert!(!has_line(&d, |a, _| a == p(50.0, 0.0)));
        d.style.text_move = 1;
        assert!(has_line(&d, |a, _| a == p(50.0, 0.0)));
    }

    #[test]
    fn user_text_outside_gets_a_leader_to_it() {
        let mut d = Dimension::radius(p(0.0, 0.0), p(50.0, 0.0), &DimStyle::default());
        d.text_pos = Some(p(80.0, 30.0));
        assert_eq!(d.text_centre(), Some(p(80.0, 30.0)));
        assert!(has_line(&d, |a, _| a == p(50.0, 0.0)));
    }

    fn horizontal_outside() -> DimStyle {
        DimStyle {
            outside_horizontal: true,
            ..DimStyle::default()
        }
    }

    /// The bent line drawn from the circle out to the text.
    fn leader(d: &Dimension) -> Vec<Point> {
        d.picture()
            .into_iter()
            .find_map(|e| match e {
                Entity::Polyline { points, closed, .. } if !closed && points.len() == 3 => {
                    Some(points)
                }
                _ => None,
            })
            .unwrap()
    }

    #[test]
    fn a_diameter_placed_outside_goes_on_in_line_then_turns_to_the_text() {
        // Clicked up and to the right of a circle of radius 30.
        let at = p(60.0, 30.0);
        let d =
            Dimension::radial_toward(p(0.0, 0.0), 30.0, at, true, &horizontal_outside()).unwrap();
        let points = leader(&d);
        assert_eq!(points.len(), 3);
        // The turn is where it was clicked, on the line through the centre.
        assert!(dist(points[1], at) < 1e-9, "{points:?}");
        // Then a level landing to the text, which starts after it.
        assert!((points[2].y - at.y).abs() < 1e-9);
        assert!(points[2].x > at.x);
        assert!(d.text_centre().unwrap().x > points[2].x);
    }

    #[test]
    fn moving_the_text_turns_the_line_about_the_centre() {
        let d = Dimension::diameter(p(0.0, 0.0), p(30.0, 0.0), &horizontal_outside());
        let to = p(-50.0, -60.0);
        let moved = d.with_grip_moved(2, to).unwrap();
        assert_eq!(moved.text_centre(), Some(to));
        let points = leader(&moved);
        // Arrow, turn and centre all on one line, the turn level with the
        // text and on the side the text faces.
        let (a, k) = (points[0], points[1]);
        assert!((a.x * k.y - a.y * k.x).abs() < 1e-6, "{points:?}");
        assert!((dist(a, p(0.0, 0.0)) - 30.0).abs() < 1e-9);
        assert!((k.y - to.y).abs() < 1e-9 && k.x > to.x);
    }

    #[test]
    fn text_moved_freely_leaves_the_line_where_it_was() {
        let mut d = Dimension::diameter(p(0.0, 0.0), p(30.0, 0.0), &horizontal_outside());
        d.style.text_move = 1;
        let moved = d.with_grip_moved(2, p(50.0, 60.0)).unwrap();
        assert_eq!(moved.points(), d.points());
    }

    #[test]
    fn text_moved_level_with_the_circle_gets_a_straight_line() {
        let mut d = Dimension::diameter(p(0.0, 0.0), p(30.0, 0.0), &horizontal_outside());
        d.text_pos = Some(p(80.0, 0.0));
        assert!(has_line(&d, |a, b| a == p(30.0, 0.0) && b.y.abs() < 1e-9));
    }

    #[test]
    fn text_moved_off_the_line_bends_where_the_line_reaches_its_row() {
        let mut d = Dimension::diameter(p(0.0, 0.0), p(30.0, 30.0), &horizontal_outside());
        d.text_pos = Some(p(100.0, 40.0));
        let points = leader(&d);
        assert!(dist(points[1], p(40.0, 40.0)) < 1e-9, "{points:?}");
    }
}
