//! What a table draws: its grid lines, without those inside merged cells, and
//! the text of each cell.

use crate::block::{TextHorizontal, TextVertical};
use crate::table::Table;
use crate::{Entity, SingleLineText};

/// The distance of each edge from the first, one more than `sizes`.
fn edges(sizes: &[f64]) -> Vec<f64> {
    std::iter::once(0.0)
        .chain(sizes.iter().scan(0.0, |at, s| {
            *at += s;
            Some(*at)
        }))
        .collect()
}

impl Table {
    /// The text of the cell whose top left is `left` across and `top` down,
    /// `width` by `height`: one line, left of the cell and half way down.
    pub(crate) fn text_in(
        &self,
        text: &str,
        left: f64,
        top: f64,
        width: f64,
        height: f64,
    ) -> SingleLineText {
        let pad = self.text_height * 0.5;
        let at = self.point_at(left + pad.min(width / 2.0), top + height / 2.0);
        let mut t = SingleLineText::new(at, self.text_height, text, self.text_style);
        t.placement.rotation = self.rotation;
        t.placement.horizontal = TextHorizontal::Left;
        t.placement.vertical = TextVertical::Middle;
        t
    }

    /// Where the cell (`row`, `column`) is, merged into a block or not: its
    /// left and top from the table's first corner, and its width and height.
    pub(crate) fn extent_of(&self, row: usize, column: usize) -> (f64, f64, f64, f64) {
        let (xs, ys) = (edges(&self.columns), edges(&self.rows));
        let (row, column) = self.anchor_of(row, column);
        let (rows, columns) = self
            .merge_containing(row, column)
            .map_or((1, 1), |m| (m.rows, m.columns));
        (
            xs[column],
            ys[row],
            xs[column + columns] - xs[column],
            ys[row + rows] - ys[row],
        )
    }

    /// Everything the table draws: the grid lines and each cell's text.
    pub fn picture(&self) -> Vec<Entity> {
        self.picture_hiding(None)
    }

    /// [`Self::picture`] without the text of one cell: the one an editor is
    /// open on, which draws it itself.
    pub fn picture_hiding(&self, hidden: Option<(usize, usize)>) -> Vec<Entity> {
        let (xs, ys) = (edges(&self.columns), edges(&self.rows));
        let (rows, columns) = (self.rows.len(), self.columns.len());
        // Which cell edges lie inside a merged block and so are not drawn:
        // the edge above each cell, and the edge to the left of it.
        let mut above = vec![
            false;
            if self.merges.is_empty() {
                0
            } else {
                (rows + 1) * columns
            }
        ];
        let mut left = vec![false; above.len() / columns.max(1) * (columns + 1)];
        for m in &self.merges {
            for r in m.row..m.row + m.rows {
                for c in m.column..m.column + m.columns {
                    above[r * columns + c] = r > m.row;
                    left[r * (columns + 1) + c] = c > m.column;
                }
            }
        }
        let mut pieces = Vec::new();
        let mut line = |a: (f64, f64), b: (f64, f64)| {
            pieces.push(Entity::Line {
                start: self.point_at(a.0, a.1),
                end: self.point_at(b.0, b.1),
            });
        };
        for (i, &y) in ys.iter().enumerate() {
            let mut run: Option<usize> = None;
            for c in 0..=columns {
                let drawn = c < columns && !above.get(i * columns + c).copied().unwrap_or(false);
                match (run, drawn) {
                    (None, true) => run = Some(c),
                    (Some(from), false) => {
                        line((xs[from], y), (xs[c], y));
                        run = None;
                    }
                    _ => {}
                }
            }
        }
        for (j, &x) in xs.iter().enumerate() {
            let mut run: Option<usize> = None;
            for r in 0..=rows {
                let drawn = r < rows && !left.get(r * (columns + 1) + j).copied().unwrap_or(false);
                match (run, drawn) {
                    (None, true) => run = Some(r),
                    (Some(from), false) => {
                        line((x, ys[from]), (x, ys[r]));
                        run = None;
                    }
                    _ => {}
                }
            }
        }
        let blocks: std::collections::HashMap<_, _> = self
            .merges
            .iter()
            .map(|m| ((m.row, m.column), (m.rows, m.columns)))
            .collect();
        for r in 0..rows {
            for c in 0..columns {
                let text = &self.cells[r * columns + c];
                if !text.is_empty() && hidden != Some((r, c)) {
                    let (down, across) = blocks.get(&(r, c)).copied().unwrap_or((1, 1));
                    let (x, y) = (xs[c], ys[r]);
                    let (w, h) = (xs[c + across] - x, ys[r + down] - y);
                    // As multiline text, the form every drawing path knows how
                    // to draw, pick and plot.
                    let t = self.text_in(text, x, y, w, h);
                    pieces.push(Entity::MText(Box::new(t.projection())));
                }
            }
        }
        pieces
    }
}
