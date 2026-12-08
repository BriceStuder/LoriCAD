//! The cell styles of a table style (AutoCAD's data, title and header cell
//! styles) and the fills they give a table's cells. A table style says which
//! cell style a row has by its place: the first row is the title and the
//! second the header unless the style suppresses them, and every other row
//! is data. A table keeps the fill each cell came to (`Table::fills`), so it
//! can be drawn and plotted without its style.

use crate::document::table_styles::TableStyle;
use crate::table_border::{CellBorders, TableBorders};
use crate::{Color, Point, Table};

/// Which cell style a row has. The order is the one AutoCAD writes a
/// style's cell styles in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowKind {
    Data,
    Title,
    Header,
}

impl RowKind {
    pub const ALL: [RowKind; 3] = [RowKind::Data, RowKind::Title, RowKind::Header];

    pub fn index(self) -> usize {
        match self {
            RowKind::Data => 0,
            RowKind::Title => 1,
            RowKind::Header => 2,
        }
    }
}

/// What a cell style gives its cells: a fill and borders.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CellStyle {
    /// The background colour; none leaves the cell unfilled.
    pub fill: Option<Color>,
    /// The six borders of the rows of this kind (see `table_border`).
    pub borders: CellBorders,
}

/// The kind of row `row` is, given whether the style suppresses its title
/// and header rows.
pub fn row_kind_of(row: usize, title_suppressed: bool, header_suppressed: bool) -> RowKind {
    match (row, !title_suppressed, !header_suppressed) {
        (0, true, _) => RowKind::Title,
        (0, false, true) | (1, true, true) => RowKind::Header,
        _ => RowKind::Data,
    }
}

impl TableStyle {
    pub fn cell_style(&self, kind: RowKind) -> &CellStyle {
        &self.cells[kind.index()]
    }

    /// The cell style of row `row`.
    pub fn row_kind(&self, row: usize) -> RowKind {
        row_kind_of(row, self.title_suppressed, self.header_suppressed)
    }

    /// The fill of each cell of `table`, row by row, or none at all when no
    /// cell has one.
    pub fn fills_for(&self, table: &Table) -> Vec<Option<Color>> {
        let columns = table.columns.len();
        let fills: Vec<Option<Color>> = (0..table.cells.len())
            .map(|at| self.cell_style(self.row_kind(at / columns.max(1))).fill)
            .collect();
        if fills.iter().all(Option::is_none) {
            Vec::new()
        } else {
            fills
        }
    }
}

impl TableStyle {
    /// The borders the style gives a table, or none when every border is the
    /// plain default (the table then draws its grid as one stroke).
    pub fn borders_for(&self) -> Option<TableBorders> {
        let cells = self.cells.map(|c| c.borders);
        TableBorders::new(cells, self.title_suppressed, self.header_suppressed)
    }
}

impl Table {
    /// The fill of cell (`row`, `column`), if it has one.
    pub fn fill_of(&self, row: usize, column: usize) -> Option<Color> {
        if column >= self.columns.len() {
            return None;
        }
        self.fills
            .get(row * self.columns.len() + column)
            .copied()
            .flatten()
    }

    /// What the table fills: the four corners (top left, top right, bottom
    /// right, bottom left) of each filled cell, a merged block as one, with
    /// its colour. A merged block has the fill of its top left cell.
    pub fn fill_quads(&self) -> Vec<([Point; 4], Color)> {
        let mut out = Vec::new();
        if self.fills.is_empty() {
            return out;
        }
        for row in 0..self.rows.len() {
            for column in 0..self.columns.len() {
                if self.anchor_of(row, column) != (row, column) {
                    continue;
                }
                let Some(colour) = self.fill_of(row, column) else {
                    continue;
                };
                let (left, top, width, height) = self.extent_of(row, column);
                out.push((
                    [
                        self.point_at(left, top),
                        self.point_at(left + width, top),
                        self.point_at(left + width, top + height),
                        self.point_at(left, top + height),
                    ],
                    colour,
                ));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TextStyleId;

    const RED: Color = Color::Rgb(255, 0, 0);
    const BLUE: Color = Color::Rgb(0, 0, 255);

    /// Data blue, header red, no title fill: the style of a reference table.
    fn style() -> TableStyle {
        let mut s = TableStyle::standard();
        s.cells[RowKind::Data.index()].fill = Some(BLUE);
        s.cells[RowKind::Header.index()].fill = Some(RED);
        s
    }

    fn table(rows: usize) -> Table {
        Table::new(
            Point::new(0.0, 0.0),
            rows,
            2,
            10.0,
            30.0,
            2.5,
            TextStyleId::STANDARD,
        )
    }

    #[test]
    fn the_first_row_is_the_title_the_second_the_header_and_the_rest_data() {
        let s = TableStyle::standard();
        let kinds: Vec<_> = (0..4).map(|r| s.row_kind(r)).collect();
        assert_eq!(
            kinds,
            [
                RowKind::Title,
                RowKind::Header,
                RowKind::Data,
                RowKind::Data
            ]
        );
        let mut no_title = s.clone();
        no_title.title_suppressed = true;
        assert_eq!(no_title.row_kind(0), RowKind::Header);
        assert_eq!(no_title.row_kind(1), RowKind::Data);
        let mut neither = no_title;
        neither.header_suppressed = true;
        assert_eq!(neither.row_kind(0), RowKind::Data);
    }

    #[test]
    fn a_style_gives_each_cell_the_fill_of_its_rows_kind() {
        let t = style().applied_to(&table(3));
        assert_eq!(t.fill_of(0, 0), None);
        assert_eq!(t.fill_of(1, 1), Some(RED));
        assert_eq!(t.fill_of(2, 0), Some(BLUE));
        assert!(t.validate().is_ok());
    }

    #[test]
    fn a_style_with_no_fills_leaves_a_table_with_none_stored() {
        assert!(TableStyle::standard()
            .applied_to(&table(3))
            .fills
            .is_empty());
    }

    #[test]
    fn a_filled_cell_is_a_quad_a_merged_block_one_quad_and_none_for_an_unfilled_cell() {
        let t = style().applied_to(&table(3));
        // Header row (two cells) and data row (two cells).
        assert_eq!(t.fill_quads().len(), 4);
        let (corners, colour) = &t.fill_quads()[0];
        assert_eq!(*colour, RED);
        assert_eq!((corners[0].x, corners[0].y), (0.0, -10.0));
        assert_eq!((corners[2].x, corners[2].y), (30.0, -20.0));
        let merged = t.with_merged((1, 0), (1, 1)).unwrap();
        let quads = merged.fill_quads();
        assert_eq!(quads.len(), 3);
        assert_eq!(quads[0].0[2].x, 60.0);
    }
}
