//! A table (AutoCAD's TABLE): a grid of rows and columns with a line of text
//! in each cell. It is one object, drawn as its grid lines and its text, and
//! picked, snapped to, moved, rotated and scaled as one.
//!
//! The first corner is the top left of the table; the columns run along the
//! table's own x direction and the rows downward from it, so a rotated table
//! turns about that corner. Not built: merged cells, cell styles, borders of
//! their own, a title or header row, formulas and data links, and several
//! lines of text in a cell.

use std::fmt;

use crate::block::{TextHorizontal, TextVertical};

use crate::{Bounds, Entity, Point, SingleLineText, TextStyleId};

pub const MAX_ROWS: usize = 10_000;
pub const MAX_COLUMNS: usize = 1_000;
pub const MAX_CELL_BYTES: usize = 4 * 1024;
pub const MAX_STYLE_BYTES: usize = 255;

#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    /// The top left corner.
    pub origin: Point,
    /// Radians counter-clockwise: the direction the columns run in.
    pub rotation: f64,
    /// The width of each column.
    pub columns: Vec<f64>,
    /// The height of each row, the first at the top.
    pub rows: Vec<f64>,
    /// The text of each cell, row by row: `rows.len() * columns.len()` of them.
    pub cells: Vec<String>,
    pub text_height: f64,
    pub text_style: TextStyleId,
    /// The name of the table style it was made in or last given. Its text
    /// style and height follow that style when it changes.
    pub style: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TableError {
    NotFinite,
    /// No rows or columns, or more than [`MAX_ROWS`] or [`MAX_COLUMNS`].
    BadShape,
    /// A width, height or text height that is not above zero.
    BadSize,
    /// The cells are not one for each row and column.
    BadCells,
    /// A cell's text is too long or has a line break.
    BadText,
    /// A style name that is too long or has a control character.
    BadStyle,
}

impl fmt::Display for TableError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFinite => write!(f, "a number is not finite"),
            Self::BadShape => write!(
                f,
                "a table needs 1 to {MAX_ROWS} rows and 1 to {MAX_COLUMNS} columns"
            ),
            Self::BadSize => write!(f, "a width or height is not above zero"),
            Self::BadCells => write!(f, "the cells are not one for each row and column"),
            Self::BadText => write!(f, "a cell's text is too long or has a line break"),
            Self::BadStyle => write!(f, "the style name is too long or has a control character"),
        }
    }
}

impl std::error::Error for TableError {}

impl Table {
    /// An empty table of `rows` by `columns` equal cells.
    pub fn new(
        origin: Point,
        rows: usize,
        columns: usize,
        row_height: f64,
        column_width: f64,
        text_height: f64,
        text_style: TextStyleId,
    ) -> Self {
        Self {
            origin,
            rotation: 0.0,
            columns: vec![column_width; columns],
            rows: vec![row_height; rows],
            cells: vec![String::new(); rows * columns],
            text_height,
            text_style,
            style: crate::document::table_styles::STANDARD.to_owned(),
        }
    }

    pub fn validate(&self) -> Result<(), TableError> {
        let finite = |v: &f64| v.is_finite();
        if !self.origin.x.is_finite()
            || !self.origin.y.is_finite()
            || !self.rotation.is_finite()
            || !self.text_height.is_finite()
            || !self.columns.iter().all(finite)
            || !self.rows.iter().all(finite)
        {
            return Err(TableError::NotFinite);
        }
        if self.rows.is_empty()
            || self.columns.is_empty()
            || self.rows.len() > MAX_ROWS
            || self.columns.len() > MAX_COLUMNS
        {
            return Err(TableError::BadShape);
        }
        if self.text_height <= 0.0
            || self.columns.iter().any(|w| *w <= 0.0)
            || self.rows.iter().any(|h| *h <= 0.0)
        {
            return Err(TableError::BadSize);
        }
        if self.cells.len() != self.rows.len() * self.columns.len() {
            return Err(TableError::BadCells);
        }
        if self
            .cells
            .iter()
            .any(|c| c.len() > MAX_CELL_BYTES || c.contains(['\0', '\r', '\n']))
        {
            return Err(TableError::BadText);
        }
        if self.style.len() > MAX_STYLE_BYTES || self.style.chars().any(char::is_control) {
            return Err(TableError::BadStyle);
        }
        Ok(())
    }

    pub fn width(&self) -> f64 {
        self.columns.iter().sum()
    }

    pub fn height(&self) -> f64 {
        self.rows.iter().sum()
    }

    /// The point `across` along the columns and `down` the rows from the
    /// first corner, turned with the table.
    pub fn point_at(&self, across: f64, down: f64) -> Point {
        let (s, c) = self.rotation.sin_cos();
        Point::new(
            self.origin.x + across * c + down * s,
            self.origin.y + across * s - down * c,
        )
    }

    /// The four corners: top left, top right, bottom right, bottom left.
    pub fn corners(&self) -> [Point; 4] {
        let (w, h) = (self.width(), self.height());
        [
            self.point_at(0.0, 0.0),
            self.point_at(w, 0.0),
            self.point_at(w, h),
            self.point_at(0.0, h),
        ]
    }

    /// Where the grid lines cross, row by row: `(rows + 1) * (columns + 1)`.
    pub fn grid_points(&self) -> Vec<Point> {
        let mut points = Vec::with_capacity((self.rows.len() + 1) * (self.columns.len() + 1));
        let mut down = 0.0;
        for row in 0..=self.rows.len() {
            let mut across = 0.0;
            for column in 0..=self.columns.len() {
                points.push(self.point_at(across, down));
                across += self.columns.get(column).copied().unwrap_or(0.0);
            }
            down += self.rows.get(row).copied().unwrap_or(0.0);
        }
        points
    }

    /// Everything the table draws: the grid lines and each cell's text.
    pub fn picture(&self) -> Vec<Entity> {
        self.picture_hiding(None)
    }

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

    /// [`Self::picture`] without the text of one cell: the one an editor is
    /// open on, which draws it itself.
    pub fn picture_hiding(&self, hidden: Option<(usize, usize)>) -> Vec<Entity> {
        let (w, h) = (self.width(), self.height());
        let mut pieces = Vec::new();
        let mut down = 0.0;
        for row in 0..=self.rows.len() {
            pieces.push(Entity::Line {
                start: self.point_at(0.0, down),
                end: self.point_at(w, down),
            });
            down += self.rows.get(row).copied().unwrap_or(0.0);
        }
        let mut across = 0.0;
        for column in 0..=self.columns.len() {
            pieces.push(Entity::Line {
                start: self.point_at(across, 0.0),
                end: self.point_at(across, h),
            });
            across += self.columns.get(column).copied().unwrap_or(0.0);
        }
        let mut top = 0.0;
        for (r, height) in self.rows.iter().enumerate() {
            let mut left = 0.0;
            for (c, width) in self.columns.iter().enumerate() {
                let text = &self.cells[r * self.columns.len() + c];
                if !text.is_empty() && hidden != Some((r, c)) {
                    // As multiline text, the form every drawing path knows how
                    // to draw, pick and plot.
                    let t = self.text_in(text, left, top, *width, *height);
                    pieces.push(Entity::MText(Box::new(t.projection())));
                }
                left += width;
            }
            top += height;
        }
        pieces
    }

    /// The box round the grid and the text.
    pub fn bounds_of(&self, picture: &[Entity]) -> Bounds {
        picture
            .iter()
            .map(Entity::bounds)
            .reduce(Bounds::union)
            .unwrap_or_else(|| Bounds::from_points(self.origin, self.origin))
    }

    /// Where an object snap can land: every point the grid lines cross.
    pub fn snap_points(&self) -> Vec<Point> {
        self.grid_points()
    }

    fn map(&self, f: impl Fn(Point) -> Point) -> Table {
        Table {
            origin: f(self.origin),
            ..self.clone()
        }
    }

    pub fn translated(&self, dx: f64, dy: f64) -> Table {
        self.map(|p| p.translated(dx, dy))
    }

    pub fn rotated(&self, center: Point, angle: f64) -> Table {
        Table {
            rotation: self.rotation + angle,
            ..self.map(|p| p.rotated(center, angle))
        }
    }

    /// Enlarged by `factor` about `base`: the corner, every width and
    /// height, and the text.
    pub fn scaled(&self, base: Point, factor: f64) -> Table {
        Table {
            columns: self.columns.iter().map(|w| w * factor).collect(),
            rows: self.rows.iter().map(|h| h * factor).collect(),
            text_height: self.text_height * factor,
            ..self.map(|p| p.scaled(base, factor))
        }
    }

    /// The first corner mirrored; the rest is left as it is, because a mirror
    /// command refuses a table (`mirror_refusal`) and never gets here.
    pub fn mirrored(&self, a: Point, b: Point) -> Table {
        self.map(|p| p.mirrored(a, b))
    }

    /// Why this table cannot be mirrored: its text would read backwards.
    pub fn mirror_refusal(&self) -> Option<&'static str> {
        Some(crate::key!("a table cannot be mirrored yet"))
    }

    /// The table moved by `(dx, dy)` when its first corner is inside the
    /// stretch window; `None` when it is not.
    pub fn stretched(&self, inside: &impl Fn(Point) -> bool, dx: f64, dy: f64) -> Option<Table> {
        inside(self.origin).then(|| self.translated(dx, dy))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> Table {
        let mut t = Table::new(Point::new(10.0, 20.0), 2, 3, 8.0, 30.0, 2.5, TextStyleId(0));
        t.cells[0] = "Mark".into();
        t.cells[4] = "B".into();
        t
    }

    #[test]
    fn a_new_table_is_valid_and_its_cells_are_one_each() {
        let t = table();
        assert_eq!(t.validate(), Ok(()));
        assert_eq!((t.width(), t.height()), (90.0, 16.0));
        assert_eq!(t.cells.len(), 6);
    }

    #[test]
    fn a_bad_table_is_refused() {
        let mut t = table();
        t.cells.pop();
        assert_eq!(t.validate(), Err(TableError::BadCells));
        let mut t = table();
        t.columns[1] = 0.0;
        assert_eq!(t.validate(), Err(TableError::BadSize));
        let mut t = table();
        t.rows.clear();
        t.cells.clear();
        assert_eq!(t.validate(), Err(TableError::BadShape));
        let mut t = table();
        t.cells[2] = "two\nlines".into();
        assert_eq!(t.validate(), Err(TableError::BadText));
        let mut t = table();
        t.origin = Point::new(f64::NAN, 0.0);
        assert_eq!(t.validate(), Err(TableError::NotFinite));
    }

    #[test]
    fn the_grid_hangs_down_and_right_from_the_first_corner() {
        let t = table();
        let [tl, tr, br, bl] = t.corners();
        assert_eq!(tl, Point::new(10.0, 20.0));
        assert_eq!(tr, Point::new(100.0, 20.0));
        assert_eq!(br, Point::new(100.0, 4.0));
        assert_eq!(bl, Point::new(10.0, 4.0));
        assert_eq!(t.grid_points().len(), 12);
    }

    #[test]
    fn the_picture_is_the_grid_lines_and_the_text_of_filled_cells() {
        let p = table().picture();
        let lines = p
            .iter()
            .filter(|e| matches!(e, Entity::Line { .. }))
            .count();
        let texts = p.iter().filter(|e| matches!(e, Entity::MText(_))).count();
        assert_eq!((lines, texts), (3 + 4, 2));
    }

    #[test]
    fn rotating_turns_the_table_about_the_centre_and_scaling_grows_everything() {
        let t = table();
        let r = t.rotated(t.origin, std::f64::consts::FRAC_PI_2);
        assert_eq!(r.origin, t.origin);
        let [_, tr, _, _] = r.corners();
        assert!((tr.x - 10.0).abs() < 1e-9 && (tr.y - 110.0).abs() < 1e-9);
        let s = t.scaled(Point::new(0.0, 0.0), 2.0);
        assert_eq!(s.origin, Point::new(20.0, 40.0));
        assert_eq!((s.width(), s.height(), s.text_height), (180.0, 32.0, 5.0));
        assert_eq!(s.validate(), Ok(()));
    }

    #[test]
    fn a_table_cannot_be_mirrored() {
        assert!(table().mirror_refusal().is_some());
    }
}
