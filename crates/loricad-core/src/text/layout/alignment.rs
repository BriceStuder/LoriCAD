//! Horizontal placement of centred, right-aligned and justified lines.

use std::ops::Range;

use super::{TextLayout, EPS};
use crate::text::paragraph::ParagraphAlignment;

/// A space's end on a line: what lies after it moves when the line is
/// justified.
pub(super) struct Gap {
    pub(super) x: f64,
    pub(super) glyph: usize,
    pub(super) caret: usize,
}

/// A line that is not left aligned, to be moved once the width is known.
pub(super) struct Aligned {
    pub(super) line: usize,
    pub(super) align: ParagraphAlignment,
    pub(super) justify: bool,
    pub(super) visible: f64,
    pub(super) gaps: Vec<Gap>,
    pub(super) glyphs: Range<usize>,
    pub(super) carets: Range<usize>,
    pub(super) decorations: Range<usize>,
}

/// Move a line to the right or centre of `target`, or spread its words to
/// fill it.
pub(super) fn align_line(out: &mut TextLayout, a: &Aligned, target: f64) {
    let room = (target - a.visible).max(0.0);
    let (offset, extra) = match a.align {
        ParagraphAlignment::Right => (room, 0.0),
        ParagraphAlignment::Center => (room / 2.0, 0.0),
        ParagraphAlignment::Justified if a.justify && !a.gaps.is_empty() => {
            (0.0, room / a.gaps.len() as f64)
        }
        _ => return,
    };
    let after = |pass: &dyn Fn(&Gap) -> bool| {
        offset + extra * a.gaps.iter().filter(|g| pass(g)).count() as f64
    };
    for i in a.glyphs.clone() {
        let dx = after(&|g| g.glyph <= i);
        out.glyphs[i].x += dx;
    }
    for j in a.carets.clone() {
        let dx = after(&|g| g.caret <= j);
        out.carets[j].x += dx;
    }
    for d in a.decorations.clone() {
        let (dx0, dx1) = (
            after(&|g| g.x <= out.decorations[d].x0 + EPS),
            after(&|g| g.x <= out.decorations[d].x1 + EPS),
        );
        out.decorations[d].x0 += dx0;
        out.decorations[d].x1 += dx1;
    }
    out.lines[a.line].width += offset + extra * a.gaps.len() as f64;
}
