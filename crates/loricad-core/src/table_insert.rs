//! The Insert Table dialog's fields.

use crate::table::{MAX_COLUMNS, MAX_ROWS};

/// What the Insert Table dialog holds, and hands back on OK.
#[derive(Clone, Debug, PartialEq)]
pub struct TableInsertDraft {
    /// The table style's name.
    pub style: String,
    /// The table fills a window the user drags, so its column width and row
    /// height come from the window and the two sizes below are not used.
    pub window: bool,
    pub columns: usize,
    pub column_width: f64,
    pub rows: usize,
    pub row_height: f64,
}

impl TableInsertDraft {
    /// Why the draft cannot be inserted, or `None` when it can.
    pub fn problem(&self) -> Option<String> {
        if !(1..=MAX_COLUMNS).contains(&self.columns) {
            return Some(key!("The number of columns is out of range.").to_owned());
        }
        if !(1..=MAX_ROWS).contains(&self.rows) {
            return Some(key!("The number of rows is out of range.").to_owned());
        }
        if !self.window && !(self.column_width.is_finite() && self.column_width > 0.0) {
            return Some(key!("The column width must be above zero.").to_owned());
        }
        if !self.window && !(self.row_height.is_finite() && self.row_height > 0.0) {
            return Some(key!("The row height must be above zero.").to_owned());
        }
        None
    }

    /// The column width and row height a window `width` by `height` gives.
    pub fn sizes_in(&self, width: f64, height: f64) -> (f64, f64) {
        (width / self.columns as f64, height / self.rows as f64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft() -> TableInsertDraft {
        TableInsertDraft {
            style: "Standard".to_owned(),
            window: false,
            columns: 5,
            column_width: 2.5,
            rows: 3,
            row_height: 1.0,
        }
    }

    #[test]
    fn a_whole_draft_has_no_problem() {
        assert_eq!(draft().problem(), None);
    }

    #[test]
    fn counts_and_sizes_are_checked() {
        let bad = |change: fn(&mut TableInsertDraft)| {
            let mut d = draft();
            change(&mut d);
            d.problem().is_some()
        };
        assert!(bad(|d| d.columns = 0));
        assert!(bad(|d| d.columns = MAX_COLUMNS + 1));
        assert!(bad(|d| d.rows = 0));
        assert!(bad(|d| d.rows = MAX_ROWS + 1));
        assert!(bad(|d| d.column_width = 0.0));
        assert!(bad(|d| d.row_height = f64::NAN));
    }

    #[test]
    fn a_window_ignores_the_typed_sizes_and_divides_itself() {
        let mut d = draft();
        d.window = true;
        d.column_width = 0.0;
        assert_eq!(d.problem(), None);
        assert_eq!(d.sizes_in(100.0, 30.0), (20.0, 10.0));
    }
}
