//! Linetypes on the GPU (step 3 of "Plan: GPU drawing"). A dashed path is
//! drawn from segments that also carry how far along the path they start and
//! how its pattern was fitted to it; the shader (`lines.wgsl`, `fs_dashed`)
//! works out at each pixel whether it falls on a dash, a gap or a dot, from a
//! table of the drawing's patterns. The fitting is worked out here once, by
//! the same rules as `linetype::dash::fit` (an open path starts and ends with
//! a dash, a closed one stretches the pattern round its length), so the
//! dashes fall where the tiles put them.

use loricad_core::linetype::dash;
use loricad_core::{LinetypeId, Point, StrokeElement};

use super::scene::{segment, Look, Seg};

/// A segment of a dashed path (64 bytes; `DashedSegment` in `lines.wgsl`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct DashSeg {
    pub seg: Seg,
    /// How far along its path it starts, in drawing units.
    pub dist: f32,
    /// See [`Fit`].
    pub lo: f32,
    pub hi: f32,
    pub scale: f32,
    pub stretch: f32,
    /// Its pattern's place in [`Patterns`].
    pub pattern: u32,
}

/// How a pattern lies along one path.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    /// Where the pattern starts. Before it, and from `hi` on, the path is
    /// drawn solid (the end dashes of an open path whose pattern starts with
    /// a dash); below zero, the pattern starts at 0 and nothing is solid.
    pub lo: f64,
    pub hi: f64,
    /// What every element is multiplied by.
    pub scale: f64,
    /// What every gap is further multiplied by.
    pub stretch: f64,
}

/// A path needing more dashes than this is drawn solid, as the tiles do
/// (`dash_paint::MAX_MARKS`).
const MAX_MARKS: f64 = 20_000.0;

/// The most elements a pattern may have here (AutoCAD allows 12).
pub const MOST_ELEMENTS: usize = 12;

/// The most patterns one scene holds; an object with another is painted
/// live.
pub const MOST_PATTERNS: usize = 128;

/// Four rows of four numbers a pattern: its count of elements and its
/// length, then each element as in DXF (a dash above zero, a gap below, a
/// dot zero).
pub const ROWS_PER_PATTERN: usize = 4;

/// How `elements` at `scale` lie along a path `length` long, or `None` when
/// the path is drawn solid (too short for a repeat, or too many dashes):
/// `dash::fit`'s rules, without making the marks.
pub fn fit(length: f64, closed: bool, elements: &[StrokeElement], scale: f64) -> Option<Fit> {
    let period: f64 = elements.iter().map(|e| e.length()).sum::<f64>() * scale;
    if elements.is_empty()
        || !(length.is_finite() && length > 0.0)
        || !(scale.is_finite() && scale > 0.0)
        || !(period.is_finite() && period > 1e-12)
        || length < period
        || length / period * elements.len() as f64 > MAX_MARKS
        || length / period > dash::MAX_MARKS as f64 / elements.len() as f64
    {
        return None;
    }
    let plain = Fit {
        lo: -1.0,
        hi: f64::from(f32::MAX),
        scale,
        stretch: 1.0,
    };
    if closed {
        let repeats = (length / period).round().max(1.0);
        let scale = scale * length / (repeats * period);
        return Some(Fit { scale, ..plain });
    }
    match elements[0] {
        StrokeElement::Dash(first) => {
            let first = first * scale;
            let repeats = ((length - first) / period).floor();
            if repeats < 1.0 {
                return None;
            }
            let shift = (length - (repeats * period + first)) / 2.0;
            Some(Fit {
                lo: shift,
                hi: shift + repeats * period,
                ..plain
            })
        }
        StrokeElement::Dot => {
            let gaps: f64 = (elements.iter())
                .filter_map(|e| match e {
                    StrokeElement::Gap(g) => Some(*g),
                    _ => None,
                })
                .sum::<f64>()
                * scale;
            let repeats = (length / period).floor();
            if gaps <= 0.0 || repeats < 1.0 {
                return None;
            }
            let stretch = 1.0 + (length - repeats * period) / (repeats * gaps);
            Some(Fit { stretch, ..plain })
        }
        StrokeElement::Gap(_) => Some(plain),
    }
}

/// The patterns of one scene, as the shader reads them.
#[derive(Clone, Debug, Default)]
pub struct Patterns {
    ids: Vec<LinetypeId>,
    pub rows: Vec<[f32; 4]>,
}

impl Patterns {
    /// The place of linetype `id` (whose pattern is `elements`), added the
    /// first time; `None` when it cannot be held.
    pub fn index(&mut self, id: LinetypeId, elements: &[StrokeElement]) -> Option<u32> {
        if let Some(at) = self.ids.iter().position(|i| *i == id) {
            return u32::try_from(at).ok();
        }
        if elements.len() > MOST_ELEMENTS || self.ids.len() >= MOST_PATTERNS {
            return None;
        }
        let period: f64 = elements.iter().map(|e| e.length()).sum();
        let mut values = vec![elements.len() as f32, period as f32, 0.0, 0.0];
        values.extend(elements.iter().map(|e| e.to_dxf() as f32));
        values.resize(ROWS_PER_PATTERN * 4, 0.0);
        self.rows
            .extend(values.chunks(4).map(|c| [c[0], c[1], c[2], c[3]]));
        self.ids.push(id);
        u32::try_from(self.ids.len() - 1).ok()
    }

    /// Only the places already given out, for flattening curves again with
    /// the same table.
    pub fn known(&self, id: LinetypeId) -> Option<u32> {
        let at = self.ids.iter().position(|i| *i == id)?;
        u32::try_from(at).ok()
    }
}

/// The segments of the path `points` with its pattern laid along it.
pub fn path(
    to: &mut Vec<DashSeg>,
    (points, closed): (&[Point], bool),
    (fit, pattern): (Fit, u32),
    origin: Point,
    look: Look,
) {
    let back = (closed && points.len() > 2)
        .then(|| points.last().zip(points.first()))
        .flatten();
    let pairs = points.windows(2).map(|w| (&w[0], &w[1]));
    let mut dist = 0.0;
    for (a, b) in pairs.chain(back) {
        to.push(DashSeg {
            seg: segment(*a, *b, origin, look),
            dist: dist as f32,
            lo: fit.lo as f32,
            hi: fit.hi as f32,
            scale: fit.scale as f32,
            stretch: fit.stretch as f32,
            pattern,
        });
        dist += (b.x - a.x).hypot(b.y - a.y);
    }
}

/// A path's length.
pub fn length((points, closed): (&[Point], bool)) -> f64 {
    let open: f64 = (points.windows(2))
        .map(|w| (w[1].x - w[0].x).hypot(w[1].y - w[0].y))
        .sum();
    match (closed, points.first(), points.last()) {
        (true, Some(a), Some(b)) if points.len() > 2 => open + (a.x - b.x).hypot(a.y - b.y),
        _ => open,
    }
}
