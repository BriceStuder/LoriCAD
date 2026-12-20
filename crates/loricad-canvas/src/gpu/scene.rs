//! The model tab as the GPU draws it: every line, arc, circle, rectangle,
//! polyline without width, ellipse and spline (and the same inside block
//! references) as straight segments, sorted into a grid of chunks so a frame
//! draws only the chunks on screen. What the GPU does not draw yet (text,
//! fills, dashes, dimensions and the rest) is listed to be painted live.
//! Curves are kept apart from straight lines, and listed, so that far zoomed
//! in the ones near the view can be flattened again more finely
//! ([`detail`], drawn by `detail.rs`) in place of the scene's own.
//! Pure: no GPU here, so it is built on a thread and tested.

use std::ops::Range;

use loricad_core::linetype::paths::curve_outlines;
use loricad_core::{width, Bounds, Color, Document, Entity, EntityId, LayerId, Object, Point};

/// One segment as the shader reads it (40 bytes; see `lines.wgsl`). Its start
/// is kept as two `f32`, the nearest `f32` and what that leaves out, so the
/// shader keeps a `f64`'s precision where it subtracts the camera.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Seg {
    pub hi: [f32; 2],
    pub lo: [f32; 2],
    /// From the start to the end.
    pub d: [f32; 2],
    /// The colour, or all zero for the foreground (the canvas's line colour).
    pub rgba: [u8; 4],
    /// The width at its lineweight, in points (`LWDISPLAY` on).
    pub weight: f32,
    /// The size of its object across, in drawing units, for the fade of
    /// small objects.
    pub size: f32,
    /// A number from 0 up to 1 fixed for its object, which picks the tiniest
    /// objects that are drawn (see `insert_paint::strength`).
    pub pick: f32,
}

/// A square of the grid: its run of segments and the box they reach.
#[derive(Clone, Debug, PartialEq)]
pub struct Chunk {
    pub range: Range<u32>,
    pub bounds: Bounds,
}

/// Something the GPU does not draw yet, painted live each frame: a whole
/// object, or some pieces of a block reference.
#[derive(Clone, Debug, PartialEq)]
pub struct Live {
    pub id: EntityId,
    /// The pieces to paint (their places in `Document::insert_pieces`);
    /// `None` for the whole object.
    pub pieces: Option<Vec<usize>>,
    pub bounds: Bounds,
}

/// An object (or a piece of a block reference) with a curve in it, which
/// is flattened again when zoomed in far enough.
#[derive(Clone, Debug, PartialEq)]
pub struct Curve {
    pub id: EntityId,
    /// Its place in `Document::insert_pieces`, for a piece of a block.
    pub piece: Option<usize>,
    pub bounds: Bounds,
}

#[derive(Clone, Debug, Default)]
pub struct Scene {
    /// The straight segments, then the curves' segments.
    pub segs: Vec<Seg>,
    /// The chunks of the straight segments.
    pub chunks: Vec<Chunk>,
    /// The chunks of the curves' segments (which follow the straight ones).
    pub curve_chunks: Vec<Chunk>,
    /// Every segment's start is relative to this point.
    pub origin: Point,
    pub live: Vec<Live>,
    /// The objects with curves, in drawing order.
    pub curves: Vec<Curve>,
    /// How far in drawing units a flattened curve may stray from the true one.
    pub tolerance: f64,
}

/// Chunks across and down.
const GRID: usize = 64;

/// The colour the shader replaces with the canvas's line colour.
pub const FOREGROUND: [u8; 4] = [0; 4];

/// How finely curves are flattened: within this part of the drawing's size
/// (a quarter of a pixel at eight times the extents on a 2,000 pixel window).
const TOLERANCE_OF_SIZE: f64 = 1.0 / 64_000.0;

/// The model space of `document` as the GPU draws it, leaving out the
/// layers in `frozen`.
pub fn build(document: &Document, frozen: &[LayerId]) -> Scene {
    let Some(bounds) = document.bounds() else {
        return Scene::default();
    };
    let size = (bounds.max.x - bounds.min.x).max(bounds.max.y - bounds.min.y);
    let origin = Point::new(
        (bounds.min.x + bounds.max.x) * 0.5,
        (bounds.min.y + bounds.max.y) * 0.5,
    );
    let tolerance = (size * TOLERANCE_OF_SIZE).max(1e-9);
    let mut b = Builder::new(document, origin, tolerance, true);
    for object in document.visible_in_rect(None, frozen, bounds) {
        b.object(object, frozen);
    }
    let (mut segs, chunks) = chunked(b.segs, &bounds, origin, 0);
    let (curve_segs, curve_chunks) = chunked(b.curve_segs, &bounds, origin, segs.len());
    segs.extend(curve_segs);
    Scene {
        segs,
        chunks,
        curve_chunks,
        origin,
        live: b.live,
        curves: b.curves,
        tolerance,
    }
}

/// The segments of `curves` flattened within `tolerance`, in the scene's
/// coordinates (`origin`). What has gone from the drawing since is skipped.
pub fn detail(document: &Document, curves: &[Curve], origin: Point, tolerance: f64) -> Vec<Seg> {
    let mut b = Builder::new(document, origin, tolerance, false);
    let mut block: Option<(EntityId, Vec<Object>)> = None;
    for curve in curves {
        let Some(object) = document.object(curve.id) else {
            continue;
        };
        let Some(index) = curve.piece else {
            b.geometry(object, (curve.id, None));
            continue;
        };
        if block.as_ref().is_none_or(|(id, _)| *id != curve.id) {
            let pieces = document.insert_pieces(object).unwrap_or_default();
            block = Some((curve.id, pieces));
        }
        if let Some(piece) = block.as_ref().and_then(|(_, p)| p.get(index)) {
            b.geometry(piece, (curve.id, Some(index)));
        }
    }
    b.segs
}

/// Whether flattening changes the shape: an arc, circle, ellipse or spline,
/// or a polyline with a bulge.
fn is_curved(entity: &Entity) -> bool {
    match entity {
        Entity::Polyline { bulges, .. } => bulges.iter().any(|b| *b != 0.0),
        entity => matches!(
            entity,
            Entity::Circle { .. } | Entity::Arc { .. } | Entity::Ellipse(_) | Entity::Spline(_)
        ),
    }
}

struct Builder<'a> {
    document: &'a Document,
    tolerance: f64,
    origin: Point,
    /// Whether curves go to `curve_segs` and are listed in `curves`.
    apart: bool,
    segs: Vec<Seg>,
    curve_segs: Vec<Seg>,
    curves: Vec<Curve>,
    live: Vec<Live>,
}

/// What a segment carries besides its ends.
#[derive(Clone, Copy)]
struct Look {
    rgba: [u8; 4],
    weight: f32,
    size: f32,
    pick: f32,
}

impl<'a> Builder<'a> {
    fn new(document: &'a Document, origin: Point, tolerance: f64, apart: bool) -> Self {
        Builder {
            document,
            tolerance,
            origin,
            apart,
            segs: Vec::new(),
            curve_segs: Vec::new(),
            curves: Vec::new(),
            live: Vec::new(),
        }
    }

    fn object(&mut self, object: &Object, frozen: &[LayerId]) {
        let bounds = object.bounds();
        if let Entity::Insert(_) = object.entity {
            let pieces = self.document.insert_pieces(object).unwrap_or_default();
            let mut left = Vec::new();
            for (index, piece) in pieces.iter().enumerate() {
                if frozen.contains(&piece.attrs.layer) {
                    continue;
                }
                if !self.geometry(piece, (object.id, Some(index))) {
                    left.push(index);
                }
            }
            if !left.is_empty() {
                let (id, pieces) = (object.id, Some(left));
                self.live.push(Live { id, pieces, bounds });
            }
            return;
        }
        // A dashed object waits for the shader's linetypes (step 3).
        let dashed = self.document.dash_pattern(object).is_some();
        if dashed || !self.geometry(object, (object.id, None)) {
            let (id, pieces) = (object.id, None);
            self.live.push(Live { id, pieces, bounds });
        }
    }

    /// The segments of a plain line-like object (`of`: the object, or the
    /// block reference and the piece's place); false, adding nothing, for
    /// any other kind.
    fn geometry(&mut self, object: &Object, of: (EntityId, Option<usize>)) -> bool {
        let drawn = match &object.entity {
            Entity::Polyline { widths, .. } => !width::has_widths(widths),
            entity => matches!(
                entity,
                Entity::Line { .. }
                    | Entity::Circle { .. }
                    | Entity::Arc { .. }
                    | Entity::Rectangle { .. }
                    | Entity::Ellipse(_)
                    | Entity::Spline(_)
            ),
        };
        if !drawn {
            return false;
        }
        // A curve too detailed at this tolerance is flattened more coarsely.
        let mut tolerance = self.tolerance;
        let outlines = loop {
            match curve_outlines(&object.entity, tolerance, false) {
                Ok(Some(outlines)) => break outlines,
                Err(_) if tolerance < self.tolerance * 1e6 => tolerance *= 16.0,
                _ => return false,
            }
        };
        let key = match of {
            (id, Some(index)) => crate::view::insert_paint::piece_key(id, index),
            (id, None) => id.0,
        };
        let bounds = object.bounds();
        let size = (bounds.max.x - bounds.min.x).max(bounds.max.y - bounds.min.y);
        let look = Look {
            rgba: match self.document.color_of(object) {
                Color::Foreground => FOREGROUND,
                Color::Rgb(r, g, b) => [r, g, b, 255],
            },
            weight: crate::view::entity_paint::lineweight_px(self.document.lineweight_of(object)),
            size: size as f32,
            pick: crate::view::insert_paint::unit_hash(key) as f32,
        };
        let curved = self.apart && is_curved(&object.entity);
        if curved {
            let (id, piece) = of;
            self.curves.push(Curve { id, piece, bounds });
        }
        let to = if curved {
            &mut self.curve_segs
        } else {
            &mut self.segs
        };
        for (points, closed) in outlines {
            path(to, &points, closed, self.origin, look);
        }
        true
    }
}

fn path(to: &mut Vec<Seg>, points: &[Point], closed: bool, origin: Point, look: Look) {
    let back = (closed && points.len() > 2)
        .then(|| points.last().zip(points.first()))
        .flatten();
    let pairs = points.windows(2).map(|w| (&w[0], &w[1]));
    for (a, b) in pairs.chain(back) {
        to.push(segment(*a, *b, origin, look));
    }
}

/// `v` as the nearest `f32` and what that leaves out.
pub fn split(v: f64) -> (f32, f32) {
    let hi = v as f32;
    (hi, (v - f64::from(hi)) as f32)
}

fn segment(a: Point, b: Point, origin: Point, look: Look) -> Seg {
    let (hx, lx) = split(a.x - origin.x);
    let (hy, ly) = split(a.y - origin.y);
    Seg {
        hi: [hx, hy],
        lo: [lx, ly],
        d: [(b.x - a.x) as f32, (b.y - a.y) as f32],
        rgba: look.rgba,
        weight: look.weight,
        size: look.size,
        pick: look.pick,
    }
}

/// Where a segment starts and ends, in drawing coordinates.
fn ends(s: &Seg, origin: Point) -> (Point, Point) {
    let x = origin.x + f64::from(s.hi[0]) + f64::from(s.lo[0]);
    let y = origin.y + f64::from(s.hi[1]) + f64::from(s.lo[1]);
    let end = Point::new(x + f64::from(s.d[0]), y + f64::from(s.d[1]));
    (Point::new(x, y), end)
}

/// Sort the segments by the chunk their middle is in; the chunks' runs
/// start at `first`, where these segments will be in the buffer.
fn chunked(segs: Vec<Seg>, bounds: &Bounds, origin: Point, first: usize) -> (Vec<Seg>, Vec<Chunk>) {
    let size = [
        (bounds.max.x - bounds.min.x).max(1e-9),
        (bounds.max.y - bounds.min.y).max(1e-9),
    ];
    let cell = |s: &Seg| {
        let (a, b) = ends(s, origin);
        let at = |mid: f64, lo: f64, size: f64| {
            (((mid - lo) / size * GRID as f64).max(0.0) as usize).min(GRID - 1)
        };
        let x = at((a.x + b.x) * 0.5, bounds.min.x, size[0]);
        at((a.y + b.y) * 0.5, bounds.min.y, size[1]) * GRID + x
    };
    let mut keyed: Vec<(usize, Seg)> = segs.into_iter().map(|s| (cell(&s), s)).collect();
    keyed.sort_by_key(|(k, _)| *k);
    let mut chunks: Vec<Chunk> = Vec::new();
    for (i, (key, s)) in keyed.iter().enumerate() {
        let (a, b) = ends(s, origin);
        let reach = Bounds::from_points(a, b);
        let same = i > 0 && keyed[i - 1].0 == *key;
        let i = i + first;
        match chunks.last_mut() {
            Some(c) if same => {
                c.range.end += 1;
                c.bounds = c.bounds.union(reach);
            }
            _ => chunks.push(Chunk {
                range: i as u32..i as u32 + 1,
                bounds: reach,
            }),
        }
    }
    (keyed.into_iter().map(|(_, s)| s).collect(), chunks)
}

/// The runs of segments to draw for the world box `visible`: the chunks that
/// reach into it, neighbours joined into one run.
pub fn visible(chunks: &[Chunk], visible: &Bounds) -> Vec<Range<u32>> {
    let mut runs: Vec<Range<u32>> = Vec::new();
    for c in chunks.iter().filter(|c| c.bounds.intersects(visible)) {
        match runs.last_mut() {
            Some(last) if last.end == c.range.start => last.end = c.range.end,
            _ => runs.push(c.range.clone()),
        }
    }
    runs
}
