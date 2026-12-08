//! What a table draws: its grid lines, without those inside merged cells, and
//! the text of each cell.

use crate::block::{TextHorizontal, TextVertical};
use crate::table::Table;
use crate::{CellAlign, Entity, SingleLineText};

/// The distance of each edge from the first, one more than `sizes`.
pub(crate) fn edges(sizes: &[f64]) -> Vec<f64> {
    std::iter::once(0.0)
        .chain(sizes.iter().scan(0.0, |at, s| {
            *at += s;
            Some(*at)
        }))
        .collect()
}

impl Table {
    /// The text of the cell whose top left is `left` across and `top` down,
    /// `width` by `height`: one line, placed as `align` says, a little in
    /// from the edge it is against.
    pub(crate) fn text_in(
        &self,
        text: &str,
        (left, top, width, height): (f64, f64, f64, f64),
        align: CellAlign,
    ) -> SingleLineText {
        let pad = self.text_height * 0.5;
        let (across, down) = (pad.min(width / 2.0), pad.min(height / 2.0));
        let x = match align.horizontal() {
            TextHorizontal::Left => left + across,
            TextHorizontal::Center => left + width / 2.0,
            TextHorizontal::Right => left + width - across,
        };
        let y = match align.vertical() {
            TextVertical::Top => top + down,
            TextVertical::Bottom => top + height - down,
            _ => top + height / 2.0,
        };
        let mut t =
            SingleLineText::new(self.point_at(x, y), self.text_height, text, self.text_style);
        t.placement.rotation = self.rotation;
        t.placement.horizontal = align.horizontal();
        t.placement.vertical = align.vertical();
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

    /// Which cell edges lie inside a merged block and so are not drawn: the
    /// edge above each cell (`rows + 1` by `columns`) and the edge to the
    /// left of it (`rows` by `columns + 1`). Both are empty without merges.
    pub(crate) fn inner_edges(&self) -> (Vec<bool>, Vec<bool>) {
        let (rows, columns) = (self.rows.len(), self.columns.len());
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
        (above, left)
    }

    /// What the table draws as the plain grid does: its pieces when it has
    /// no borders of its own, otherwise only its text (the borders are
    /// [`Self::border_strokes`]).
    pub fn plain_picture(&self) -> Vec<Entity> {
        let mut pieces = self.picture();
        if self.borders.is_some() {
            pieces.retain(|p| matches!(p, Entity::MText(_)));
        }
        pieces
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
        let (above, left) = self.inner_edges();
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
                    let t = self.text_in(text, (x, y, w, h), self.align_of(r, c));
                    pieces.push(Entity::MText(Box::new(t.projection())));
                }
            }
        }
        pieces
    }
}

#[cfg(test)]
mod tests {
    use crate::block::{TextHorizontal, TextVertical};
    use crate::{CellAlign, Point, Table, TextStyleId};

    /// One cell 30 wide and 10 high at the origin, text 2 high (so 1 in from
    /// an edge it is against), holding "x".
    fn one_cell(align: CellAlign) -> Table {
        let mut t = Table::new(Point::new(0.0, 0.0), 1, 1, 10.0, 30.0, 2.0, TextStyleId(0));
        t.cells[0] = "x".to_owned();
        t.with_align(0, 0, align).unwrap()
    }

    fn placed(align: CellAlign) -> (Point, TextHorizontal, TextVertical) {
        let t = one_cell(align).cell_text(0, 0).unwrap();
        (
            t.placement.position,
            t.placement.horizontal,
            t.placement.vertical,
        )
    }

    #[test]
    fn text_sits_where_the_alignment_says() {
        let (at, h, v) = placed(CellAlign::TopLeft);
        assert_eq!((at.x, at.y), (1.0, -1.0));
        assert_eq!((h, v), (TextHorizontal::Left, TextVertical::Top));
        let (at, h, v) = placed(CellAlign::MiddleCenter);
        assert_eq!((at.x, at.y), (15.0, -5.0));
        assert_eq!((h, v), (TextHorizontal::Center, TextVertical::Middle));
        let (at, h, v) = placed(CellAlign::BottomRight);
        assert_eq!((at.x, at.y), (29.0, -9.0));
        assert_eq!((h, v), (TextHorizontal::Right, TextVertical::Bottom));
    }

    #[test]
    fn a_merged_block_aligns_in_the_whole_block() {
        let mut t = Table::new(Point::new(0.0, 0.0), 1, 2, 10.0, 30.0, 2.0, TextStyleId(0));
        t.cells[0] = "x".to_owned();
        let t = t.with_merged((0, 0), (0, 1)).unwrap();
        let t = t.with_align(0, 0, CellAlign::MiddleRight).unwrap();
        let at = t.cell_text(0, 1).unwrap().placement.position;
        assert_eq!((at.x, at.y), (59.0, -5.0));
    }
}
