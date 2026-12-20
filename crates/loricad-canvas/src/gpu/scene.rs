//! The model tab as the GPU draws it: every line, arc, circle, rectangle,
//! polyline without width, ellipse and spline (and the same inside block
//! references) as straight segments, sorted into a grid of chunks so a frame
//! draws only the chunks on screen. What the GPU does not draw yet (text,
//! fills, dashes, dimensions and the rest) is listed to be painted live.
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

#[derive(Clone, Debug, Default)]
pub struct Scene {
    pub segs: Vec<Seg>,
    pub chunks: Vec<Chunk>,
    /// Every segment's start is relative to this point.
    pub origin: Point,
    pub live: Vec<Live>,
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
    let mut b = Builder {
        document,
        tolerance: (size * TOLERANCE_OF_SIZE).max(1e-9),
        origin,
        segs: Vec::new(),
        live: Vec::new(),
    };
    for object in document.visible_in_rect(None, frozen, bounds) {
        b.object(object, frozen);
    }
    let (segs, chunks) = chunked(b.segs, &bounds, origin);
    Scene {
        segs,
        chunks,
        origin,
        live: b.live,
    }
}

struct Builder<'a> {
    document: &'a Document,
    tolerance: f64,
    origin: Point,
    segs: Vec<Seg>,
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

impl Builder<'_> {
    fn object(&mut self, object: &Object, frozen: &[LayerId]) {
        let bounds = object.bounds();
        if let Entity::Insert(_) = object.entity {
            let pieces = self.document.insert_pieces(object).unwrap_or_default();
            let mut left = Vec::new();
            for (index, piece) in pieces.iter().enumerate() {
                if frozen.contains(&piece.attrs.layer) {
                    continue;
                }
                let key = crate::view::insert_paint::piece_key(object.id, index);
                if !self.geometry(piece, key) {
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
        if dashed || !self.geometry(object, object.id.0) {
            let (id, pieces) = (object.id, None);
            self.live.push(Live { id, pieces, bounds });
        }
    }

    /// The segments of a plain line-like object; false, adding nothing, for
    /// any other kind.
    fn geometry(&mut self, object: &Object, key: u64) -> bool {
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
        let Ok(Some(outlines)) = curve_outlines(&object.entity, self.tolerance, false) else {
            return false;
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
        for (points, closed) in outlines {
            self.path(&points, closed, look);
        }
        true
    }

    fn path(&mut self, points: &[Point], closed: bool, look: Look) {
        let back = (closed && points.len() > 2)
            .then(|| points.last().zip(points.first()))
            .flatten();
        let pairs = points.windows(2).map(|w| (&w[0], &w[1]));
        for (a, b) in pairs.chain(back) {
            self.segs.push(segment(*a, *b, self.origin, look));
        }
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

/// Sort the segments by the chunk their middle is in.
fn chunked(segs: Vec<Seg>, bounds: &Bounds, origin: Point) -> (Vec<Seg>, Vec<Chunk>) {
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
