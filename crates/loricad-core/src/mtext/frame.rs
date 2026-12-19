//! The reference frame: where the text's box lies in the drawing, how big the
//! layout makes it, and the grips on it.
//!
//! Entities do not know their style, so the context-free queries here
//! (bounds, snapping, grips) lay out in the stock style. A style with another
//! width factor or slant is painted from its own layout but picked and
//! snapped by the stock one.

use std::rc::Rc;

use super::{BackgroundFill, MText};
use crate::grip::{Grip, GripKind};
use crate::text::{memoized_layout, TextLayout};
use crate::text_style::TextStyle;
use crate::{Bounds, Point};

impl MText {
    /// The direction as a unit vector.
    pub fn unit_direction(&self) -> (f64, f64) {
        let length = self.direction.x.hypot(self.direction.y);
        if length > 0.0 && length.is_finite() {
            (self.direction.x / length, self.direction.y / length)
        } else {
            (1.0, 0.0)
        }
    }

    /// The text laid out in `style` (remembered, so asking again is cheap).
    pub fn layout(&self, style: &TextStyle) -> Rc<TextLayout> {
        memoized_layout(self, style)
    }

    /// The width and height of the frame, in the stock style.
    pub fn extent(&self) -> (f64, f64) {
        let layout = self.layout(&TextStyle::standard());
        (layout.frame_width, layout.frame_height)
    }

    /// [`MText::at_raw`] with the text's own mirroring applied: the frame, the
    /// picked area and the grips of mirrored text lie where it is drawn.
    fn at(&self, across: f64, up: f64) -> Point {
        let (across, up) = self.mirrored(across, up);
        self.at_raw(across, up)
    }

    /// `across` and `up` reflected about the insertion point as the text is.
    fn mirrored(&self, across: f64, up: f64) -> (f64, f64) {
        (
            if self.mirror.backward {
                -across
            } else {
                across
            },
            if self.mirror.upside_down { -up } else { up },
        )
    }

    /// A point `across` along the text direction and `up` along its
    /// perpendicular, measured from the insertion point.
    fn at_raw(&self, across: f64, up: f64) -> Point {
        let (ux, uy) = self.unit_direction();
        Point::new(
            self.insertion.x + across * ux - up * uy,
            self.insertion.y + across * uy + up * ux,
        )
    }

    /// Offsets of the box's left edge and top edge from the insertion point.
    fn offsets(&self, width: f64, height: f64) -> (f64, f64) {
        let (across, down) = self.attachment.fractions();
        (-across * width, down * height)
    }

    /// The drawing point for layout coordinates: `x` along the text and `y`
    /// up from the top of the block (so lines sit at negative `y`). The
    /// attachment is applied using `layout`'s own frame.
    ///
    /// Mirrored text (`layout.backward`, `layout.upside_down`) is reflected
    /// about the insertion point, so it reaches left of it or below it; every
    /// glyph point goes through here, so the letters are reflected too.
    pub fn world_point(&self, layout: &TextLayout, x: f64, y: f64) -> Point {
        let (left, top) = self.offsets(layout.frame_width, layout.frame_height);
        let (across, up) = (left + x, top + y);
        self.at_raw(
            if layout.backward { -across } else { across },
            if layout.upside_down { -up } else { up },
        )
    }

    /// The layout coordinates of a drawing point: the inverse of
    /// [`MText::world_point`].
    pub fn layout_point(&self, layout: &TextLayout, world: Point) -> (f64, f64) {
        let (ux, uy) = self.unit_direction();
        let (left, top) = self.offsets(layout.frame_width, layout.frame_height);
        let (dx, dy) = (world.x - self.insertion.x, world.y - self.insertion.y);
        let (across, up) = (dx * ux + dy * uy, -dx * uy + dy * ux);
        (
            if layout.backward { -across } else { across } - left,
            if layout.upside_down { -up } else { up } - top,
        )
    }

    /// The frame's corners: top left, top right, bottom right, bottom left.
    pub fn frame(&self) -> [Point; 4] {
        let (width, height) = self.extent();
        let (left, top) = self.offsets(width, height);
        let (right, bottom) = (left + width, top - height);
        [
            self.at(left, top),
            self.at(right, top),
            self.at(right, bottom),
            self.at(left, bottom),
        ]
    }

    /// The corners of the area the text itself fills, top left first: what a
    /// click picks. The rest of a taller or wider box is empty and is left to
    /// whatever is drawn in it.
    pub fn text_frame(&self) -> [Point; 4] {
        let layout = self.layout(&TextStyle::standard());
        let (left, top) = self.offsets(layout.frame_width, layout.frame_height);
        let (start, end) = layout.text_span;
        let (left, right, bottom) = (left + start, left + end, top - layout.actual_height);
        [
            self.at(left, top),
            self.at(right, top),
            self.at(right, bottom),
            self.at(left, bottom),
        ]
    }

    /// The corners of the mask behind the text, laid out as `layout`, and its
    /// fill; `None` for text without one. It reaches past the text on every
    /// side by the part of the text's height its scale is over 1.
    pub fn mask(&self, layout: &TextLayout) -> Option<([Point; 4], BackgroundFill)> {
        let background = self.background?;
        let margin = (background.scale - 1.0).max(0.0) * self.nominal_height;
        let (left, right) = (-margin, layout.frame_width + margin);
        let (top, bottom) = (margin, -layout.actual_height - margin);
        let corner = |x, y| self.world_point(layout, x, y);
        let corners = [
            corner(left, top),
            corner(right, top),
            corner(right, bottom),
            corner(left, bottom),
        ];
        Some((corners, background.fill))
    }

    /// Whether `p` lies on the area the text fills (its edges count).
    pub fn text_contains(&self, p: Point) -> bool {
        let layout = self.layout(&TextStyle::standard());
        let (left, top) = self.offsets(layout.frame_width, layout.frame_height);
        let (start, end) = layout.text_span;
        let (ux, uy) = self.unit_direction();
        let (dx, dy) = (p.x - self.insertion.x, p.y - self.insertion.y);
        let (across, up) = self.mirrored(dx * ux + dy * uy, -dx * uy + dy * ux);
        (left + start..=left + end).contains(&across)
            && (top - layout.actual_height..=top).contains(&up)
    }

    /// Whether `p` lies inside the frame (its edges count).
    pub fn contains(&self, p: Point) -> bool {
        let (ux, uy) = self.unit_direction();
        let (width, height) = self.extent();
        let (left, top) = self.offsets(width, height);
        let (dx, dy) = (p.x - self.insertion.x, p.y - self.insertion.y);
        let (across, up) = self.mirrored(dx * ux + dy * uy, -dx * uy + dy * ux);
        (left..=left + width).contains(&across) && (top - height..=top).contains(&up)
    }

    pub fn bounds(&self) -> Bounds {
        let [a, b, c, d] = self.frame();
        Bounds::from_points(a, c).union(Bounds::from_points(b, d))
    }

    /// Where an object snap can land: the insertion point, the four corners
    /// and the four edge middles.
    pub fn snap_points(&self) -> Vec<Point> {
        let corners = self.frame();
        let mut points = vec![self.insertion];
        points.extend(corners);
        points.extend((0..4).map(|i| {
            let (a, b) = (corners[i], corners[(i + 1) % 4]);
            Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0)
        }));
        points
    }

    /// The insertion point, which moves the text, then, when the text wraps,
    /// the middle of the right edge, which sets the width.
    pub fn grips(&self) -> Vec<Grip> {
        let mut grips = vec![Grip {
            at: self.insertion,
            kind: GripKind::Move,
        }];
        if self.reference_width > 0.0 {
            let (width, height) = self.extent();
            let (left, top) = self.offsets(width, height);
            let stretch = |across: f64, up: f64| Grip {
                at: self.at(across, up),
                kind: GripKind::Stretch,
            };
            grips.push(stretch(left + width, top - height / 2.0));
            grips.push(stretch(left + width / 2.0, top - height));
            grips.push(stretch(left + width, top - height));
        }
        grips
    }

    /// The text with grip `index` dragged to `to`. The right grip sets the
    /// width, the bottom one the box height and the corner both, each moving
    /// its edge and keeping the opposite one where it is.
    pub fn with_grip_moved(&self, index: usize, to: Point) -> Option<MText> {
        let grips = self.grips();
        let from = grips.get(index)?.at;
        let (dx, dy) = (to.x - from.x, to.y - from.y);
        if !(dx.is_finite() && dy.is_finite()) {
            return None;
        }
        if index == 0 {
            return Some(self.translated(dx, dy));
        }
        let (ux, uy) = self.unit_direction();
        let (along, up) = self.mirrored(dx * ux + dy * uy, -dx * uy + dy * ux);
        let (old_width, old_height) = self.extent();
        let width = if index == 2 {
            old_width
        } else {
            old_width + along
        };
        let height = if index == 1 {
            old_height
        } else {
            old_height - up
        };
        if !(width.is_finite() && width > 1e-9 && height.is_finite()) {
            return None;
        }
        let mut moved = self.clone();
        moved.reference_width = width;
        if index != 1 {
            moved.reference_height = height.max(0.0);
        }
        // The layout decides how tall the box really is (never under its text).
        let new_height = moved.extent().1;
        let (old_left, old_top) = self.offsets(old_width, old_height);
        let (new_left, new_top) = self.offsets(width, new_height);
        let (shift, rise) = (old_left - new_left, old_top - new_top);
        moved.insertion = Point::new(
            self.insertion.x + shift * ux - rise * uy,
            self.insertion.y + shift * uy + rise * ux,
        );
        Some(moved)
    }
}
