//! The borders a table style gives its cells. Each cell style (data, title,
//! header) has six borders, in AutoCAD's order: top, inside horizontal,
//! bottom, left, inside vertical, right. They describe the rows of that
//! kind as a block: its top and bottom edges, the lines between its rows,
//! and its sides. A table keeps the borders of its style (`Table::borders`)
//! and works out from the row kinds how each line of its grid looks.

use crate::table_cell_style::{row_kind_of, RowKind};
use crate::{Color, Lineweight, Point, Table};

/// One border: whether it is drawn, and its lineweight and colour (none:
/// those of the table).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Border {
    pub visible: bool,
    pub weight: Option<Lineweight>,
    pub colour: Option<Color>,
}

impl Default for Border {
    fn default() -> Self {
        Self {
            visible: true,
            weight: None,
            colour: None,
        }
    }
}

/// Where each border is in a [`CellBorders`].
pub const TOP: usize = 0;
pub const INSIDE_H: usize = 1;
pub const BOTTOM: usize = 2;
pub const LEFT: usize = 3;
pub const INSIDE_V: usize = 4;
pub const RIGHT: usize = 5;

/// The six borders of one kind of row.
pub type CellBorders = [Border; 6];

/// The borders of a table, by kind of row (data, title, header).
#[derive(Clone, Debug, PartialEq)]
pub struct TableBorders {
    pub cells: [CellBorders; 3],
    pub title_suppressed: bool,
    pub header_suppressed: bool,
}

/// A piece of border to draw: a straight run of the grid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BorderStroke {
    pub start: Point,
    pub end: Point,
    /// None: the table's own colour.
    pub colour: Option<Color>,
    /// None: the table's own lineweight.
    pub weight: Option<Lineweight>,
}

impl TableBorders {
    /// The borders, or none when all of them are the plain default.
    pub fn new(cells: [CellBorders; 3], title: bool, header: bool) -> Option<Self> {
        cells
            .iter()
            .flatten()
            .any(|b| *b != Border::default())
            .then_some(Self {
                cells,
                title_suppressed: title,
                header_suppressed: header,
            })
    }

    fn kind(&self, row: usize) -> RowKind {
        row_kind_of(row, self.title_suppressed, self.header_suppressed)
    }

    /// The border of the horizontal grid line `line` (0 is the top edge of
    /// the table, `rows` the bottom). Between rows of one kind it is the
    /// kind's inside horizontal border; between kinds, the bottom border of
    /// the upper one unless that is plain, then the top of the lower.
    fn horizontal(&self, line: usize, rows: usize) -> Border {
        if line == 0 {
            return self.cells[self.kind(0).index()][TOP];
        }
        if line >= rows {
            return self.cells[self.kind(rows.saturating_sub(1)).index()][BOTTOM];
        }
        let (above, below) = (self.kind(line - 1), self.kind(line));
        if above == below {
            return self.cells[above.index()][INSIDE_H];
        }
        let own = self.cells[above.index()][BOTTOM];
        if own == Border::default() {
            self.cells[below.index()][TOP]
        } else {
            own
        }
    }

    /// The border of the vertical grid line `line` along row `row`.
    fn vertical(&self, line: usize, columns: usize, row: usize) -> Border {
        let cell = &self.cells[self.kind(row).index()];
        match line {
            0 => cell[LEFT],
            l if l >= columns => cell[RIGHT],
            _ => cell[INSIDE_V],
        }
    }
}

/// The runs of `0..n` along which `at` gives the same border: each is
/// `(from, to, border)`; places where it gives none break a run.
fn runs(n: usize, at: impl Fn(usize) -> Option<Border>) -> Vec<(usize, usize, Border)> {
    let mut out = Vec::new();
    let mut current: Option<(usize, Border)> = None;
    for i in 0..=n {
        let next = if i < n { at(i) } else { None };
        if current.map(|c| c.1) != next {
            if let Some((from, border)) = current {
                out.push((from, i, border));
            }
            current = next.map(|b| (i, b));
        }
    }
    out
}

impl Table {
    /// The visible borders of the grid, each run of one look as one stroke
    /// (nothing inside a merged block). Empty when the table has no borders
    /// of its own: then [`Self::picture`] draws the grid.
    pub fn border_strokes(&self) -> Vec<BorderStroke> {
        let Some(borders) = &self.borders else {
            return Vec::new();
        };
        let (xs, ys) = (
            crate::table_picture::edges(&self.columns),
            crate::table_picture::edges(&self.rows),
        );
        let (rows, columns) = (self.rows.len(), self.columns.len());
        let (above, left) = self.inner_edges();
        let mut out = Vec::new();
        let mut push = |a: (f64, f64), b: (f64, f64), border: Border| {
            out.push(BorderStroke {
                start: self.point_at(a.0, a.1),
                end: self.point_at(b.0, b.1),
                colour: border.colour,
                weight: border.weight,
            });
        };
        for (i, &y) in ys.iter().enumerate() {
            let border = borders.horizontal(i, rows);
            let shown = |c: usize| {
                let inside = above.get(i * columns + c).copied().unwrap_or(false);
                (border.visible && !inside).then_some(border)
            };
            for (from, to, b) in runs(columns, shown) {
                push((xs[from], y), (xs[to], y), b);
            }
        }
        for (j, &x) in xs.iter().enumerate() {
            let shown = |r: usize| {
                let inside = left.get(r * (columns + 1) + j).copied().unwrap_or(false);
                let border = borders.vertical(j, columns, r);
                (border.visible && !inside).then_some(border)
            };
            for (from, to, b) in runs(rows, shown) {
                push((x, ys[from]), (x, ys[to]), b);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{TableStyle, TextStyleId};

    const THICK: Border = Border {
        visible: true,
        weight: Some(Lineweight(70)),
        colour: None,
    };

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

    /// The reference style: heavy outer lines on data and header, plain
    /// inside lines.
    fn style() -> TableStyle {
        let mut s = TableStyle::standard();
        for kind in [RowKind::Data, RowKind::Header] {
            let b = &mut s.cells[kind.index()].borders;
            for edge in [TOP, BOTTOM, LEFT, RIGHT] {
                b[edge] = THICK;
            }
        }
        s
    }

    fn thick(strokes: &[BorderStroke]) -> usize {
        strokes.iter().filter(|s| s.weight.is_some()).count()
    }

    #[test]
    fn plain_borders_leave_the_grid_to_the_picture() {
        let t = TableStyle::standard().applied_to(&table(3));
        assert!(t.borders.is_none());
        assert!(t.border_strokes().is_empty());
        assert_eq!(t.plain_picture(), t.picture());
    }

    #[test]
    fn a_styled_table_draws_each_line_once_with_its_own_weight() {
        let t = style().applied_to(&table(3));
        let strokes = t.border_strokes();
        // Rows: title, header, data. Four horizontal lines; the two outer
        // sides each break where the title's plain run meets the heavy rest,
        // and the inside line is one plain stroke: 4 + 2 * 2 + 1.
        assert_eq!(strokes.len(), 9);
        // The title's top is plain; the line under it is the header's top,
        // the next the header's bottom, the last the data's bottom.
        let heavy_h = strokes
            .iter()
            .filter(|s| s.start.y == s.end.y && s.weight.is_some())
            .count();
        assert_eq!(heavy_h, 3);
        let sides = strokes
            .iter()
            .filter(|s| s.start.x == s.end.x && s.weight.is_some())
            .count();
        assert_eq!(sides, 2);
        assert!(thick(&strokes) >= 5);
    }

    #[test]
    fn a_border_that_is_not_visible_is_not_drawn() {
        let mut s = style();
        s.cells[RowKind::Data.index()].borders[INSIDE_V].visible = false;
        let t = s.applied_to(&table(4));
        // Rows 2 and 3 are data: the middle line has no stroke there.
        let verticals: Vec<_> = t
            .border_strokes()
            .into_iter()
            .filter(|s| s.start.x == s.end.x && s.start.x == 30.0)
            .collect();
        assert_eq!(verticals.len(), 1);
    }

    #[test]
    fn lines_inside_a_merged_block_are_not_drawn() {
        let t = style().applied_to(&table(4));
        let plain = t.border_strokes().len();
        let merged = t.with_merged((2, 0), (3, 1)).unwrap();
        assert!(merged.border_strokes().len() < plain);
    }
}
