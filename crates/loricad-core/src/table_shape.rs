//! Adding and removing a table's rows and columns. The first corner stays
//! where it is, so a row added above the first pushes the rest down.

use crate::table::{Table, TableError, MAX_COLUMNS, MAX_ROWS};
use crate::table_merge::kept;
use crate::CellAlign;

impl Table {
    /// A new empty row of `height` at `at` (0 is above the first row, the
    /// number of rows is below the last). Refused beyond [`MAX_ROWS`] or for
    /// a height that is not above zero.
    pub fn with_row_inserted(&self, at: usize, height: f64) -> Result<Table, TableError> {
        if at > self.rows.len() || self.rows.len() >= MAX_ROWS {
            return Err(TableError::BadShape);
        }
        let mut out = self.clone();
        out.rows.insert(at, height);
        let width = self.columns.len();
        out.cells
            .splice(at * width..at * width, vec![String::new(); width]);
        if !out.aligns.is_empty() {
            out.aligns
                .splice(at * width..at * width, vec![CellAlign::default(); width]);
        }
        if !out.fills.is_empty() {
            out.fills.splice(at * width..at * width, vec![None; width]);
        }
        out.merges = kept(self.merges.iter().map(|m| m.with_row_inserted(at)));
        out.validate().map(|()| out)
    }

    /// A new empty column of `width` at `at` (0 is left of the first column).
    pub fn with_column_inserted(&self, at: usize, width: f64) -> Result<Table, TableError> {
        if at > self.columns.len() || self.columns.len() >= MAX_COLUMNS {
            return Err(TableError::BadShape);
        }
        let mut out = self.clone();
        out.columns.insert(at, width);
        let old = self.columns.len();
        out.cells = (0..self.rows.len())
            .flat_map(|row| {
                let mut line = self.cells[row * old..(row + 1) * old].to_vec();
                line.insert(at, String::new());
                line
            })
            .collect();
        if !self.aligns.is_empty() {
            out.aligns = self
                .aligns
                .chunks(old)
                .flat_map(|line| {
                    let mut line = line.to_vec();
                    line.insert(at, CellAlign::default());
                    line
                })
                .collect();
        }
        if !self.fills.is_empty() {
            out.fills = self
                .fills
                .chunks(old)
                .flat_map(|line| {
                    let mut line = line.to_vec();
                    line.insert(at, None);
                    line
                })
                .collect();
        }
        out.merges = kept(self.merges.iter().map(|m| m.with_column_inserted(at)));
        out.validate().map(|()| out)
    }

    /// Without row `at` and its text. Refused for the only row.
    pub fn with_row_removed(&self, at: usize) -> Result<Table, TableError> {
        if at >= self.rows.len() || self.rows.len() == 1 {
            return Err(TableError::BadShape);
        }
        let mut out = self.clone();
        out.rows.remove(at);
        let width = self.columns.len();
        out.cells.drain(at * width..(at + 1) * width);
        if !out.aligns.is_empty() {
            out.aligns.drain(at * width..(at + 1) * width);
        }
        if !out.fills.is_empty() {
            out.fills.drain(at * width..(at + 1) * width);
        }
        out.merges = kept(self.merges.iter().filter_map(|m| m.with_row_removed(at)));
        out.validate().map(|()| out)
    }

    /// Without column `at` and its text. Refused for the only column.
    pub fn with_column_removed(&self, at: usize) -> Result<Table, TableError> {
        if at >= self.columns.len() || self.columns.len() == 1 {
            return Err(TableError::BadShape);
        }
        let mut out = self.clone();
        out.columns.remove(at);
        let old = self.columns.len();
        out.cells = self
            .cells
            .chunks(old)
            .flat_map(|line| {
                let mut line = line.to_vec();
                line.remove(at);
                line
            })
            .collect();
        if !self.aligns.is_empty() {
            out.aligns = self
                .aligns
                .chunks(old)
                .flat_map(|line| {
                    let mut line = line.to_vec();
                    line.remove(at);
                    line
                })
                .collect();
        }
        if !self.fills.is_empty() {
            out.fills = self
                .fills
                .chunks(old)
                .flat_map(|line| {
                    let mut line = line.to_vec();
                    line.remove(at);
                    line
                })
                .collect();
        }
        out.merges = kept(self.merges.iter().filter_map(|m| m.with_column_removed(at)));
        out.validate().map(|()| out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CellAlign, Point, TextStyleId};

    /// Rows a, b and columns 1, 2: cells a1 a2 / b1 b2.
    fn table() -> Table {
        let mut t = Table::new(Point::new(0.0, 0.0), 2, 2, 8.0, 30.0, 2.5, TextStyleId(0));
        t.cells = ["a1", "a2", "b1", "b2"].map(String::from).to_vec();
        t
    }

    /// The table with a1 at the top right, a2 at the bottom left, b1 at the
    /// bottom right and b2 left as it is.
    fn aligned() -> Table {
        let t = table().with_align(0, 0, CellAlign::TopRight).unwrap();
        let t = t.with_align(0, 1, CellAlign::BottomLeft).unwrap();
        t.with_align(1, 0, CellAlign::BottomRight).unwrap()
    }

    fn codes(t: &Table) -> Vec<u8> {
        t.aligns.iter().map(|a| a.code()).collect()
    }

    #[test]
    fn rows_and_columns_going_in_or_out_take_the_alignments_with_them() {
        // The middle left (4) is what a cell has until it is aligned.
        assert_eq!(codes(&aligned()), [3, 7, 9, 4]);
        let row = aligned().with_row_inserted(1, 5.0).unwrap();
        assert_eq!(codes(&row), [3, 7, 4, 4, 9, 4]);
        let column = aligned().with_column_inserted(1, 5.0).unwrap();
        assert_eq!(codes(&column), [3, 4, 7, 9, 4, 4]);
        let row = aligned().with_row_removed(0).unwrap();
        assert_eq!(codes(&row), [9, 4]);
        let column = aligned().with_column_removed(0).unwrap();
        assert_eq!(codes(&column), [7, 4]);
        for t in [&row, &column] {
            assert!(t.validate().is_ok());
        }
        // A table with no alignments of its own still has none.
        assert!(table().with_row_inserted(0, 5.0).unwrap().aligns.is_empty());
    }

    #[test]
    fn rows_and_columns_going_in_or_out_take_the_fills_with_them() {
        let red = Some(crate::Color::Rgb(255, 0, 0));
        let mut t = table();
        t.fills = vec![red, None, None, red];
        let row = t.with_row_inserted(1, 5.0).unwrap();
        assert_eq!(row.fills, [red, None, None, None, None, red]);
        let column = t.with_column_inserted(1, 5.0).unwrap();
        assert_eq!(column.fills, [red, None, None, None, None, red]);
        assert_eq!(t.with_row_removed(0).unwrap().fills, [None, red]);
        assert_eq!(t.with_column_removed(0).unwrap().fills, [None, red]);
        assert!(row.validate().is_ok() && column.validate().is_ok());
    }

    #[test]
    fn a_row_goes_in_with_empty_cells_and_the_rest_keep_their_text() {
        let above = table().with_row_inserted(0, 5.0).unwrap();
        assert_eq!(above.rows, [5.0, 8.0, 8.0]);
        assert_eq!(above.cells, ["", "", "a1", "a2", "b1", "b2"]);
        let below = table().with_row_inserted(2, 5.0).unwrap();
        assert_eq!(below.cells, ["a1", "a2", "b1", "b2", "", ""]);
        assert!(table().with_row_inserted(3, 5.0).is_err());
        assert!(table().with_row_inserted(1, 0.0).is_err());
    }

    #[test]
    fn a_column_goes_in_with_empty_cells_and_the_rest_keep_their_text() {
        let left = table().with_column_inserted(0, 10.0).unwrap();
        assert_eq!(left.columns, [10.0, 30.0, 30.0]);
        assert_eq!(left.cells, ["", "a1", "a2", "", "b1", "b2"]);
        let right = table().with_column_inserted(2, 10.0).unwrap();
        assert_eq!(right.cells, ["a1", "a2", "", "b1", "b2", ""]);
    }

    #[test]
    fn removing_takes_the_text_and_the_last_one_stays() {
        assert_eq!(table().with_row_removed(0).unwrap().cells, ["b1", "b2"]);
        assert_eq!(table().with_column_removed(0).unwrap().cells, ["a2", "b2"]);
        let one_row = table().with_row_removed(1).unwrap();
        assert!(one_row.with_row_removed(0).is_err());
        let one_column = table().with_column_removed(1).unwrap();
        assert!(one_column.with_column_removed(0).is_err());
        assert!(table().with_row_removed(2).is_err());
    }

    #[test]
    fn rows_and_columns_put_in_or_taken_out_carry_the_merged_blocks_with_them() {
        let merged = table().with_merged((0, 0), (1, 1)).unwrap();
        // A row put in across the block makes it taller, and below it leaves it.
        assert_eq!(merged.with_row_inserted(1, 5.0).unwrap().merges[0].rows, 3);
        assert_eq!(
            merged.with_column_inserted(2, 5.0).unwrap().merges[0].columns,
            2
        );
        let before = merged.with_row_inserted(0, 5.0).unwrap();
        assert_eq!((before.merges[0].row, before.merges[0].rows), (1, 2));
        // Taking out a row of a block shrinks it; one that leaves a single
        // cell is no block.
        assert_eq!(merged.with_row_removed(1).unwrap().merges[0].rows, 1);
        let wide = table().with_merged((0, 0), (0, 1)).unwrap();
        assert!(wide.with_column_removed(1).unwrap().merges.is_empty());
        assert_eq!(merged.with_column_removed(0).unwrap().merges[0].columns, 1);
    }
}
