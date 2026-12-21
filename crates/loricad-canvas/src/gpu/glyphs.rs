//! Text on the GPU (step 5 of "Plan: GPU drawing"). Each glyph shape the
//! scene uses is kept once, in font units: an outline face's glyph as
//! triangles, a stroke face's (LC Roman) as the straight pieces of its centre
//! lines, which the shader draws as capsules with a round pen of the text's
//! weight, never thinner than the tiles draw it (`glyphs.wgsl`). Each glyph
//! of the drawing is a `Placement` of a shape: an instance with where it
//! lands, how it is scaled, slanted and turned, its colour and its place in
//! the drawing order. Underlines and the other decorations are fills.

use std::collections::HashMap;
use std::ops::Range;

use loricad_core::aci::aci_rgb;
use loricad_core::text::{centre_lines, lc_roman, FontFace, TextColor, MAX_WEIGHT, MIN_WEIGHT};
use loricad_core::{MText, Point, TextStyle};

use super::fills::{self, FillVertex};
use super::scene::{split, Look};
use crate::view::text_paint::tessellate;

/// How far an outline's curves may stray, in font units (a TrueType face
/// has 1,000 to 2,048 to its em; the finest the tiles flatten to is 1/16).
const OUTLINE_TOLERANCE: f64 = 0.5;
/// The same for LC Roman's centre lines (1,000 units to the cap height).
const STROKE_TOLERANCE: f64 = 0.5;

/// One corner of a pen capsule: the ends of a straight piece of a stroke, in
/// font units, and what the stroke multiplies the pen width by (20 bytes,
/// six to a piece).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct PenVertex {
    pub a: [f32; 2],
    pub b: [f32; 2],
    pub weight: f32,
}

/// One glyph of the drawing (56 bytes; `Placement` in `glyphs.wgsl`): a
/// point `f` of its shape lands at `hi + lo + across * f.x + up * f.y`
/// from the drawing's middle.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Placement {
    pub hi: [f32; 2],
    pub lo: [f32; 2],
    pub across: [f32; 2],
    pub up: [f32; 2],
    /// All zero for the foreground, as for lines.
    pub rgba: [u8; 4],
    /// The text's height, for the fade of small objects.
    pub size: f32,
    pub pick: f32,
    pub order: u32,
    /// A stroke face's pen width in drawing units (0 for an outline face),
    /// and the widest it may be drawn to stay legible (`MAX_WEIGHT`).
    pub pen: f32,
    pub most_pen: f32,
}

/// The glyphs of one shape, in the order they are drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    /// Capsules (a stroke face) or triangles (an outline face).
    pub pen: bool,
    pub vertices: Range<u32>,
    pub instances: Range<u32>,
}

/// The text of a scene, ready for the GPU.
#[derive(Clone, Debug, Default)]
pub struct Text {
    pub outlines: Vec<[f32; 2]>,
    pub pens: Vec<PenVertex>,
    pub placements: Vec<Placement>,
    pub runs: Vec<Run>,
}

struct Shape {
    pen: bool,
    vertices: Range<u32>,
    placed: Vec<Placement>,
}

/// The shapes a scene's text uses, and their glyphs, as it is built.
#[derive(Default)]
pub struct Glyphs {
    outlines: Vec<[f32; 2]>,
    pens: Vec<PenVertex>,
    shapes: Vec<Shape>,
    index: HashMap<(FontFace, u16), Option<usize>>,
}

impl Glyphs {
    /// The shape of glyph `id` of `face`, made the first time; `None` when
    /// it draws nothing (a space).
    fn shape(&mut self, face: FontFace, id: u16) -> Option<usize> {
        if let Some(found) = self.index.get(&(face, id)) {
            return *found;
        }
        let made = self.make(face, id);
        self.index.insert((face, id), made);
        made
    }

    fn make(&mut self, face: FontFace, id: u16) -> Option<usize> {
        let (pen, vertices) = if face.is_stroke() {
            let glyph = lc_roman()?.glyph(id)?;
            let start = self.pens.len() as u32;
            for (weight, points) in centre_lines(glyph, STROKE_TOLERANCE) {
                let f = |p: (f64, f64)| [p.0 as f32, p.1 as f32];
                let pieces: Vec<([f32; 2], [f32; 2])> = match points.as_slice() {
                    [only] => vec![(f(*only), f(*only))],
                    _ => points.windows(2).map(|w| (f(w[0]), f(w[1]))).collect(),
                };
                for (a, b) in pieces {
                    let corner = PenVertex {
                        a,
                        b,
                        weight: weight as f32,
                    };
                    self.pens.extend([corner; 6]);
                }
            }
            (true, start..self.pens.len() as u32)
        } else {
            let made = tessellate(face, id, 0, OUTLINE_TOLERANCE);
            let start = self.outlines.len() as u32;
            for i in &made.indices {
                self.outlines.push(made.vertices.get(*i as usize).copied()?);
            }
            (false, start..self.outlines.len() as u32)
        };
        if vertices.is_empty() {
            return None;
        }
        self.shapes.push(Shape {
            pen,
            vertices,
            placed: Vec::new(),
        });
        Some(self.shapes.len() - 1)
    }

    /// Lay out `text` in `style` and place its glyphs, for the object `look`
    /// describes; its decorations go to `fills`. Its frame's corners are
    /// given back, in the drawing.
    pub fn text(
        &mut self,
        fills: &mut Vec<FillVertex>,
        (text, style): (&MText, &TextStyle),
        (look, origin): (Look, Point),
    ) -> [Point; 4] {
        let layout = text.layout(style);
        let at = |x: f64, y: f64| text.world_point(&layout, x, y);
        let o = at(0.0, 0.0);
        let (ex, ey) = (sub(at(1.0, 0.0), o), sub(at(0.0, 1.0), o));
        let size = text.nominal_height as f32;
        for g in &layout.glyphs {
            let Some(shape) = self.shape(g.face, g.id) else {
                continue;
            };
            let t = Point::new(
                o.x + ex.0 * g.x + ey.0 * g.y - origin.x,
                o.y + ex.1 * g.x + ey.1 * g.y - origin.y,
            );
            let across = (ex.0 * g.scale_x, ex.1 * g.scale_x);
            let up = (
                ex.0 * g.scale_x * g.shear + ey.0 * g.scale_y,
                ex.1 * g.scale_x * g.shear + ey.1 * g.scale_y,
            );
            let (pen, most_pen) = pen_of(g.face, g.weight, ey.0.hypot(ey.1) * g.scale_y.abs());
            let ((hx, lx), (hy, ly)) = (split(t.x), split(t.y));
            if let Some(s) = self.shapes.get_mut(shape) {
                s.placed.push(Placement {
                    hi: [hx, hy],
                    lo: [lx, ly],
                    across: [across.0 as f32, across.1 as f32],
                    up: [up.0 as f32, up.1 as f32],
                    rgba: colour(g.color, look.rgba),
                    size,
                    pick: look.pick,
                    order: look.order,
                    pen,
                    most_pen,
                });
            }
        }
        for d in &layout.decorations {
            let half = d.thickness / 2.0;
            let corners = [
                at(d.x0, d.y - half),
                at(d.x1, d.y - half),
                at(d.x1, d.y + half),
                at(d.x0, d.y + half),
            ];
            let tint = colour(d.color, look.rgba);
            fills::add_lit(fills, fills::quad(corners), (tint, origin), look);
        }
        let (w, h) = (layout.frame_width, layout.frame_height);
        [at(0.0, 0.0), at(w, 0.0), at(w, -h), at(0.0, -h)]
    }

    /// The placements grouped by shape, with a run for each shape used.
    pub fn finish(self) -> Text {
        let mut placements = Vec::new();
        let mut runs = Vec::new();
        for shape in self.shapes {
            if shape.placed.is_empty() {
                continue;
            }
            let start = placements.len() as u32;
            placements.extend(shape.placed);
            runs.push(Run {
                pen: shape.pen,
                vertices: shape.vertices,
                instances: start..placements.len() as u32,
            });
        }
        Text {
            outlines: self.outlines,
            pens: self.pens,
            placements,
            runs,
        }
    }
}

fn sub(a: Point, b: Point) -> (f64, f64) {
    (a.x - b.x, a.y - b.y)
}

/// A stroke face's pen width and the widest it may be widened to, in
/// drawing units, for a glyph of `weight` whose font units are `unit`
/// drawing units tall (as `glyph_outline` works out the pen); none for an
/// outline face.
fn pen_of(face: FontFace, weight: u16, unit: f64) -> (f32, f32) {
    let Some(font) = face.is_stroke().then(lc_roman).flatten() else {
        return (0.0, 0.0);
    };
    let fraction = match weight {
        0 => font.metrics.default_weight,
        w => f64::from(w) / 1000.0,
    };
    let cap = font.metrics.cap_height * unit;
    let pen = fraction.clamp(MIN_WEIGHT, MAX_WEIGHT) * cap;
    (pen as f32, (MAX_WEIGHT * cap) as f32)
}

/// The colour of a run of text in an object of colour `own`, as
/// `paint_mtext` resolves it.
fn colour(c: TextColor, own: [u8; 4]) -> [u8; 4] {
    match c {
        TextColor::Entity | TextColor::Aci(7) => own,
        TextColor::Aci(n) => {
            let (r, g, b) = aci_rgb(u8::try_from(n).unwrap_or(7));
            [r, g, b, 255]
        }
        TextColor::Rgb(v) => [(v >> 16) as u8, (v >> 8) as u8, v as u8, 255],
    }
}
