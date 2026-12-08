//! Where the text of a table cell sits in it: AutoCAD's nine cell alignments
//! (DXF group 170, 1 to 9: top, middle, bottom by left, centre, right).

use crate::block::{TextHorizontal, TextVertical};
use crate::table::Table;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CellAlign {
    TopLeft,
    TopCenter,
    TopRight,
    /// What a table's cells had before they had an alignment.
    #[default]
    MiddleLeft,
    MiddleCenter,
    MiddleRight,
    BottomLeft,
    BottomCenter,
    BottomRight,
}

impl CellAlign {
    const ALL: [CellAlign; 9] = [
        Self::TopLeft,
        Self::TopCenter,
        Self::TopRight,
        Self::MiddleLeft,
        Self::MiddleCenter,
        Self::MiddleRight,
        Self::BottomLeft,
        Self::BottomCenter,
        Self::BottomRight,
    ];

    /// The alignment AutoCAD's group 170 (1 to 9) names.
    pub fn from_code(code: i64) -> Option<Self> {
        usize::try_from(code - 1)
            .ok()
            .and_then(|i| Self::ALL.get(i).copied())
    }

    /// Group 170's number for it, 1 to 9.
    pub fn code(self) -> u8 {
        Self::ALL
            .iter()
            .position(|a| *a == self)
            .map_or(4, |i| i as u8 + 1)
    }

    pub(crate) fn horizontal(self) -> TextHorizontal {
        match self.code() % 3 {
            1 => TextHorizontal::Left,
            2 => TextHorizontal::Center,
            _ => TextHorizontal::Right,
        }
    }

    pub(crate) fn vertical(self) -> TextVertical {
        match (self.code() - 1) / 3 {
            0 => TextVertical::Top,
            1 => TextVertical::Middle,
            _ => TextVertical::Bottom,
        }
    }
}

impl Table {
    /// How the text of cell (`row`, `column`) is placed; a table with no
    /// alignments of its own places every cell at the middle left.
    pub fn align_of(&self, row: usize, column: usize) -> CellAlign {
        if column >= self.columns.len() {
            return CellAlign::default();
        }
        self.aligns
            .get(row * self.columns.len() + column)
            .copied()
            .unwrap_or_default()
    }

    /// The table with cell (`row`, `column`) aligned as `align`.
    pub fn with_align(&self, row: usize, column: usize, align: CellAlign) -> Option<Table> {
        if row >= self.rows.len() || column >= self.columns.len() {
            return None;
        }
        let mut out = self.clone();
        if out.aligns.is_empty() {
            out.aligns = vec![CellAlign::default(); out.cells.len()];
        }
        out.aligns[row * self.columns.len() + column] = align;
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Point, TextStyleId};

    fn table() -> Table {
        Table::new(
            Point::new(0.0, 0.0),
            2,
            2,
            10.0,
            30.0,
            2.5,
            TextStyleId::STANDARD,
        )
    }

    #[test]
    fn the_nine_codes_round_trip_and_nothing_else_is_one() {
        for code in 1..=9 {
            assert_eq!(CellAlign::from_code(code).unwrap().code() as i64, code);
        }
        assert_eq!(CellAlign::from_code(0), None);
        assert_eq!(CellAlign::from_code(10), None);
        assert_eq!(CellAlign::from_code(-3), None);
    }

    #[test]
    fn a_code_is_its_row_then_its_column() {
        let a = CellAlign::from_code(8).unwrap();
        assert_eq!(a, CellAlign::BottomCenter);
        assert_eq!(a.horizontal(), TextHorizontal::Center);
        assert_eq!(a.vertical(), TextVertical::Bottom);
        let a = CellAlign::from_code(3).unwrap();
        assert_eq!(
            (a.horizontal(), a.vertical()),
            (TextHorizontal::Right, TextVertical::Top)
        );
    }

    #[test]
    fn a_table_starts_at_the_middle_left_and_one_cell_can_change() {
        let t = table();
        assert_eq!(t.align_of(1, 1), CellAlign::MiddleLeft);
        let t = t.with_align(1, 0, CellAlign::TopRight).unwrap();
        assert_eq!(t.align_of(1, 0), CellAlign::TopRight);
        assert_eq!(t.align_of(0, 0), CellAlign::MiddleLeft);
        assert!(t.validate().is_ok());
        assert_eq!(t.with_align(2, 0, CellAlign::TopLeft), None);
    }
}
