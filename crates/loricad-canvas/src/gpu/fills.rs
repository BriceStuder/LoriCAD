//! Fills on the GPU (step 4 of "Plan: GPU drawing"): solid and gradient
//! hatches, the wide parts of polylines and the masks behind text, as
//! triangles. Every triangle, like every segment, carries its object's place
//! in the drawing order; the shader turns that into depth, so a fill hides
//! what was drawn before it and lies under what comes after, whatever order
//! the GPU draws them in (see `lines.wgsl`).

use std::ops::Range;

use loricad_core::hatch::{HatchEntity, HatchFill, HatchLimits};
use loricad_core::mtext::BackgroundFill;
use loricad_core::{Bounds, Color, Point};

use super::chunks::Chunk;
use super::scene::{split, Look, FOREGROUND};

/// A corner of a fill's triangle (36 bytes; `FillVertex` in `lines.wgsl`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct FillVertex {
    pub hi: [f32; 2],
    pub lo: [f32; 2],
    /// The colour; all zero for the foreground, `BACKGROUND` for the
    /// window's colour (a text's mask).
    pub rgba: [u8; 4],
    pub size: f32,
    pub pick: f32,
    pub order: u32,
    /// 1 when it takes the selection's colour while its object is selected
    /// (the wide parts of a polyline, a text's underline), as the tiles
    /// draw them; 0 for a hatch, which keeps its colour, and a mask.
    pub lit: u32,
}

/// The colour the shader replaces with the canvas's background.
pub const BACKGROUND: [u8; 4] = [255, 255, 255, 0];

/// Grid squares across and down for the fills.
const GRID: usize = 32;

/// The fills of a scene: whole triangles, sorted into chunks by where their
/// middle is.
#[derive(Clone, Debug, Default)]
pub struct Fills {
    pub verts: Vec<FillVertex>,
    pub chunks: Vec<Chunk>,
}

/// The triangles of a solid hatch, or `None` when it is a pattern or cannot
/// be worked out (then it is painted live, with its note).
pub fn hatch_triangles(hatch: &HatchEntity, tolerance: f64) -> Option<Solid> {
    if !hatch.is_solid() {
        return None;
    }
    let evaluated = hatch.evaluate(tolerance, &HatchLimits::default()).ok()?;
    let mesh = crate::hatch_cache::tessellate(&evaluated)?;
    let triangles = crate::hatch_shade::triangles(&mesh)?;
    Some((triangles, evaluated.fill))
}

/// A solid hatch's triangles, and the contours of its outline (closed).
pub type Solid = (Vec<[Point; 3]>, Vec<Vec<Point>>);

/// The colour of a text's mask.
pub fn mask_color(fill: BackgroundFill) -> [u8; 4] {
    match fill {
        BackgroundFill::Window => BACKGROUND,
        BackgroundFill::Color(Color::Foreground) => FOREGROUND,
        BackgroundFill::Color(Color::Rgb(r, g, b)) => [r, g, b, 255],
    }
}

/// The two triangles of a four-cornered mask.
pub fn quad([a, b, c, d]: [Point; 4]) -> [[Point; 3]; 2] {
    [[a, b, c], [a, c, d]]
}

/// Add `triangles` in `rgba`, for the object `look` describes at `order`.
pub fn add(
    to: &mut Vec<FillVertex>,
    triangles: impl IntoIterator<Item = [Point; 3]>,
    (rgba, origin): ([u8; 4], Point),
    look: Look,
) {
    for triangle in triangles {
        for p in triangle {
            to.push(vertex(p, rgba, origin, look));
        }
    }
}

fn vertex(p: Point, rgba: [u8; 4], origin: Point, look: Look) -> FillVertex {
    let (hx, lx) = split(p.x - origin.x);
    let (hy, ly) = split(p.y - origin.y);
    FillVertex {
        hi: [hx, hy],
        lo: [lx, ly],
        rgba,
        size: look.size,
        pick: look.pick,
        order: look.order,
        lit: 0,
    }
}

/// Add a solid hatch's triangles: a gradient coloured corner by corner (on
/// a finer mesh when it does not change evenly), otherwise in `own`.
pub fn add_hatch(
    to: &mut Vec<FillVertex>,
    hatch: &HatchEntity,
    (triangles, contours): (Vec<[Point; 3]>, &[Vec<Point>]),
    (own, origin): ([u8; 4], Point),
    look: Look,
) {
    let shaded = match &hatch.fill {
        HatchFill::Gradient(g) => crate::hatch_shade::shade(g, contours, triangles.clone()),
        _ => None,
    };
    let Some(shaded) = shaded else {
        add(to, triangles, (own, origin), look);
        return;
    };
    for (triangle, colors) in shaded.triangles.iter().zip(&shaded.colors) {
        for (p, [r, g, b]) in triangle.iter().zip(colors) {
            to.push(vertex(*p, [*r, *g, *b, 255], origin, look));
        }
    }
}

/// As [`add`], for triangles that take the selection's colour while their
/// object is selected.
pub fn add_lit(
    to: &mut Vec<FillVertex>,
    triangles: impl IntoIterator<Item = [Point; 3]>,
    colour: ([u8; 4], Point),
    look: Look,
) {
    let from = to.len();
    add(to, triangles, colour, look);
    for v in to.iter_mut().skip(from) {
        v.lit = 1;
    }
}

/// Sort whole triangles into the grid over `bounds` by where their middle
/// is; the chunks' runs count vertices.
pub fn chunked(verts: Vec<FillVertex>, bounds: &Bounds, origin: Point) -> Fills {
    let size = [
        (bounds.max.x - bounds.min.x).max(1e-9),
        (bounds.max.y - bounds.min.y).max(1e-9),
    ];
    let corner = |v: &FillVertex| {
        let x = origin.x + f64::from(v.hi[0]) + f64::from(v.lo[0]);
        let y = origin.y + f64::from(v.hi[1]) + f64::from(v.lo[1]);
        Point::new(x, y)
    };
    let cell = |t: &[FillVertex]| {
        let (mut x, mut y) = (0.0, 0.0);
        for v in t {
            let p = corner(v);
            (x, y) = (x + p.x / 3.0, y + p.y / 3.0);
        }
        let at = |mid: f64, lo: f64, size: f64| {
            (((mid - lo) / size * GRID as f64).max(0.0) as usize).min(GRID - 1)
        };
        at(y, bounds.min.y, size[1]) * GRID + at(x, bounds.min.x, size[0])
    };
    let mut keyed: Vec<(usize, &[FillVertex; 3])> = verts
        .as_chunks::<3>()
        .0
        .iter()
        .map(|t| (cell(t), t))
        .collect();
    keyed.sort_by_key(|(k, _)| *k);
    let mut out = Fills::default();
    for (i, (key, t)) in keyed.iter().enumerate() {
        let reach = t.iter().fold(None, |b: Option<Bounds>, v| {
            let p = Bounds::from_points(corner(v), corner(v));
            Some(b.map_or(p, |b| b.union(p)))
        });
        let Some(reach) = reach else {
            continue;
        };
        let start = (i * 3) as u32;
        let same = i > 0 && keyed[i - 1].0 == *key;
        match out.chunks.last_mut() {
            Some(c) if same => {
                c.range.end += 3;
                c.bounds = c.bounds.union(reach);
            }
            _ => out.chunks.push(Chunk {
                range: Range {
                    start,
                    end: start + 3,
                },
                bounds: reach,
            }),
        }
        out.verts.extend_from_slice(*t);
    }
    out
}
