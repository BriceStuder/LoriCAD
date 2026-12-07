//! A table's grips and the editing of its cells: the pieces of [`Table`]
//! that change one column, one row or one cell.

use crate::grip::{Grip, GripKind};
use crate::table::{Table, TableError, MAX_CELL_BYTES};
use crate::{Point, SingleLineText};

/// A column or row dragged this far shrinks to this fraction of its size
/// and no further, so a drag through the line cannot turn it inside out.
const LEAST: f64 = 0.1;

impl Table {
    /// The first corner moves the whole table; the opposite corner resizes it,
    /// every column and row growing or shrinking in step; then one grip on the
    /// top edge at the right of each column, and one on the left edge at the
    /// bottom of each row, which change that column or row alone.
    pub fn grips(&self) -> Vec<Grip> {
        let [first, _, far, _] = self.corners();
        let mut grips = vec![
            Grip {
                at: first,
                kind: GripKind::Move,
            },
            Grip {
                at: far,
                kind: GripKind::Stretch,
            },
        ];
        let mut across = 0.0;
        for w in &self.columns {
            across += w;
            grips.push(Grip {
                at: self.point_at(across, 0.0),
                kind: GripKind::Stretch,
            });
        }
        let mut down = 0.0;
        for h in &self.rows {
            down += h;
            grips.push(Grip {
                at: self.point_at(0.0, down),
                kind: GripKind::Stretch,
            });
        }
        grips
    }

    /// `at` along the columns and down the rows from the first corner.
    fn local(&self, at: Point) -> (f64, f64) {
        let (dx, dy) = (at.x - self.origin.x, at.y - self.origin.y);
        let (s, c) = self.rotation.sin_cos();
        (dx * c + dy * s, dx * s - dy * c)
    }

    /// The table with grip `index` dragged to `to`.
    pub fn with_grip_moved(&self, index: usize, to: Point) -> Option<Table> {
        if !to.x.is_finite() || !to.y.is_finite() {
            return None;
        }
        let (across, down) = self.local(to);
        let (columns, rows) = (self.columns.len(), self.rows.len());
        match index {
            0 => Some(self.translated(to.x - self.origin.x, to.y - self.origin.y)),
            1 => {
                let fx = (across / self.width()).max(LEAST);
                let fy = (down / self.height()).max(LEAST);
                Some(Table {
                    columns: self.columns.iter().map(|v| v * fx).collect(),
                    rows: self.rows.iter().map(|v| v * fy).collect(),
                    ..self.clone()
                })
            }
            i if i < 2 + columns => {
                let c = i - 2;
                let before: f64 = self.columns[..c].iter().sum();
                let mut out = self.clone();
                out.columns[c] = (across - before).max(self.columns[c] * LEAST);
                Some(out)
            }
            i if i < 2 + columns + rows => {
                let r = i - 2 - columns;
                let before: f64 = self.rows[..r].iter().sum();
                let mut out = self.clone();
                out.rows[r] = (down - before).max(self.rows[r] * LEAST);
                Some(out)
            }
            _ => None,
        }
    }

    /// The row and column of the cell `at` is in, or of the nearest one when
    /// it is within a text height of the table; `None` further out.
    pub fn cell_at(&self, at: Point) -> Option<(usize, usize)> {
        self.locate(at, self.text_height)
    }

    /// The row and column of the cell `at` is in, edges included; `None`
    /// outside the table.
    pub fn cell_containing(&self, at: Point) -> Option<(usize, usize)> {
        self.locate(at, 1e-9)
    }

    fn locate(&self, at: Point, slack: f64) -> Option<(usize, usize)> {
        let (across, down) = self.local(at);
        if across < -slack
            || down < -slack
            || across > self.width() + slack
            || down > self.height() + slack
        {
            return None;
        }
        let index = |sizes: &[f64], at: f64| {
            let mut edge = 0.0;
            for (i, size) in sizes.iter().enumerate() {
                edge += size;
                if at < edge {
                    return i;
                }
            }
            sizes.len() - 1
        };
        Some((index(&self.rows, down), index(&self.columns, across)))
    }

    /// The text of a cell.
    pub fn cell(&self, row: usize, column: usize) -> Option<&str> {
        (column < self.columns.len())
            .then(|| self.cells.get(row * self.columns.len() + column))
            .flatten()
            .map(String::as_str)
    }

    /// The text of cell (`row`, `column`) as the table draws it, empty or
    /// not: what an editor opens on, in the cell's own place.
    pub fn cell_text(&self, row: usize, column: usize) -> Option<SingleLineText> {
        let text = self.cell(row, column)?;
        let left: f64 = self.columns[..column].iter().sum();
        let top: f64 = self.rows[..row].iter().sum();
        Some(self.text_in(text, left, top, self.columns[column], self.rows[row]))
    }

    /// The table with a cell's text changed; refused when the cell is not
    /// there or the text is too long or has a line break.
    pub fn with_cell(&self, row: usize, column: usize, text: &str) -> Result<Table, TableError> {
        if row >= self.rows.len() || column >= self.columns.len() {
            return Err(TableError::BadCells);
        }
        if text.len() > MAX_CELL_BYTES || text.contains(['\0', '\r', '\n']) {
            return Err(TableError::BadText);
        }
        let mut out = self.clone();
        out.cells[row * self.columns.len() + column] = text.to_owned();
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Entity, TextStyleId};

    fn table() -> Table {
        Table::new(Point::new(10.0, 20.0), 2, 3, 8.0, 30.0, 2.5, TextStyleId(0))
    }

    #[test]
    fn a_cells_text_is_where_the_table_draws_it_and_can_be_left_out() {
        let mut t = table();
        t.cells[4] = "Door".to_owned();
        let drawn = t.picture();
        let without = t.picture_hiding(Some((1, 1)));
        assert_eq!(drawn.len(), without.len() + 1);
        // The empty cell has a place to type too, the same line as the others.
        let empty = t.cell_text(0, 0).unwrap();
        let door = t.cell_text(1, 1).unwrap();
        assert_eq!(door.contents, "Door");
        assert_eq!(empty.placement.position.x, 1.25 + 10.0);
        assert_eq!(door.placement.position.x, 1.25 + 40.0);
        assert!(drawn
            .iter()
            .any(|e| matches!(e, Entity::MText(m) if m.insertion == door.projection().insertion)));
        assert!(t.cell_text(2, 0).is_none());
    }

    #[test]
    fn the_far_grip_resizes_in_step_and_the_first_moves_the_table() {
        let t = table();
        let grown = t.with_grip_moved(1, Point::new(190.0, -12.0)).unwrap();
        assert_eq!((grown.width(), grown.height()), (180.0, 32.0));
        assert_eq!(grown.columns[0], 60.0);
        let kept = t.with_grip_moved(1, Point::new(0.0, 100.0)).unwrap();
        assert!(
            kept.width() > 0.0 && kept.height() > 0.0,
            "never inside out"
        );
        let moved = t.with_grip_moved(0, Point::new(0.0, 0.0)).unwrap();
        assert_eq!(moved.origin, Point::new(0.0, 0.0));
        assert_eq!(moved.columns, t.columns);
        assert!(t.with_grip_moved(7, Point::default()).is_none());
    }

    #[test]
    fn there_is_a_grip_for_each_column_and_row() {
        assert_eq!(table().grips().len(), 2 + 3 + 2);
    }

    #[test]
    fn a_column_grip_changes_its_column_alone() {
        let t = table();
        // The first column's grip, dragged to 50 along from the corner.
        let out = t.with_grip_moved(2, Point::new(60.0, 20.0)).unwrap();
        assert_eq!(out.columns, vec![50.0, 30.0, 30.0]);
        assert_eq!(out.rows, t.rows);
        let tiny = t.with_grip_moved(3, Point::new(0.0, 20.0)).unwrap();
        assert_eq!(tiny.columns[1], 3.0);
    }

    #[test]
    fn a_row_grip_changes_its_row_alone() {
        let t = table();
        let out = t.with_grip_moved(5, Point::new(10.0, 0.0)).unwrap();
        assert_eq!(out.rows, vec![20.0, 8.0]);
        assert_eq!(out.columns, t.columns);
    }

    #[test]
    fn a_point_is_in_the_cell_under_it() {
        let t = table();
        assert_eq!(t.cell_at(Point::new(15.0, 18.0)), Some((0, 0)));
        assert_eq!(t.cell_at(Point::new(75.0, 6.0)), Some((1, 2)));
        assert_eq!(t.cell_at(Point::new(500.0, 6.0)), None);
        let mut turned = t.clone();
        turned.rotation = std::f64::consts::FRAC_PI_2;
        // Turned a quarter, the columns run up the drawing.
        assert_eq!(
            turned.cell_at(Point::new(10.0 + 4.0, 20.0 + 40.0)),
            Some((0, 1))
        );
    }

    #[test]
    fn a_cell_is_changed_or_refused() {
        let t = table();
        assert_eq!(t.with_cell(1, 2, "Ok").unwrap().cell(1, 2), Some("Ok"));
        assert_eq!(t.with_cell(2, 0, "x"), Err(TableError::BadCells));
        assert_eq!(t.with_cell(0, 0, "a\nb"), Err(TableError::BadText));
        assert_eq!(t.cell(0, 3), None);
    }
}
