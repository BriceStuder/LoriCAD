//! Merged cells: a block of cells that is one, drawn without the lines inside
//! it and with the text of its top left cell in the middle of the block's
//! height. Cells covered by a merge (all but the top left) hold no text.

use crate::table::{Table, TableError, MAX_CELL_BYTES};

/// A block of `rows` by `columns` cells whose top left is (`row`, `column`).
/// It covers at least two cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Merge {
    pub row: usize,
    pub column: usize,
    pub rows: usize,
    pub columns: usize,
}

impl Merge {
    pub fn contains(&self, row: usize, column: usize) -> bool {
        (self.row..self.row + self.rows).contains(&row)
            && (self.column..self.column + self.columns).contains(&column)
    }

    fn meets(&self, other: &Merge) -> bool {
        self.row < other.row + other.rows
            && other.row < self.row + self.rows
            && self.column < other.column + other.columns
            && other.column < self.column + self.columns
    }

    /// After a row is put in at `at` (above the row now there): the block
    /// moves down if it is below, and takes the row in if it is across it.
    pub(crate) fn with_row_inserted(mut self, at: usize) -> Merge {
        if at <= self.row {
            self.row += 1;
        } else if at < self.row + self.rows {
            self.rows += 1;
        }
        self
    }

    pub(crate) fn with_column_inserted(mut self, at: usize) -> Merge {
        if at <= self.column {
            self.column += 1;
        } else if at < self.column + self.columns {
            self.columns += 1;
        }
        self
    }

    /// After row `at` is taken out: `None` when nothing of the block is left.
    pub(crate) fn with_row_removed(mut self, at: usize) -> Option<Merge> {
        if at < self.row {
            self.row -= 1;
        } else if at < self.row + self.rows {
            self.rows -= 1;
        }
        (self.rows > 0).then_some(self)
    }

    pub(crate) fn with_column_removed(mut self, at: usize) -> Option<Merge> {
        if at < self.column {
            self.column -= 1;
        } else if at < self.column + self.columns {
            self.columns -= 1;
        }
        (self.columns > 0).then_some(self)
    }
}

/// `merges` without those that no longer cover two cells.
pub(crate) fn kept(merges: impl IntoIterator<Item = Merge>) -> Vec<Merge> {
    merges
        .into_iter()
        .filter(|m| m.rows * m.columns > 1)
        .collect()
}

impl Table {
    /// The block of merged cells that cell (`row`, `column`) is in.
    pub fn merge_containing(&self, row: usize, column: usize) -> Option<&Merge> {
        self.merges.iter().find(|m| m.contains(row, column))
    }

    /// The cell that holds the text of cell (`row`, `column`): its own, or
    /// the top left one of the block it is merged into.
    pub fn anchor_of(&self, row: usize, column: usize) -> (usize, usize) {
        self.merge_containing(row, column)
            .map_or((row, column), |m| (m.row, m.column))
    }

    /// Whether the merges fit the table: inside it, each over at least two
    /// cells, none sharing a cell, and no text in a covered cell.
    pub(crate) fn validate_merges(&self) -> Result<(), TableError> {
        let (rows, columns) = (self.rows.len(), self.columns.len());
        if self.merges.len() > rows * columns / 2 {
            return Err(TableError::BadMerge);
        }
        let mut taken = vec![false; rows * columns];
        for m in &self.merges {
            let fits = m.rows >= 1
                && m.columns >= 1
                && m.rows * m.columns > 1
                && m.row.checked_add(m.rows).is_some_and(|end| end <= rows)
                && m.column
                    .checked_add(m.columns)
                    .is_some_and(|end| end <= columns);
            if !fits {
                return Err(TableError::BadMerge);
            }
            for r in m.row..m.row + m.rows {
                for c in m.column..m.column + m.columns {
                    let at = r * columns + c;
                    let covered = (r, c) != (m.row, m.column);
                    if std::mem::replace(&mut taken[at], true)
                        || (covered && !self.cells[at].is_empty())
                    {
                        return Err(TableError::BadMerge);
                    }
                }
            }
        }
        Ok(())
    }

    /// The cells from (`row`, `column`) to the other corner made one block,
    /// widened to take in any block they cut across. The words of the cells
    /// are joined, in reading order, in the top left one. Refused when that
    /// is one cell, or its words would be too long.
    pub fn with_merged(
        &self,
        first: (usize, usize),
        second: (usize, usize),
    ) -> Result<Table, TableError> {
        let (mut r0, mut r1) = (first.0.min(second.0), first.0.max(second.0));
        let (mut c0, mut c1) = (first.1.min(second.1), first.1.max(second.1));
        if r1 >= self.rows.len() || c1 >= self.columns.len() {
            return Err(TableError::BadMerge);
        }
        loop {
            let area = Merge {
                row: r0,
                column: c0,
                rows: r1 - r0 + 1,
                columns: c1 - c0 + 1,
            };
            let Some(m) = self.merges.iter().find(|m| {
                m.meets(&area)
                    && (m.row < r0
                        || m.column < c0
                        || m.row + m.rows > r1 + 1
                        || m.column + m.columns > c1 + 1)
            }) else {
                break;
            };
            r0 = r0.min(m.row);
            c0 = c0.min(m.column);
            r1 = r1.max(m.row + m.rows - 1);
            c1 = c1.max(m.column + m.columns - 1);
        }
        let block = Merge {
            row: r0,
            column: c0,
            rows: r1 - r0 + 1,
            columns: c1 - c0 + 1,
        };
        if block.rows * block.columns < 2 {
            return Err(TableError::BadMerge);
        }
        let mut out = self.clone();
        let mut words = Vec::new();
        for r in r0..=r1 {
            for c in c0..=c1 {
                let cell = &mut out.cells[r * self.columns.len() + c];
                if !cell.is_empty() {
                    words.push(std::mem::take(cell));
                }
            }
        }
        let joined = words.join(" ");
        if joined.len() > MAX_CELL_BYTES {
            return Err(TableError::BadText);
        }
        out.cells[r0 * self.columns.len() + c0] = joined;
        out.merges.retain(|m| !m.meets(&block));
        out.merges.push(block);
        out.validate().map(|()| out)
    }

    /// The block that cell (`row`, `column`) is in, split into single
    /// cells again; the words stay in its top left one. Refused for a cell
    /// that is not merged.
    pub fn with_unmerged(&self, row: usize, column: usize) -> Result<Table, TableError> {
        let mut out = self.clone();
        let before = out.merges.len();
        out.merges.retain(|m| !m.contains(row, column));
        if out.merges.len() == before {
            return Err(TableError::BadMerge);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Point, TextStyleId};

    /// Three rows by three columns; cells are named "r<row>c<column>".
    fn table() -> Table {
        let mut t = Table::new(Point::new(0.0, 0.0), 3, 3, 8.0, 30.0, 2.5, TextStyleId(0));
        for r in 0..3 {
            for c in 0..3 {
                t.cells[r * 3 + c] = format!("r{r}c{c}");
            }
        }
        t
    }

    #[test]
    fn merging_joins_the_words_in_reading_order_into_the_top_left() {
        let t = table().with_merged((1, 1), (0, 0)).unwrap();
        assert_eq!(
            t.merges,
            [Merge {
                row: 0,
                column: 0,
                rows: 2,
                columns: 2
            }]
        );
        assert_eq!(t.cells[0], "r0c0 r0c1 r1c0 r1c1");
        assert!(t.cells[1].is_empty() && t.cells[3].is_empty() && t.cells[4].is_empty());
        assert_eq!(t.cells[2], "r0c2");
        assert_eq!(t.anchor_of(1, 1), (0, 0));
        assert!(table().with_merged((1, 1), (1, 1)).is_err());
    }

    #[test]
    fn merging_across_a_block_takes_the_whole_block_in() {
        let t = table().with_merged((0, 0), (1, 1)).unwrap();
        let wider = t.with_merged((1, 1), (2, 2)).unwrap();
        assert_eq!(wider.merges.len(), 1);
        assert_eq!(
            (wider.merges[0].rows, wider.merges[0].columns),
            (3, 3),
            "the block that was cut across is inside the new one"
        );
    }

    #[test]
    fn unmerging_keeps_the_words_in_the_top_left_cell() {
        let t = table().with_merged((0, 0), (0, 1)).unwrap();
        let back = t.with_unmerged(0, 1).unwrap();
        assert!(back.merges.is_empty());
        assert_eq!(back.cells[0], "r0c0 r0c1");
        assert!(back.with_unmerged(0, 0).is_err());
    }

    #[test]
    fn a_merge_that_overlaps_leaves_the_table_or_hides_text_is_invalid() {
        let m = |row, column, rows, columns| Merge {
            row,
            column,
            rows,
            columns,
        };
        let mut t = table();
        t.merges = vec![m(0, 0, 2, 2), m(1, 1, 2, 2)];
        assert_eq!(t.validate(), Err(TableError::BadMerge));
        t.merges = vec![m(2, 2, 2, 1)];
        assert_eq!(t.validate(), Err(TableError::BadMerge));
        t.merges = vec![m(0, 0, 1, 1)];
        assert_eq!(t.validate(), Err(TableError::BadMerge));
        t.merges = vec![m(0, 0, 1, 2)];
        assert_eq!(t.validate(), Err(TableError::BadMerge), "r0c1 has words");
        t.cells[1].clear();
        assert_eq!(t.validate(), Ok(()));
    }

    #[test]
    fn a_block_follows_rows_and_columns_put_in_or_taken_out() {
        let block = Merge {
            row: 1,
            column: 1,
            rows: 2,
            columns: 2,
        };
        assert_eq!(block.with_row_inserted(1).row, 2);
        assert_eq!(block.with_row_inserted(2).rows, 3);
        assert_eq!(block.with_row_inserted(3).rows, 2);
        assert_eq!(block.with_row_removed(0).unwrap().row, 0);
        assert_eq!(block.with_row_removed(1).unwrap().rows, 1);
        assert_eq!(block.with_column_inserted(0).column, 2);
        let one = Merge { rows: 1, ..block };
        assert_eq!(one.with_row_removed(1), None);
        assert!(kept([Merge { columns: 1, ..one }]).is_empty());
    }

    #[test]
    fn a_merged_block_is_drawn_without_the_lines_inside_it() {
        let length = |t: &Table| -> f64 {
            t.picture()
                .iter()
                .map(|e| match e {
                    crate::Entity::Line { start, end } => (end.x - start.x).hypot(end.y - start.y),
                    _ => 0.0,
                })
                .sum()
        };
        // Four lines 90 long and four 24 long, and a block of two rows by two
        // columns takes out 60 of the line between its rows and 16 of the
        // one between its columns.
        assert!((length(&table()) - 456.0).abs() < 1e-9);
        let merged = table().with_merged((0, 0), (1, 1)).unwrap();
        assert!((length(&merged) - 380.0).abs() < 1e-9);
        // Its text is drawn once, in the middle of the block's height.
        let texts: Vec<_> = merged
            .picture()
            .into_iter()
            .filter_map(|e| match e {
                crate::Entity::MText(m) => Some(m.insertion),
                _ => None,
            })
            .collect();
        // The block's words, then the five other cells' own.
        assert_eq!(texts.len(), 6);
        // Row 2's own text sits half a row (4) below its top edge, the block's
        // half of two rows (8) below its own, which is 16 higher up.
        assert!((texts[0].y - texts[3].y - 12.0).abs() < 1e-9);
    }
}
