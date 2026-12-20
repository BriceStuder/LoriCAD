//! The model tab as the GPU draws it: every line, arc, circle, rectangle,
//! polyline without width, ellipse and spline (and the same inside block
//! references) as straight segments, sorted into a grid of chunks so a frame
//! draws only the chunks on screen. A path with a linetype is made of dashed
//! segments (`dashes.rs`), which the shader cuts into its pattern. What the
//! GPU does not draw yet (text, fills, dimensions and the rest) is listed to
//! be painted live. Curves are kept apart from straight lines, and listed, so
//! that far zoomed in the ones near the view can be flattened again more
//! finely ([`detail`], drawn by `detail.rs`) in place of the scene's own.
//! Pure: no GPU here, so it is built on a thread and tested.

use loricad_core::linetype::paths::curve_outlines;
use loricad_core::{width, Bounds, Color, Document, Entity, EntityId, LayerId, Object, Point};

use super::chunks::part;
pub use super::chunks::{visible, Part};
use super::dashes::{self, DashSeg, Patterns};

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
    /// The solid segments.
    pub plain: Part<Seg>,
    /// The segments of paths with a linetype.
    pub dashed: Part<DashSeg>,
    /// The linetypes the dashed segments name.
    pub patterns: Patterns,
    /// Every segment's start is relative to this point.
    pub origin: Point,
    pub live: Vec<Live>,
    /// The objects with curves, in drawing order.
    pub curves: Vec<Curve>,
    /// How far in drawing units a flattened curve may stray from the true one.
    pub tolerance: f64,
}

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
    let mut b = Builder::new(document, origin, tolerance, Patterns::default(), true);
    for object in document.visible_in_rect(None, frozen, bounds) {
        b.object(object, frozen);
    }
    Scene {
        plain: part(b.plain.straight, b.plain.curved, &bounds, origin),
        dashed: part(b.dashed.straight, b.dashed.curved, &bounds, origin),
        patterns: b.patterns,
        origin,
        live: b.live,
        curves: b.curves,
        tolerance,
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
    let mut b = Builder::new(document, origin, tolerance, patterns.clone(), false);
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
    (b.plain.straight, b.dashed.straight)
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

/// Segments of one kind as they are made: the straight ones and the curves'.
struct Sorted<S> {
    straight: Vec<S>,
    curved: Vec<S>,
}

impl<S> Default for Sorted<S> {
    fn default() -> Self {
        Sorted {
            straight: Vec::new(),
            curved: Vec::new(),
        }
    }
}

impl<S> Sorted<S> {
    fn to(&mut self, curved: bool) -> &mut Vec<S> {
        if curved {
            &mut self.curved
        } else {
            &mut self.straight
        }
    }
}

struct Builder<'a> {
    document: &'a Document,
    tolerance: f64,
    origin: Point,
    /// Whether curves are kept apart and listed in `curves`, and new
    /// patterns are added (a scene, not a finer flattening of one).
    whole: bool,
    plain: Sorted<Seg>,
    dashed: Sorted<DashSeg>,
    patterns: Patterns,
    curves: Vec<Curve>,
    live: Vec<Live>,
}

/// What a segment carries besides its ends.
#[derive(Clone, Copy)]
pub struct Look {
    rgba: [u8; 4],
    weight: f32,
    size: f32,
    pick: f32,
}

impl<'a> Builder<'a> {
    fn new(
        document: &'a Document,
        origin: Point,
        tolerance: f64,
        patterns: Patterns,
        whole: bool,
    ) -> Self {
        Builder {
            document,
            tolerance,
            origin,
            whole,
            plain: Sorted::default(),
            dashed: Sorted::default(),
            patterns,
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
        if !self.geometry(object, (object.id, None)) {
            let (id, pieces) = (object.id, None);
            self.live.push(Live { id, pieces, bounds });
        }
    }

    /// The segments of a line-like object (`of`: the object, or the block
    /// reference and the piece's place); false, adding nothing, for any
    /// other kind, or a linetype the scene cannot hold.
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
        let linetype = self.document.linetype_of(object);
        let pattern = match self.document.dash_pattern(object) {
            None => None,
            Some((elements, scale)) => {
                let index = if self.whole {
                    self.patterns.index(linetype, elements)
                } else {
                    self.patterns.known(linetype)
                };
                let Some(index) = index else {
                    return false;
                };
                Some((elements, scale, index))
            }
        };
        // A pattern restarts on each segment of a polyline unless its
        // linetype generation is continuous (AutoCAD's PLINEGEN).
        let per_segment = pattern.is_some() && !object.attrs.continuous_generation;
        // A curve too detailed at this tolerance is flattened more coarsely.
        let mut tolerance = self.tolerance;
        let outlines = loop {
            match curve_outlines(&object.entity, tolerance, per_segment) {
                Ok(Some(outlines)) => break outlines,
                Err(_) if tolerance < self.tolerance * 1e6 => tolerance *= 16.0,
                _ => return false,
            }
        };
        let look = self.look(object, of);
        let curved = self.whole && is_curved(&object.entity);
        if curved {
            let (id, piece) = of;
            let bounds = object.bounds();
            self.curves.push(Curve { id, piece, bounds });
        }
        for (points, closed) in outlines {
            let shape = (points.as_slice(), closed);
            let fit = pattern.and_then(|(elements, scale, index)| {
                let fit = dashes::fit(dashes::length(shape), closed, elements, scale)?;
                Some((fit, index))
            });
            match fit {
                Some(fit) => dashes::path(self.dashed.to(curved), shape, fit, self.origin, look),
                None => path(self.plain.to(curved), shape, self.origin, look),
            }
        }
        true
    }

    fn look(&self, object: &Object, of: (EntityId, Option<usize>)) -> Look {
        let key = match of {
            (id, Some(index)) => crate::view::insert_paint::piece_key(id, index),
            (id, None) => id.0,
        };
        let bounds = object.bounds();
        let size = (bounds.max.x - bounds.min.x).max(bounds.max.y - bounds.min.y);
        Look {
            rgba: match self.document.color_of(object) {
                Color::Foreground => FOREGROUND,
                Color::Rgb(r, g, b) => [r, g, b, 255],
            },
            weight: crate::view::entity_paint::lineweight_px(self.document.lineweight_of(object)),
            size: size as f32,
            pick: crate::view::insert_paint::unit_hash(key) as f32,
        }
    }
}

fn path(to: &mut Vec<Seg>, (points, closed): (&[Point], bool), origin: Point, look: Look) {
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
    }
}
