//! Making a scene's segments, fills and text from the drawing's objects, in
//! drawing order (see `scene.rs`).

use std::borrow::Cow;

use loricad_core::linetype::paths::curve_outlines;
use loricad_core::{
    width, Color, Document, Entity, EntityId, LayerId, MText, Object, Point, TextStyle,
};

use super::dashes::{self, DashSeg, Patterns};
use super::fills::{self, FillVertex};
use super::glyphs::Glyphs;
use super::marks::Owners;
use super::scene::{segment, Curve, Live, Look, Seg, FOREGROUND, FRAME, OUTLINE};

/// Segments of one kind as they are made: the straight ones and the curves'.
pub struct Sorted<S> {
    pub straight: Vec<S>,
    pub curved: Vec<S>,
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

/// Which object a piece of geometry is: the object, or a block reference
/// and the piece's place in it; and its place in the drawing order.
#[derive(Clone, Copy)]
pub struct Of {
    pub id: EntityId,
    pub piece: Option<usize>,
    pub order: u32,
}

pub struct Builder<'a> {
    document: &'a Document,
    tolerance: f64,
    origin: Point,
    /// Whether curves are kept apart and listed in `curves`, and new
    /// patterns are added (a scene, not a finer flattening of one).
    whole: bool,
    /// Whether fills are drawn (the window has a depth buffer to keep them
    /// in drawing order); otherwise they are painted live, over the lines.
    pub filled: bool,
    pub plain: Sorted<Seg>,
    pub dashed: Sorted<DashSeg>,
    pub fills: Vec<FillVertex>,
    pub glyphs: Glyphs,
    pub patterns: Patterns,
    pub curves: Vec<Curve>,
    pub live: Vec<Live>,
    /// The objects drawn whole that the GPU can highlight.
    pub owners: Owners,
    /// The next place in the drawing order.
    pub next: u32,
}

impl<'a> Builder<'a> {
    pub fn new(
        document: &'a Document,
        (origin, tolerance): (Point, f64),
        patterns: Patterns,
        whole: bool,
    ) -> Self {
        Builder {
            document,
            tolerance,
            origin,
            whole,
            filled: true,
            plain: Sorted::default(),
            dashed: Sorted::default(),
            fills: Vec::new(),
            glyphs: Glyphs::default(),
            patterns,
            curves: Vec::new(),
            live: Vec::new(),
            owners: Owners::default(),
            next: 0,
        }
    }

    fn take_order(&mut self) -> u32 {
        let order = self.next;
        self.next = self.next.saturating_add(1);
        order
    }

    /// One object of the drawing, the next in drawing order; a block
    /// reference's pieces each take a place of their own.
    pub fn object(&mut self, object: &Object, frozen: &[LayerId]) {
        let bounds = object.bounds();
        let first = self.next;
        if let Entity::Insert(_) = object.entity {
            let pieces = self.document.insert_pieces(object).unwrap_or_default();
            let mut left = Vec::new();
            for (index, piece) in pieces.iter().enumerate() {
                let order = self.take_order();
                if frozen.contains(&piece.attrs.layer) {
                    continue;
                }
                let of = Of {
                    id: object.id,
                    piece: Some(index),
                    order,
                };
                if !self.draw(piece, of) {
                    left.push(index);
                }
            }
            if !left.is_empty() {
                let (id, pieces) = (object.id, Some(left));
                self.live.push(Live { id, pieces, bounds });
            } else {
                self.owners.push(object.id, first..self.next);
            }
            return;
        }
        let of = Of {
            id: object.id,
            piece: None,
            order: self.take_order(),
        };
        if !self.draw(object, of) {
            let (id, pieces) = (object.id, None);
            self.live.push(Live { id, pieces, bounds });
        } else {
            self.owners.push(object.id, first..self.next);
        }
    }

    /// What the GPU draws of `object`; false when it is to be painted live
    /// (a text's mask is drawn here even so).
    fn draw(&mut self, object: &Object, of: Of) -> bool {
        match &object.entity {
            Entity::Hatch(_) if !self.filled => false,
            Entity::Hatch(hatch) => {
                let Some((triangles, contours)) = fills::hatch_triangles(hatch, self.tolerance)
                else {
                    return false;
                };
                let look = self.look(object, of);
                let solid = (triangles, contours.as_slice());
                let colour = (look.rgba, self.origin);
                fills::add_hatch(&mut self.fills, hatch, solid, colour, look);
                let outline = Look {
                    weight: OUTLINE,
                    ..look
                };
                for contour in &contours {
                    path(
                        &mut self.plain.straight,
                        (contour, true),
                        self.origin,
                        outline,
                    );
                }
                true
            }
            // Without a depth buffer a mask, and so its text, is painted live.
            Entity::MText(_) | Entity::Text(_) if !self.filled => false,
            Entity::MText(text) => {
                self.mask(object, of);
                self.text(object, text, of);
                true
            }
            Entity::Text(text) => {
                self.text(object, &text.projection(), of);
                true
            }
            _ => self.geometry(object, of),
        }
    }

    /// The mask behind a paragraph of text, if it has one (single-line text
    /// has none).
    fn mask(&mut self, object: &Object, of: Of) {
        let Entity::MText(text) = &object.entity else {
            return;
        };
        if text.background.is_none() {
            return;
        }
        let style = self.style_of(text);
        let Some((corners, fill)) = text.mask(&text.layout(&style)) else {
            return;
        };
        let look = self.look(object, of);
        let triangles = fills::quad(corners);
        let colour = fills::mask_color(fill);
        fills::add(&mut self.fills, triangles, (colour, self.origin), look);
    }

    /// The glyphs of a text (single-line text as the paragraph it is shown
    /// as), its decorations as fills, and its frame, shown while selected.
    fn text(&mut self, object: &Object, text: &MText, of: Of) {
        let style = self.style_of(text);
        let look = self.look(object, of);
        let to = (look, self.origin);
        let frame = self.glyphs.text(&mut self.fills, (text, &style), to);
        let look = Look {
            weight: FRAME,
            ..look
        };
        path(&mut self.plain.straight, (&frame, true), self.origin, look);
    }

    /// `text`'s style, or the standard one when the drawing has lost it.
    fn style_of(&self, text: &MText) -> Cow<'a, TextStyle> {
        match self.document.text_style(text.style) {
            Some(style) => Cow::Borrowed(style),
            None => Cow::Owned(TextStyle::standard()),
        }
    }

    /// The segments of a line-like object, and the wide parts of a
    /// polyline; false, adding nothing, for any other kind, or a linetype
    /// the scene cannot hold.
    pub fn geometry(&mut self, object: &Object, of: Of) -> bool {
        let drawn = matches!(
            object.entity,
            Entity::Line { .. }
                | Entity::Circle { .. }
                | Entity::Arc { .. }
                | Entity::Rectangle { .. }
                | Entity::Polyline { .. }
                | Entity::Ellipse(_)
                | Entity::Spline(_)
        );
        let wide =
            matches!(&object.entity, Entity::Polyline { widths, .. } if width::has_widths(widths));
        if !drawn || (wide && !self.filled) {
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
            let (id, piece, order) = (of.id, of.piece, of.order);
            let bounds = object.bounds();
            self.curves.push(Curve {
                id,
                piece,
                bounds,
                order,
            });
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
        // The wide parts are filled in the line's colour; a polyline with a
        // linetype shows its dashed middle only, as the tiles draw it.
        if let Entity::Polyline {
            points,
            closed,
            bulges,
            widths,
        } = &object.entity
        {
            if pattern.is_none() && self.whole && width::has_widths(widths) {
                let wide = width::triangles(points, bulges, widths, *closed, self.tolerance);
                fills::add_lit(&mut self.fills, wide, (look.rgba, self.origin), look);
            }
        }
        true
    }

    fn look(&self, object: &Object, of: Of) -> Look {
        let key = match of.piece {
            Some(index) => crate::view::insert_paint::piece_key(of.id, index),
            None => of.id.0,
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
            order: of.order,
        }
    }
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

fn path(to: &mut Vec<Seg>, (points, closed): (&[Point], bool), origin: Point, look: Look) {
    let back = (closed && points.len() > 2)
        .then(|| points.last().zip(points.first()))
        .flatten();
    let pairs = points.windows(2).map(|w| (&w[0], &w[1]));
    for (a, b) in pairs.chain(back) {
        to.push(segment(*a, *b, origin, look));
    }
}
