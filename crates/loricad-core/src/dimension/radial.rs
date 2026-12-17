//! Radius and diameter dimensions.

use std::f64::consts::FRAC_PI_2;

use super::centre::centre_segments;
use super::font;
use super::sketch::{
    along, cross, direction, dist, dot, outside_box, readable, sub, unit, words_width, Sketch,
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

    let angle = if horizontal {
        0.0
    } else {
        readable(line_angle)
    };
    let (centre, text_angle) = match (dim.text_pos, text_in) {
        (Some(pos), _) => (pos, angle),
        (None, true) => {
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
                    angle,
                )
            } else {
                (along(end, u, g + width / 2.0), angle)
            }
        }
    };

    let text_angle = dim.text_angle.unwrap_or(text_angle);
    // Moved text stands over the line; horizontal text outside the circle
    // also starts a gap after the turn of the line.
    let text_lift = if s.text_above == 0 || below.is_some() {
        (0.0, 0.0)
    } else {
        let rise = if s.text_above == 4 { -1.0 } else { 1.0 } * (g + th / 2.0);
        let up = direction(text_angle + FRAC_PI_2);
        let after = if horizontal && !text_in {
            sx(centre.x - pt.x) * (g + width / 2.0)
        } else {
            0.0
        };
        (up.0 * rise + after, up.1 * rise)
    };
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
    let anchor = centre.translated(-text_lift.0, -text_lift.1);
    let lifted = dim.text_pos.is_some() && text_lift != (0.0, 0.0);
    // On the line, past its end at the circle.
    let out_to = sub(anchor, c);
    let on_line = cross(u, out_to).abs() <= 1e-6 * r && u.0 * out_to.0 + u.1 * out_to.1 > r;
    if !text_in && !free && lifted && on_line {
        // The line runs on under the text, as in AutoCAD.
        if horizontal {
            let dx = sx(centre.x - pt.x);
            let end = Point::new(anchor.x + dx * (width + g), anchor.y);
            out.polyline(vec![pt, anchor, end]);
        } else {
            let dir = unit(sub(anchor, pt)).unwrap_or(u);
            out.line(pt, along(anchor, dir, width / 2.0 + g));
        }
    } else if !text_in && !free {
        let circle = (c, u, r, pt);
        text_line(
            &mut out,
            dim,
            circle,
            centre,
            width / 2.0 + g,
            (horizontal, size, leader),
        );
    }
    if has_text {
        out.words(&s, &contents, below.as_deref(), width, centre, text_angle);
    }
    Some(Built {
        pieces: out.pieces,
        text_centre: centre,
        text_lift,
    })
}

/// The line from the circle out to the text that stands outside it, with a
/// landing for horizontal text. `circle` is its centre, the unit direction to
/// the point dimensioned, its radius and that point; `half` is half the text's
/// width and its gap; `tail` says whether the text is horizontal, the
/// arrowhead's size and the length of the line outside.
fn text_line(
    out: &mut Sketch,
    dim: &Dimension,
    circle: (Point, (f64, f64), f64, Point),
    centre: Point,
    half: f64,
    tail: (bool, f64, f64),
) {
    let (c, u, r, pt) = circle;
    let (horizontal, size, leader) = tail;
    if horizontal {
        let dx = if centre.x < pt.x { -1.0 } else { 1.0 };
        let edge = Point::new(centre.x - dx * half, centre.y);
        if dim.text_pos.is_some() {
            // The line goes on from the circle as the dimension line, then
            // turns along the text, as in AutoCAD.
            match knee(c, u, r, centre.y, edge.x, dx) {
                Some(k) => out.polyline(vec![pt, k, edge]),
                None => out.line(pt, edge),
            }
        } else {
            out.polyline(vec![pt, Point::new(edge.x - dx * size, edge.y), edge]);
        }
    } else if dim.text_pos.is_some() {
        let dir = unit(sub(centre, pt)).unwrap_or(u);
        out.line(pt, along(centre, dir, -half));
    } else {
        out.line(pt, along(c, u, r + leader));
    }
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
    // Text along its line, above or below it: the line points at where the
    // text stands, or at the text itself when that is the centre. The turn
    // changes the text's angle a little, so this settles in a few steps.
    let lifted =
        landing_reach(dim).is_none() && out.build().is_some_and(|b| b.text_lift != (0.0, 0.0));
    if lifted {
        for _ in 0..8 {
            let toward = out.text_anchor()?;
            let DimKind::Radial { chord_point, .. } = &mut out.kind else {
                break;
            };
            let Some(u) = unit(sub(toward, c)).or_else(|| unit(sub(to, c))) else {
                break;
            };
            *chord_point = along(c, u, r);
        }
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

    /// AutoCAD's own picture of a radius of 50 whose text was moved: the text
    /// over the line, which runs on under it.
    #[test]
    fn text_moved_outside_stands_over_its_line() {
        let style = DimStyle {
            outside_horizontal: false,
            ..DimStyle::default()
        };
        let mut d = Dimension::radius(p(0.0, 0.0), p(50.0, 0.0), &style);
        d = d.with_text_anchor(p(80.0, 0.0));
        let centre = d.text_centre().unwrap();
        assert!((centre.x - 80.0).abs() < 1e-9);
        assert!((centre.y - (style.text_gap + style.text_height / 2.0)).abs() < 1e-9);
        let under = |d: &Dimension| {
            has_line(d, |a, b| {
                a.y.abs() < 1e-9 && b.y.abs() < 1e-9 && a.x == 50.0 && b.x > 80.0
            })
        };
        assert!(under(&d));
        // Dragged along by its grip, the text still stands over the line.
        let moved = d.with_text_at(p(0.0, 90.0));
        let DimKind::Radial { chord_point, .. } = moved.kind else {
            panic!("a radius")
        };
        let on_line = moved.text_anchor().unwrap();
        let turn = chord_point.x * on_line.y - chord_point.y * on_line.x;
        assert!(turn.abs() < 1e-6, "{turn}");
        assert!(dist(moved.text_centre().unwrap(), p(0.0, 90.0)) < 1e-9);
    }

    /// The lift is not the same inside the circle and outside it, so it has
    /// to be the one of where the text ends up.
    #[test]
    fn text_near_the_circle_keeps_the_point_it_was_given() {
        let (mut crossed, mut missed) = (0, 0);
        for case in 0..96 {
            let style = DimStyle {
                inside_horizontal: case & 1 != 0,
                outside_horizontal: case & 2 != 0,
                ..DimStyle::default()
            };
            let u = direction(f64::from(case / 4) * std::f64::consts::TAU / 24.0);
            let centre = p(0.0, 0.0);
            let d = Dimension::radius(centre, along(centre, u, 50.0), &style);
            for step in 0..80 {
                let anchor = along(centre, u, 45.0 + f64::from(step) * 0.125);
                let moved = d.clone().with_text_anchor(anchor);
                let text = dist(centre, moved.text_centre().unwrap());
                crossed += usize::from(dist(centre, anchor) < 50.0 && text > 50.0);
                let back = moved.text_anchor().unwrap();
                if dist(back, anchor) > 1e-9 {
                    // Inside, the lift takes it out, and outside, back in:
                    // no place agrees. It must not move at each opening.
                    missed += 1;
                    let again = d.clone().with_text_anchor(back);
                    let moved_on = dist(again.text_anchor().unwrap(), back);
                    assert!(moved_on < 1e-9, "{case} {step}: {back:?}");
                }
            }
        }
        assert!(crossed > 0, "the lift takes some of them out of the circle");
        assert!(missed < 200, "{missed} of 7680");
    }

    #[test]
    fn the_line_does_not_run_back_through_the_circle_to_its_text() {
        let style = DimStyle {
            outside_horizontal: false,
            ..DimStyle::default()
        };
        let d = Dimension::radius(p(0.0, 0.0), p(50.0, 0.0), &style);
        let far = d.with_text_anchor(p(-80.0, 0.0));
        // To the text's near edge, not on under it to its far one.
        assert!(has_line(&far, |a, b| a.x == 50.0 && dist(a, b) > 50.0));
        assert!(!has_line(&far, |a, b| a.x == 50.0 && dist(a, b) > 130.0));
    }

    #[test]
    fn text_dragged_to_stand_over_the_centre_still_moves() {
        let style = DimStyle {
            inside_horizontal: false,
            outside_horizontal: false,
            ..DimStyle::default()
        };
        let d = Dimension::radius(p(0.0, 0.0), p(50.0, 0.0), &style);
        let over = d.clone().with_text_anchor(p(0.0, 0.0)).text_pos.unwrap();
        let moved = d.with_text_at(over);
        assert!(dist(moved.text_centre().unwrap(), over) < 1e-9);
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
