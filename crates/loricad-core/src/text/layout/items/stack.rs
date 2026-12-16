//! Stacked text (`\S1/2;`) as one cluster, at the height the text has there:
//! AutoCAD writes the smaller size of a fraction or a tolerance in the text
//! (`\H0.7x;` before the stack), so nothing is made smaller here.

use std::ops::Range;

use super::{stroke, Bar, Builder, Cluster, Elem, ShapedGlyph};
use crate::text::font::{self, FontFace};
use crate::text::stack::split_stack;

/// How far the baseline of the upper part is above that of the lower one, in
/// text heights. Measured on a tolerance AutoCAD drew.
const PITCH: f64 = 1.5;
/// The same with a bar between them, measured on a fraction AutoCAD drew.
const BAR_PITCH: f64 = 4.0 / 3.0;
/// The same for a slanted fraction, whose parts are side by side.
const SLANTED_PITCH: f64 = 0.86;
/// The slash of a slanted fraction, in text heights.
const SLASH: f64 = 1.4;

impl Builder<'_> {
    /// A stack: the numerator over the denominator, with a bar for `/`,
    /// none for `^`, and slanted for `#`. It is one cluster, so it wraps, is
    /// selected and is deleted as a unit.
    pub(super) fn stack(&mut self, text: &str, range: Range<usize>, state: usize) {
        let payload = text.get(2..text.len().saturating_sub(1)).unwrap_or("");
        let parts = split_stack(payload);
        let Some(divider) = parts.divider else {
            self.segment(&parts.numerator, range, false, state);
            return;
        };
        let s = self.states[state];
        let look = stroke::look(self.cx, &s);
        let face = look
            .as_ref()
            .map_or_else(|| s.outline_face(), |_| FontFace::LcRoman);
        let cap_height = match &look {
            Some(l) => l.font.metrics.cap_height,
            None => match font::metrics_of(face) {
                Some(m) => m.cap_height,
                None => return,
            },
        };
        let h = s.height;
        let (num, nw) = self.shape_flat(&parts.numerator, state, 1.0);
        let (den, dw) = self.shape_flat(&parts.denominator, state, 1.0);
        let (mut glyphs, mut bars) = (Vec::new(), Vec::new());
        let mut place = |run: Vec<ShapedGlyph>, dx: f64, dy: f64| {
            glyphs.extend(run.into_iter().map(|g| ShapedGlyph {
                dx: g.dx + dx,
                dy: g.dy + dy,
                ..g
            }));
        };
        let mut pitch = PITCH * h;
        let width = match divider {
            '#' => {
                pitch = SLANTED_PITCH * h;
                let (slash, sw) = self.shape_flat("/", state, SLASH);
                place(num, 0.0, pitch);
                place(slash, nw, (pitch + h - SLASH * h) / 2.0);
                place(den, nw + sw, 0.0);
                nw + sw + dw
            }
            '/' => {
                pitch = BAR_PITCH * h;
                let width = nw.max(dw);
                place(num, (width - nw) / 2.0, pitch);
                place(den, (width - dw) / 2.0, 0.0);
                bars.push(Bar {
                    x0: 0.0,
                    x1: width,
                    y: (h + pitch) / 2.0,
                    thickness: 0.045 * h,
                });
                width
            }
            // A tolerance: the signs one under the other.
            _ => {
                place(num, 0.0, pitch);
                place(den, 0.0, 0.0);
                nw.max(dw)
            }
        };
        self.elems.push(Elem::Cluster(Cluster {
            glyphs,
            advance: width,
            space: false,
            first: parts.numerator.chars().next().unwrap_or(' '),
            last: parts.denominator.chars().next_back().unwrap_or(' '),
            break_after: false,
            state,
            source: range,
            at_start: true,
            face,
            scale_y: h / cap_height,
            bars,
            unit: true,
            tall: pitch + h,
            weight: look.as_ref().map_or(0, |l| l.weight),
            slant: look.as_ref().map_or(0.0, |l| l.slant),
        }));
    }
}
