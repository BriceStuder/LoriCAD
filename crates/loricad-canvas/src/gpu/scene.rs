//! The model tab as the GPU draws it: every line, arc, circle, rectangle,
//! polyline, ellipse and spline (and the same inside block references) as
//! straight segments, sorted into a grid of chunks so a frame draws only the
//! chunks on screen. A path with a linetype is made of dashed segments
//! (`dashes.rs`), which the shader cuts into its pattern. Solid hatches, the
//! wide parts of polylines and the masks behind text are triangles
//! (`fills.rs`), and text is glyph shapes placed by each glyph
//! (`glyphs.rs`). Everything carries its place in the drawing order, which
//! the shader turns into depth. What the GPU does not draw yet (pattern
//! hatches, dimensions and the rest) is listed to be painted live, and the
//! objects the GPU draws whole are listed with their places in the drawing
//! order, for the selection's marks (`marks.rs`).
//! Curves are kept apart from straight lines, and listed, so that far
//! zoomed in the ones near the view can be flattened again more finely
//! ([`detail`], drawn by `detail.rs`) in place of the scene's own. Pure: no
//! GPU here, so it is built on a thread and tested. The objects are walked
//! by `builder.rs`.

use loricad_core::{Bounds, Document, EntityId, LayerId, LayoutId, Object, Point};

use super::builder::{Builder, Of};
use super::chunks::part;
pub use super::chunks::{visible, Part};
use super::dashes::{DashSeg, Patterns};
use super::fills::{self, Fills};
use super::glyphs::Text;
use super::marks::Owners;

/// One segment as the shader reads it (44 bytes; see `lines.wgsl`). Its start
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
    /// Its object's place in the drawing order.
    pub order: u32,
}

/// What a segment or a fill carries besides its shape.
#[derive(Clone, Copy)]
pub struct Look {
    pub rgba: [u8; 4],
    pub weight: f32,
    pub size: f32,
    pub pick: f32,
    pub order: u32,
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
    /// Its place in the drawing order.
    pub order: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Scene {
    /// The solid segments.
    pub plain: Part<Seg>,
    /// The segments of paths with a linetype.
    pub dashed: Part<DashSeg>,
    /// The filled triangles.
    pub fills: Fills,
    /// The glyphs of its text.
    pub text: Text,
    /// The linetypes the dashed segments name.
    pub patterns: Patterns,
    /// Every segment's start is relative to this point.
    pub origin: Point,
    pub live: Vec<Live>,
    /// The objects with curves, in drawing order.
    pub curves: Vec<Curve>,
    /// How far in drawing units a flattened curve may stray from the true one.
    pub tolerance: f64,
    /// How many places in the drawing order were given out.
    pub orders: u32,
    /// The objects the GPU highlights while selected, and their places.
    pub owners: Owners,
}

/// The colour the shader replaces with the canvas's line colour.
pub const FOREGROUND: [u8; 4] = [0; 4];

/// The weight of a segment of a text's frame, which is drawn only while the
/// text is selected (`FRAME` in `marks.wgsl`).
pub const FRAME: f32 = -1.0;

/// The weight of a segment of a fill's outline, drawn only while the fill is
/// selected, highlighted as a plain line is (`OUTLINE` in `marks.wgsl`).
pub const OUTLINE: f32 = -2.0;

/// How finely curves are flattened: within this part of the drawing's size
/// (a quarter of a pixel at eight times the extents on a 2,000 pixel window).
const TOLERANCE_OF_SIZE: f64 = 1.0 / 64_000.0;

/// The model space of `document` as the GPU draws it, leaving out the
/// layers in `frozen` (tests: the window here has a depth buffer).
#[cfg(test)]
pub fn build(document: &Document, frozen: &[LayerId]) -> Scene {
    build_filled(document, (None, frozen), true)
}

/// `space` of `document` (the model, or a layout's paper space) as the GPU
/// draws it, leaving out the layers in `frozen`, with the fills left to be
/// painted live unless `filled` (no depth buffer to keep them in drawing
/// order).
pub fn build_filled(
    document: &Document,
    (space, frozen): (Option<LayoutId>, &[LayerId]),
    filled: bool,
) -> Scene {
    let bounds = (document.visible_in(space))
        .map(Object::bounds)
        .filter(Bounds::is_finite)
        .reduce(Bounds::union);
    let Some(bounds) = bounds else {
        return Scene::default();
    };
    let size = (bounds.max.x - bounds.min.x).max(bounds.max.y - bounds.min.y);
    let origin = Point::new(
        (bounds.min.x + bounds.max.x) * 0.5,
        (bounds.min.y + bounds.max.y) * 0.5,
    );
    let tolerance = (size * TOLERANCE_OF_SIZE).max(1e-9);
    let mut b = Builder::new(document, (origin, tolerance), Patterns::default(), true);
    b.filled = filled;
    for object in document.visible_in_rect(space, frozen, bounds) {
        b.object(object, frozen);
    }
    Scene {
        plain: part(b.plain.straight, b.plain.curved, &bounds, origin),
        dashed: part(b.dashed.straight, b.dashed.curved, &bounds, origin),
        fills: fills::chunked(b.fills, &bounds, origin),
        text: b.glyphs.finish(),
        patterns: b.patterns,
        origin,
        live: b.live,
        curves: b.curves,
        tolerance,
        orders: b.next,
        owners: b.owners.sorted(),
    }
}

/// The segments of `curves` flattened within `tolerance`, in the coordinates
/// and with the patterns of `scene`: the solid ones and the dashed ones.
/// What has gone from the drawing since is skipped.
pub fn detail(
    document: &Document,
    curves: &[Curve],
    (origin, patterns): (Point, &Patterns),
    tolerance: f64,
) -> (Vec<Seg>, Vec<DashSeg>) {
    let mut b = Builder::new(document, (origin, tolerance), patterns.clone(), false);
    let mut block: Option<(EntityId, Vec<Object>)> = None;
    for curve in curves {
        let Some(object) = document.object(curve.id) else {
            continue;
        };
        let of = Of {
            id: curve.id,
            piece: curve.piece,
            order: curve.order,
        };
        let Some(index) = curve.piece else {
            b.geometry(object, of);
            continue;
        };
        if block.as_ref().is_none_or(|(id, _)| *id != curve.id) {
            let pieces = document.insert_pieces(object).unwrap_or_default();
            block = Some((curve.id, pieces));
        }
        if let Some(piece) = block.as_ref().and_then(|(_, p)| p.get(index)) {
            b.geometry(piece, of);
        }
    }
    (b.plain.straight, b.dashed.straight)
}

/// `v` as the nearest `f32` and what that leaves out.
pub fn split(v: f64) -> (f32, f32) {
    let hi = v as f32;
    (hi, (v - f64::from(hi)) as f32)
}

pub fn segment(a: Point, b: Point, origin: Point, look: Look) -> Seg {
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
        order: look.order,
    }
}
