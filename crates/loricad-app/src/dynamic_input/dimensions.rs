//! Ghost dimensions that carry the dynamic-input fields, as AutoCAD does: a
//! length and an angle for a vector, two orthogonal lengths for a rectangle.
//! Pure screen-space geometry; the overlay paints it and seats the boxes.
use eframe::egui::{Painter, Pos2, Stroke, Vec2};
use std::f32::consts::TAU;

use super::Field;

/// The size of a numeric field's box.
pub const BOX: Vec2 = Vec2::new(68.0, 24.0);
/// A dimension line never stands closer than this to the geometry it measures.
const MIN_OFFSET: f32 = 24.0;
/// Clear space between a box and the line it must not touch.
const MARGIN: f32 = 8.0;
/// The gap left between the geometry and the start of an extension line.
const GAP: f32 = 4.0;
/// How far an extension line runs past its dimension line.
const OVERSHOOT: f32 = 6.0;
const ARROW: f32 = 7.0;
/// Shorter than this a dimension has no room to be drawn.
const MIN_LENGTH: f32 = 24.0;

/// What to draw and where each field's box is centred.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    pub boxes: Vec<(Field, Pos2)>,
    pub lines: Vec<Vec<Pos2>>,
    /// Arrowhead tip and the direction it points.
    pub arrows: Vec<(Pos2, Vec2)>,
}

impl Layout {
    pub fn paint(&self, painter: &Painter, stroke: Stroke) {
        for line in &self.lines {
            painter.add(eframe::egui::Shape::line(line.clone(), stroke));
        }
        for (tip, dir) in &self.arrows {
            let side = Vec2::new(-dir.y, dir.x) * (ARROW * 0.3);
            let back = *tip - *dir * ARROW;
            painter.add(eframe::egui::Shape::convex_polygon(
                vec![*tip, back + side, back - side],
                stroke.color,
                Stroke::NONE,
            ));
        }
    }

    /// A dimension of `from`..`to` standing far enough `out` to the side that
    /// its box, centred on the line, clears the measured geometry. Returns the
    /// offset used.
    fn dimension(&mut self, from: Pos2, to: Pos2, out: Vec2) -> f32 {
        let offset = (reach(out) + MARGIN).max(MIN_OFFSET);
        let along = (to - from).normalized();
        let (a, b) = (from + out * offset, to + out * offset);
        for (end, tip) in [(from, a), (to, b)] {
            self.lines
                .push(vec![end + out * GAP, tip + out * OVERSHOOT]);
        }
        self.lines.push(vec![a, b]);
        self.arrows.push((a, -along));
        self.arrows.push((b, along));
        offset
    }

    /// A dimension along an arc about `centre` at `radius`, over the sweeps
    /// `span` counted from the angle `from` the way `step` turns, with
    /// extension lines out from the object's arc at `object`.
    fn arc_dimension(
        &mut self,
        centre: Pos2,
        from: f32,
        step: f32,
        span: (f32, f32),
        object: f32,
        radius: f32,
    ) {
        for s in [span.0, span.1] {
            let ray = Vec2::angled(from + step * s);
            self.lines.push(vec![
                centre + ray * (object + GAP),
                centre + ray * (radius + OVERSHOOT),
            ]);
        }
        self.arc_line(centre, from, step, span, radius);
    }

    /// An arc about `centre` at `radius` with an arrowhead on each end.
    fn arc_line(&mut self, centre: Pos2, from: f32, step: f32, span: (f32, f32), radius: f32) {
        const STEPS: usize = 32;
        let points: Vec<Pos2> = (0..=STEPS)
            .map(|i| {
                let s = span.0 + (span.1 - span.0) * i as f32 / STEPS as f32;
                centre + Vec2::angled(from + step * s) * radius
            })
            .collect();
        if (span.1 - span.0) * radius > 2.0 * ARROW {
            let tip = |a: usize, b: usize| (points[b], (points[b] - points[a]).normalized());
            self.arrows.push(tip(1, 0));
            self.arrows.push(tip(STEPS - 1, STEPS));
        }
        self.lines.push(points);
    }
}

/// How far a field's box reaches from its centre in the direction `v`.
pub fn reach(v: Vec2) -> f32 {
    (BOX.x / 2.0) * v.x.abs() + (BOX.y / 2.0) * v.y.abs()
}

/// The side of a line its dimension stands on. It alternates with each
/// quadrant the line points into (angles counter-clockwise on screen): 0-90
/// and 180-270 take the left of the line's direction as drawn on screen
/// (above, for a line pointing right), 90-180 and 270-360 the other side.
fn outward(along: Vec2) -> Vec2 {
    let n = Vec2::new(along.y, -along.x);
    let quadrant = ((-along.y).atan2(along.x).rem_euclid(TAU) / (TAU / 4.0)).floor() as i32;
    if quadrant % 2 == 0 {
        n
    } else {
        -n
    }
}

/// A length along `base`..`cursor`.
pub fn linear(base: Pos2, cursor: Pos2) -> Option<Layout> {
    let d = cursor - base;
    if d.length() < MIN_LENGTH {
        return None;
    }
    let out = outward(d.normalized());
    let mut layout = Layout::default();
    let offset = layout.dimension(base, cursor, out);
    layout
        .boxes
        .push((Field::Distance, base + d * 0.5 + out * offset));
    Some(layout)
}

/// A length along `base`..`cursor` and the angle it makes with the zero
/// direction. `zero` is that direction's screen angle; `step` is 1.0 when
/// angles grow clockwise on screen and -1.0 when they grow counter-clockwise.
pub fn polar(base: Pos2, cursor: Pos2, zero: f32, step: f32) -> Option<Layout> {
    let mut layout = linear(base, cursor)?;
    let d = cursor - base;
    // The arc runs past the end of the line it measures.
    let radius = d.length() + 18.0;
    // Past a half turn the arc flips to the other side and counts negative.
    let mut sweep = ((d.y.atan2(d.x) - zero) * step).rem_euclid(TAU);
    if sweep > TAU / 2.0 {
        sweep -= TAU;
    }
    let at = |t: f32| {
        let a = zero + step * sweep * t;
        base + Vec2::angled(a) * radius
    };
    let points: Vec<Pos2> = (0..=24).map(|i| at(i as f32 / 24.0)).collect();
    let tangent = |from: Pos2, to: Pos2| (to - from).normalized();
    if sweep.abs() > 1e-3 {
        layout
            .arrows
            .push((points[0], tangent(points[1], points[0])));
        layout
            .arrows
            .push((points[24], tangent(points[23], points[24])));
    }
    layout.lines.push(vec![
        base + Vec2::angled(zero) * (GAP),
        base + Vec2::angled(zero) * (radius + OVERSHOOT),
    ]);
    layout.lines.push(points);
    // The box sits outside the arc, clear of the line.
    let mid = Vec2::angled(zero + step * sweep * 0.5);
    layout
        .boxes
        .push((Field::Angle, at(0.5) + mid * (reach(mid) + 4.0)));
    Some(layout)
}

/// As [`polar`] for a line whose middle is `base`: the half length and the
/// angle, and the whole length on the other side of the line.
pub fn mirrored(base: Pos2, cursor: Pos2, zero: f32, step: f32) -> Option<Layout> {
    let mut layout = polar(base, cursor, zero, step)?;
    let start = base - (cursor - base);
    let out = -outward((cursor - base).normalized());
    let offset = layout.dimension(start, cursor, out);
    layout.boxes.push((Field::Length, base + out * offset));
    Some(layout)
}

/// A circle centred on `centre` resized from its grip at `grip`: the new
/// radius, from the centre to the pointer, on one side of that line, and how
/// far the edge moves, from the old edge to the pointer, on the other; both
/// lie along the line from the centre, as AutoCAD draws them.
pub fn radial(centre: Pos2, grip: Pos2, cursor: Pos2) -> Option<Layout> {
    let d = cursor - centre;
    if d.length() < MIN_LENGTH {
        return None;
    }
    let along = d.normalized();
    let out = outward(along);
    let mut layout = Layout::default();
    let offset = layout.dimension(centre, cursor, -out);
    layout
        .boxes
        .push((Field::Distance, centre + d * 0.5 - out * offset));
    let edge = centre + along * (grip - centre).length();
    let offset = if (cursor - edge).length() < MIN_LENGTH {
        (reach(out) + MARGIN).max(MIN_OFFSET)
    } else {
        layout.dimension(edge, cursor, out)
    };
    layout
        .boxes
        .push((Field::Stretch, edge + (cursor - edge) * 0.5 + out * offset));
    Some(layout)
}

/// A line's end stretched from its grip at `base`: [`polar`] from the grip,
/// and the line's new length, from `anchor` (its other end) to the pointer,
/// on the side away from the distance from the grip.
pub fn anchored(anchor: Pos2, base: Pos2, cursor: Pos2, zero: f32, step: f32) -> Option<Layout> {
    let mut layout = polar(base, cursor, zero, step)?;
    let grip_side = outward((cursor - base).normalized());
    let d = cursor - anchor;
    let short = d.length() < MIN_LENGTH;
    let mut out = if short {
        -grip_side
    } else {
        outward(d.normalized())
    };
    if out.dot(grip_side) > 0.0 {
        out = -out;
    }
    let offset = if short {
        (reach(out) + MARGIN).max(MIN_OFFSET)
    } else {
        layout.dimension(anchor, cursor, out)
    };
    layout
        .boxes
        .push((Field::Total, anchor + d * 0.5 + out * offset));
    Some(layout)
}

/// A line lengthened from the grip at `grip`, its other end at `anchor`: as
/// [`radial`], the pointer brought onto the line. `None` past the other end.
pub fn along(anchor: Pos2, grip: Pos2, cursor: Pos2) -> Option<Layout> {
    let u = (grip - anchor).normalized();
    let t = (cursor - anchor).dot(u);
    (t > 0.0)
        .then(|| radial(anchor, grip, anchor + u * t))
        .flatten()
}

/// An arc lengthened from its grip at `grip`, turning about `centre` from its
/// other end `anchor` to the pointer: the new length on an arc outside it,
/// how far the end moves further out, and the included angle inside it.
/// `step` is 1.0 when the arc runs clockwise on screen from the anchor and
/// -1.0 when it runs counter-clockwise.
pub fn arc(centre: Pos2, anchor: Pos2, grip: Pos2, cursor: Pos2, step: f32) -> Option<Layout> {
    let r = (grip - centre).length();
    if r < MIN_LENGTH || (cursor - centre).length() < MIN_LENGTH {
        return None;
    }
    let angle = |p: Pos2| (p.y - centre.y).atan2(p.x - centre.x);
    let from = angle(anchor);
    let turn = |p: Pos2| ((angle(p) - from) * step).rem_euclid(TAU);
    let (old, new) = (turn(grip), turn(cursor));
    let ray = |sweep: f32| Vec2::angled(from + step * sweep);
    let at = |sweep: f32, radius: f32| centre + ray(sweep) * radius;
    let mut layout = Layout::default();
    let out = (reach(ray(new * 0.5)) + MARGIN).max(MIN_OFFSET);
    layout.arc_dimension(centre, from, step, (0.0, new), r, r + out);
    layout.boxes.push((Field::Distance, at(new * 0.5, r + out)));
    let middle = (old + new) * 0.5;
    let further = out + 2.0 * reach(ray(middle)) + MARGIN;
    if ((new - old) * r).abs() >= MIN_LENGTH {
        let span = (old.min(new), old.max(new));
        layout.arc_dimension(centre, from, step, span, r, r + further);
    }
    layout.boxes.push((Field::Stretch, at(middle, r + further)));
    // The included angle: the radii to both ends and an arc between them.
    for s in [0.0, new] {
        layout.lines.push(vec![at(s, GAP), at(s, r - GAP)]);
    }
    let inner = r * 0.5;
    layout.arc_line(centre, from, step, (0.0, new), inner);
    let inside = (inner - reach(ray(new * 0.5)) - GAP).max(0.0);
    layout.boxes.push((Field::Sweep, at(new * 0.5, inside)));
    Some(layout)
}

/// The two sides of the box with corners `base` and `cursor`: the width under
/// (or over) the bottom edge, the height beside the edge the cursor is on.
pub fn cartesian(base: Pos2, cursor: Pos2) -> Option<Layout> {
    let d = cursor - base;
    if d.x.abs() < MIN_LENGTH || d.y.abs() < MIN_LENGTH {
        return None;
    }
    let corner = Pos2::new(cursor.x, base.y);
    let below = Vec2::new(0.0, -d.y.signum());
    let beside = Vec2::new(d.x.signum(), 0.0);
    let mut layout = Layout::default();
    let below_by = layout.dimension(base, corner, below);
    let beside_by = layout.dimension(corner, cursor, beside);
    layout.boxes.push((
        Field::X,
        base + Vec2::new(d.x * 0.5, 0.0) + below * below_by,
    ));
    layout.boxes.push((
        Field::Y,
        corner + Vec2::new(0.0, d.y * 0.5) + beside * beside_by,
    ));
    Some(layout)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn centre(layout: &Layout, field: Field) -> Pos2 {
        layout.boxes.iter().find(|b| b.0 == field).unwrap().1
    }

    #[test]
    fn distance_side_alternates_with_each_quadrant() {
        // Screen y points down, so a line up and to the right is 0-90.
        let side = |x: f32, y: f32| {
            let layout = linear(Pos2::ZERO, Pos2::new(x, y)).unwrap();
            let mid = Pos2::new(x / 2.0, y / 2.0);
            let c = centre(&layout, Field::Distance);
            // The box's near edge stays clear of the line it measures.
            let n = (c - mid).normalized();
            assert!((c - mid).length() - reach(n) >= MARGIN - 1e-3);
            let u = Vec2::new(x, y).normalized();
            n.dot(Vec2::new(u.y, -u.x)).signum()
        };
        // Each step goes over an axis, so the side swaps every time.
        let around = [(100.0, -50.0), (-1.0, -100.0), (-100.0, 50.0), (1.0, 100.0)];
        assert_eq!(side(100.0, -1.0), 1.0);
        assert_eq!(side(1.0, -100.0), 1.0);
        for (i, (x, y)) in around.into_iter().enumerate() {
            let expected = if i % 2 == 0 { 1.0 } else { -1.0 };
            assert_eq!(side(x, y), expected, "({x},{y})");
        }
        assert_eq!(side(-100.0, -1.0), -1.0);
        assert_eq!(side(-100.0, 1.0), 1.0);
        assert_eq!(side(-1.0, 100.0), 1.0);
        assert_eq!(side(1.0, 100.0), -1.0);
        assert_eq!(side(100.0, 1.0), -1.0);
    }

    #[test]
    fn short_vectors_have_no_ghost_dimensions() {
        assert!(linear(Pos2::ZERO, Pos2::new(10.0, 5.0)).is_none());
        assert!(polar(Pos2::ZERO, Pos2::ZERO, 0.0, -1.0).is_none());
        assert!(cartesian(Pos2::ZERO, Pos2::new(100.0, 10.0)).is_none());
    }

    #[test]
    fn angle_box_sits_on_an_arc_between_zero_and_the_line() {
        // Up and to the right on screen is 45 degrees counter-clockwise.
        let cursor = Pos2::new(100.0, -100.0);
        let layout = polar(Pos2::ZERO, cursor, 0.0, -1.0).unwrap();
        let c = centre(&layout, Field::Angle);
        // The box lies beyond the arc, which lies beyond the line's end.
        assert!(c.to_vec2().length() > cursor.to_vec2().length() + 18.0);
        assert!((c.y / c.x + (22.5_f32).to_radians().tan()).abs() < 1e-3);
        // Clockwise angles put the same line at -45 degrees: the arc flips
        // to the short way round instead of sweeping 315.
        let clockwise = polar(Pos2::ZERO, cursor, 0.0, 1.0).unwrap();
        assert!(centre(&clockwise, Field::Angle).y < 0.0);
    }

    #[test]
    fn a_resized_circle_shows_its_radius_and_stretch_along_the_centre_line() {
        // Centre at the origin, grip 100 to the right, pointer 200 up and right.
        let cursor = Pos2::new(160.0, -120.0);
        let layout = radial(Pos2::ZERO, Pos2::new(100.0, 0.0), cursor).unwrap();
        let along = cursor.to_vec2().normalized();
        let normal = Vec2::new(-along.y, along.x);
        let radius = centre(&layout, Field::Distance).to_vec2();
        let stretch = centre(&layout, Field::Stretch).to_vec2();
        // Each box sits halfway along what it measures, on opposite sides.
        assert!((radius.dot(along) - 100.0).abs() < 1e-3);
        assert!((stretch.dot(along) - 150.0).abs() < 1e-3);
        assert_eq!(radius.dot(normal).signum(), -stretch.dot(normal).signum());
        // Two dimension lines, both parallel to the centre line.
        let parallel: Vec<_> = layout
            .lines
            .iter()
            .filter(|l| (l[1] - l[0]).normalized().dot(along).abs() > 0.999)
            .collect();
        assert_eq!(parallel.len(), 2);
        // A pointer on the old edge still shows a stretch box, with no line.
        let still = radial(Pos2::ZERO, Pos2::new(100.0, 0.0), Pos2::new(0.0, -100.0)).unwrap();
        assert_eq!(still.boxes.len(), 2);
        assert_eq!(still.lines.len(), 3);
    }

    #[test]
    fn a_stretched_line_end_shows_its_new_length_away_from_the_grip_s() {
        // The other end at the origin, the grip 100 to the right, the pointer
        // further on and up.
        let (anchor, grip, cursor) = (Pos2::ZERO, Pos2::new(100.0, 0.0), Pos2::new(200.0, -60.0));
        let layout = anchored(anchor, grip, cursor, 0.0, -1.0).unwrap();
        let total = centre(&layout, Field::Total).to_vec2();
        let distance = centre(&layout, Field::Distance);
        let along = cursor.to_vec2().normalized();
        let normal = Vec2::new(-along.y, along.x);
        assert!((total.dot(along) - cursor.to_vec2().length() / 2.0).abs() < 1e-3);
        // Opposite sides of the line, so the two boxes never meet.
        let side = (distance - Pos2::new(150.0, -30.0)).dot(normal);
        assert_eq!(total.dot(normal).signum(), -side.signum());
        assert!(layout.boxes.iter().any(|b| b.0 == Field::Angle));
    }

    #[test]
    fn a_lengthened_line_measures_along_itself() {
        let (anchor, grip) = (Pos2::ZERO, Pos2::new(100.0, 0.0));
        let layout = along(anchor, grip, Pos2::new(160.0, -80.0)).unwrap();
        // The pointer is brought onto the line: both boxes sit along it.
        assert!((centre(&layout, Field::Distance).x - 80.0).abs() < 1e-3);
        assert!((centre(&layout, Field::Stretch).x - 130.0).abs() < 1e-3);
        assert!(layout.boxes.iter().all(|b| b.0 != Field::Angle));
        assert!(along(anchor, grip, Pos2::new(-50.0, 10.0)).is_none());
    }

    #[test]
    fn rectangle_dimensions_stand_outside_the_box() {
        for (dx, dy) in [
            (120.0, -80.0),
            (-120.0, -80.0),
            (120.0, 80.0),
            (-120.0, 80.0),
        ] {
            let layout = cartesian(Pos2::ZERO, Pos2::new(dx, dy)).unwrap();
            let x = centre(&layout, Field::X);
            let y = centre(&layout, Field::Y);
            assert_eq!(x.x, dx / 2.0);
            assert_eq!(x.y.signum(), -dy.signum());
            assert_eq!(y.y, dy / 2.0);
            assert_eq!((y.x - dx).signum(), dx.signum());
            // Each box clears the edge it measures.
            assert!(x.y.abs() - BOX.y / 2.0 >= MARGIN - 1e-3);
            assert!((y.x - dx).abs() - BOX.x / 2.0 >= MARGIN - 1e-3);
        }
    }
}
