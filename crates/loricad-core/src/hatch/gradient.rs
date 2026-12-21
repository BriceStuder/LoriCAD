//! The colour at each point of a gradient fill.
//!
//! A gradient is laid over the box around the filled area, turned by the
//! gradient's angle: `x` runs from 0 to 1 along the turned box and `y` from
//! 0 to 1 across it. `t`, the way from the first colour (0) to the last (1),
//! is then worked out by kind, and the colours are blended in RGB.
//!
//! The profiles were measured from AutoCAD's own plot of a square of each of
//! LINEAR, CYLINDER, INVCYLINDER, INVHEMISPHERICAL and INVCURVED (angle 0,
//! centred, two colours): `t = x` for LINEAR, and for the others
//! `t = sin(s * pi / 2)` (inverted: `1 - sin(s * pi / 2)`) with `s` the
//! nearness to the kind's middle: `1 - |2x - 1|` for a cylinder, `1 - d`
//! for the hemispherical kinds with `d` the distance from the middle of the
//! bottom side, and the same with `x` squeezed by [`CURVED_SQUEEZE`] for the
//! curved kinds. Each fits AutoCAD's pixels to within 0.015 of the way
//! between the colours on average. The spherical kinds, the non-inverted
//! hemispherical and curved kinds, a shift, a turned gradient, a box that is
//! not square and a one-colour tint follow the same pattern but were not
//! compared with AutoCAD ([`Shade::measured`]).

use std::f64::consts::FRAC_PI_2;

use super::HatchGradient;
use crate::Point;

/// How the curved kinds squeeze the distance along the box (fitted).
pub const CURVED_SQUEEZE: f64 = 0.68;

/// Most triangles [`refine`] makes of one fill.
pub const MAX_REFINED: usize = 20_000;

/// How many steps across the box a refined mesh has at least.
const STEPS: f64 = 48.0;

/// The shape of a gradient, by its name in the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GradientKind {
    Linear,
    Cylinder,
    Spherical,
    Hemispherical,
    Curved,
}

impl GradientKind {
    /// The kind and whether it is inverted; an unknown name is linear.
    pub fn from_name(name: &str) -> (Self, bool) {
        let upper = name.trim().to_ascii_uppercase();
        let (inverted, base) = match upper.strip_prefix("INV") {
            Some(rest) => (true, rest),
            None => (false, upper.as_str()),
        };
        let kind = match base {
            "CYLINDER" => GradientKind::Cylinder,
            "SPHERICAL" => GradientKind::Spherical,
            "HEMISPHERICAL" => GradientKind::Hemispherical,
            "CURVED" => GradientKind::Curved,
            _ => return (GradientKind::Linear, false),
        };
        (kind, inverted)
    }
}

/// A gradient laid over one fill, ready to give the colour at a point.
#[derive(Clone, Debug, PartialEq)]
pub struct Shade {
    kind: GradientKind,
    inverted: bool,
    /// A corner of the turned box, and its two sides as unit directions.
    corner: Point,
    along: [f64; 2],
    across: [f64; 2],
    /// The box's size along and across.
    size: [f64; 2],
    /// Where the middle lies, as a fraction of the box (0.5 when centred).
    middle: [f64; 2],
    stops: Vec<(f64, [u8; 3])>,
}

impl Shade {
    /// `gradient` over the area of `fill` (closed contours); `None` for an
    /// empty area or a gradient with no colour.
    pub fn new(gradient: &HatchGradient, fill: &[Vec<Point>]) -> Option<Self> {
        let (kind, inverted) = GradientKind::from_name(&gradient.name);
        let (sin, cos) = gradient.angle.sin_cos();
        let (along, across) = ([cos, sin], [-sin, cos]);
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        for p in fill.iter().flatten() {
            for (i, axis) in [along, across].iter().enumerate() {
                let v = p.x * axis[0] + p.y * axis[1];
                lo[i] = lo[i].min(v);
                hi[i] = hi[i].max(v);
            }
        }
        let size = [hi[0] - lo[0], hi[1] - lo[1]];
        if !(size[0] > 0.0 && size[1] > 0.0 && size.iter().all(|s| s.is_finite())) {
            return None;
        }
        let corner = Point::new(
            lo[0] * along[0] + lo[1] * across[0],
            lo[0] * along[1] + lo[1] * across[1],
        );
        // Not centred: the middle moves up and to the left, a quarter of the
        // box at a shift of 1 (not compared with AutoCAD).
        let shift = gradient.shift.clamp(0.0, 1.0) * 0.25;
        let middle = match kind {
            GradientKind::Spherical => [0.5 - shift, 0.5 + shift],
            GradientKind::Hemispherical | GradientKind::Curved => [0.5 - shift, shift],
            _ => [0.5 - shift, 0.5],
        };
        let stops = stops(gradient)?;
        Some(Self {
            kind,
            inverted,
            corner,
            along,
            across,
            size,
            middle,
            stops,
        })
    }

    /// Whether the colour changes evenly across the area, so that a coarse
    /// mesh coloured at its corners is exact.
    pub fn is_even(&self) -> bool {
        self.kind == GradientKind::Linear && self.middle[0] == 0.5 && self.stops.len() <= 2
    }

    /// Whether this kind, as laid out here, was compared with AutoCAD's own
    /// drawing (see the module notes).
    pub fn measured(&self) -> bool {
        let centred = self.middle[0] == 0.5;
        let compared = match self.kind {
            GradientKind::Linear => true,
            GradientKind::Cylinder => true,
            GradientKind::Hemispherical | GradientKind::Curved => self.inverted,
            GradientKind::Spherical => false,
        };
        compared && centred && self.along == [1.0, 0.0]
    }

    /// The longest edge a refined mesh keeps, for [`refine`].
    pub fn fineness(&self) -> f64 {
        self.size[0].max(self.size[1]) / STEPS
    }

    /// The way from the first colour (0) to the last (1) at `p`.
    pub fn amount(&self, p: Point) -> f64 {
        let (dx, dy) = (p.x - self.corner.x, p.y - self.corner.y);
        let x = (dx * self.along[0] + dy * self.along[1]) / self.size[0];
        let y = (dx * self.across[0] + dy * self.across[1]) / self.size[1];
        let [mx, my] = self.middle;
        let nearness = match self.kind {
            GradientKind::Linear => {
                let t = if x < mx {
                    0.5 * x / mx
                } else {
                    0.5 + 0.5 * (x - mx) / (1.0 - mx)
                };
                return t.clamp(0.0, 1.0);
            }
            GradientKind::Cylinder => 1.0 - (x - mx).abs() / if x < mx { mx } else { 1.0 - mx },
            GradientKind::Spherical => 1.0 - 2.0 * (x - mx).hypot(y - my),
            GradientKind::Hemispherical => 1.0 - (x - mx).hypot(y - my),
            GradientKind::Curved => 1.0 - (CURVED_SQUEEZE * (x - mx)).hypot(y - my),
        };
        let t = (nearness.clamp(0.0, 1.0) * FRAC_PI_2).sin();
        if self.inverted {
            1.0 - t
        } else {
            t
        }
    }

    /// The colour at `p`.
    pub fn color_at(&self, p: Point) -> [u8; 3] {
        blend_stops(&self.stops, self.amount(p))
    }

    /// `p` in the turned box, (0, 0) to (1, 1).
    pub fn to_box(&self, p: Point) -> Point {
        let (dx, dy) = (p.x - self.corner.x, p.y - self.corner.y);
        Point::new(
            (dx * self.along[0] + dy * self.along[1]) / self.size[0],
            (dx * self.across[0] + dy * self.across[1]) / self.size[1],
        )
    }

    /// The drawing point at `b` in the turned box.
    pub fn from_box(&self, b: Point) -> Point {
        let (u, v) = (b.x * self.size[0], b.y * self.size[1]);
        Point::new(
            self.corner.x + u * self.along[0] + v * self.across[0],
            self.corner.y + u * self.along[1] + v * self.across[1],
        )
    }

    /// How many flat cells along and across the box show this gradient as
    /// bands (on a plot): strips for the kinds that change one way only.
    pub fn cells(&self) -> (usize, usize) {
        match self.kind {
            GradientKind::Linear | GradientKind::Cylinder => (STEPS as usize * 2, 1),
            _ => (STEPS as usize, STEPS as usize),
        }
    }
}

/// The colour stops from 0 to 1, sorted; a one-colour gradient stored with
/// a single colour gets its second from the tint.
fn stops(gradient: &HatchGradient) -> Option<Vec<(f64, [u8; 3])>> {
    let mut stops: Vec<(f64, [u8; 3])> = gradient
        .colors
        .iter()
        .map(|&(at, rgb)| {
            (
                if at.is_finite() {
                    at.clamp(0.0, 1.0)
                } else {
                    0.0
                },
                rgb,
            )
        })
        .collect();
    stops.sort_by(|a, b| a.0.total_cmp(&b.0));
    match stops.as_slice() {
        [] => None,
        [(_, only)] => Some(vec![(0.0, *only), (1.0, tinted(*only, gradient.tint))]),
        _ => Some(stops),
    }
}

/// A one-colour gradient's second colour: toward black below a tint of
/// 0.5, toward white above it (AutoCAD's `GFCLRLUM`; not compared).
pub fn tinted(rgb: [u8; 3], tint: f64) -> [u8; 3] {
    let tint = if tint.is_finite() {
        tint.clamp(0.0, 1.0)
    } else {
        0.5
    };
    if tint < 0.5 {
        blend([0, 0, 0], rgb, tint * 2.0)
    } else {
        blend(rgb, [255, 255, 255], tint * 2.0 - 1.0)
    }
}

fn blend(a: [u8; 3], b: [u8; 3], t: f64) -> [u8; 3] {
    let mix = |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * t).round() as u8;
    [mix(a[0], b[0]), mix(a[1], b[1]), mix(a[2], b[2])]
}

fn blend_stops(stops: &[(f64, [u8; 3])], t: f64) -> [u8; 3] {
    let Some(&(first_at, first)) = stops.first() else {
        return [0, 0, 0];
    };
    if t <= first_at {
        return first;
    }
    for pair in stops.windows(2) {
        let [(a_at, a), (b_at, b)] = [pair[0], pair[1]];
        if t <= b_at {
            let span = b_at - a_at;
            return if span > 0.0 {
                blend(a, b, (t - a_at) / span)
            } else {
                b
            };
        }
    }
    stops.last().map_or(first, |s| s.1)
}

/// `triangles` cut until no edge is longer than `max_edge`, each split at
/// the middle of its longest edge; stops splitting at [`MAX_REFINED`].
pub fn refine(triangles: &[[Point; 3]], max_edge: f64) -> Vec<[Point; 3]> {
    if !(max_edge.is_finite() && max_edge > 0.0) {
        return triangles.to_vec();
    }
    let mut done = Vec::with_capacity(triangles.len());
    let mut todo: Vec<[Point; 3]> = triangles.iter().rev().copied().collect();
    let limit = max_edge * max_edge;
    while let Some(t) = todo.pop() {
        let lengths = [0, 1, 2].map(|i| {
            let (a, b) = (t[i], t[(i + 1) % 3]);
            (a.x - b.x).powi(2) + (a.y - b.y).powi(2)
        });
        let (i, longest) =
            lengths
                .iter()
                .enumerate()
                .fold((0, 0.0), |m, (i, &l)| if l > m.1 { (i, l) } else { m });
        if longest <= limit || !longest.is_finite() || done.len() + todo.len() + 2 > MAX_REFINED {
            done.push(t);
            continue;
        }
        let (a, b, c) = (t[i], t[(i + 1) % 3], t[(i + 2) % 3]);
        let mid = Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
        todo.push([mid, b, c]);
        todo.push([a, mid, c]);
    }
    done
}

#[cfg(test)]
#[path = "gradient_tests.rs"]
mod tests;
