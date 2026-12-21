//! The grid the scene's segments are sorted into, so a frame draws only the
//! chunks on screen.

use std::ops::Range;

use loricad_core::{Bounds, Point};

use super::dashes::DashSeg;
use super::scene::Seg;

/// Chunks across and down.
const GRID: usize = 64;

/// A square of the grid: its run of segments and the box they reach.
#[derive(Clone, Debug, PartialEq)]
pub struct Chunk {
    pub range: Range<u32>,
    pub bounds: Bounds,
}

/// Segments of one kind, sorted into chunks: the straight ones first, then
/// the curves' (`detail.rs` may draw those finer in their place).
#[derive(Clone, Debug)]
pub struct Part<S> {
    pub segs: Vec<S>,
    pub chunks: Vec<Chunk>,
    pub curve_chunks: Vec<Chunk>,
}

impl<S> Default for Part<S> {
    fn default() -> Self {
        Part {
            segs: Vec::new(),
            chunks: Vec::new(),
            curve_chunks: Vec::new(),
        }
    }
}

/// A segment of either kind.
pub trait HasSeg {
    fn seg(&self) -> &Seg;
}

impl HasSeg for Seg {
    fn seg(&self) -> &Seg {
        self
    }
}

impl HasSeg for DashSeg {
    fn seg(&self) -> &Seg {
        &self.seg
    }
}

/// The straight and the curved segments of a kind, each sorted into chunks
/// of the grid over `bounds`.
pub fn part<S: HasSeg>(
    straight: Vec<S>,
    curved: Vec<S>,
    bounds: &Bounds,
    origin: Point,
) -> Part<S> {
    let (mut segs, chunks) = chunked(straight, bounds, origin, 0);
    let (curved, curve_chunks) = chunked(curved, bounds, origin, segs.len());
    segs.extend(curved);
    Part {
        segs,
        chunks,
        curve_chunks,
    }
}

/// Where a segment starts and ends, in drawing coordinates.
pub fn ends(s: &Seg, origin: Point) -> (Point, Point) {
    let x = origin.x + f64::from(s.hi[0]) + f64::from(s.lo[0]);
    let y = origin.y + f64::from(s.hi[1]) + f64::from(s.lo[1]);
    let end = Point::new(x + f64::from(s.d[0]), y + f64::from(s.d[1]));
    (Point::new(x, y), end)
}

/// Sort the segments by the chunk their middle is in; the chunks' runs
/// start at `first`, where these segments will be in the buffer.
fn chunked<S: HasSeg>(
    segs: Vec<S>,
    bounds: &Bounds,
    origin: Point,
    first: usize,
) -> (Vec<S>, Vec<Chunk>) {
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
    let mut keyed: Vec<(usize, S)> = segs.into_iter().map(|s| (cell(s.seg()), s)).collect();
    keyed.sort_by_key(|(k, _)| *k);
    let mut chunks: Vec<Chunk> = Vec::new();
    for (i, (key, s)) in keyed.iter().enumerate() {
        let (a, b) = ends(s.seg(), origin);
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
