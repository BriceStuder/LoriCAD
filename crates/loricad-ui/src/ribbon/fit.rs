//! Keeps a ribbon declaration to what the panel can show.
//!
//! A panel is exactly as tall as a large button: three small rows. A column
//! that asks for a fourth row would make that panel, and so the whole ribbon,
//! taller. A declaration may come from code or, later, from a user's own
//! layout, so [`Ribbon::fitted`] is the one gate every ribbon goes through
//! before it is drawn: what does not fit in a column goes to the panel's
//! flyout (nothing the user placed is lost), and [`Ribbon::problems`] says,
//! in words, what [`Ribbon::fitted`] would change.
//!
//! The drawing code also stops at [`MAX_ROWS`] (`take`), so an unfitted
//! ribbon cannot grow the ribbon either; it only loses the extra items from
//! view.

use super::{Cell, Column, Item, Panel, Ribbon, Tab};

/// Rows a column of small controls can hold: a panel's height is three.
pub const MAX_ROWS: usize = 3;
/// Controls in one row of a [`Column::Rows`]; more would make the panel wider
/// than a window has room for.
pub const MAX_CELLS: usize = 5;

impl Panel {
    /// This panel with no column over [`MAX_ROWS`] rows; the items that did
    /// not fit are added to `extra` (once each), and empty columns go.
    pub fn fitted(mut self) -> Panel {
        let mut spill: Vec<Item> = Vec::new();
        let mut columns = Vec::with_capacity(self.columns.len());
        for column in std::mem::take(&mut self.columns) {
            match column {
                Column::Stack(mut items) => {
                    if items.len() > MAX_ROWS {
                        spill.extend(items.split_off(MAX_ROWS));
                    }
                    if items.is_empty() {
                        continue;
                    }
                    columns.push(Column::Stack(items));
                }
                Column::Rows(mut rows) => {
                    if rows.len() > MAX_ROWS {
                        for row in rows.split_off(MAX_ROWS) {
                            spill.extend(row.iter().flat_map(cell_items));
                        }
                    }
                    for row in rows.iter_mut() {
                        if row.len() > MAX_CELLS {
                            spill.extend(row.split_off(MAX_CELLS).iter().flat_map(cell_items));
                        }
                    }
                    rows.retain(|row| !row.is_empty());
                    if rows.is_empty() {
                        continue;
                    }
                    columns.push(Column::Rows(rows));
                }
                other => columns.push(other),
            }
        }
        tidy(&mut columns, |c| matches!(c, Column::Separator));
        for column in &mut columns {
            if let Column::Rows(rows) = column {
                rows.iter_mut()
                    .for_each(|row| tidy(row, |c| matches!(c, Cell::Separator)));
                rows.retain(|row| !row.is_empty());
            }
        }
        columns.retain(|c| !matches!(c, Column::Rows(rows) if rows.is_empty()));
        self.columns = columns;
        for item in spill {
            if !self.extra.iter().any(|e| e.command == item.command) {
                self.extra.push(item);
            }
        }
        self
    }

    /// What [`Panel::fitted`] would change, one line each.
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        if !tidy_already(&self.columns, |c| matches!(c, Column::Separator)) {
            out.push(format!(
                "panel {:?}: a separator at an end or next to another",
                self.title
            ));
        }
        for (i, column) in self.columns.iter().enumerate() {
            let (rows, empty) = match column {
                Column::Stack(items) => (items.len(), items.is_empty()),
                Column::Rows(rows) => (rows.len(), rows.iter().all(Vec::is_empty)),
                _ => continue,
            };
            if rows > MAX_ROWS {
                out.push(format!(
                    "panel {:?}, column {i}: {rows} rows, at most {MAX_ROWS}",
                    self.title
                ));
            }
            if empty {
                out.push(format!("panel {:?}, column {i}: empty", self.title));
            }
            if let Column::Rows(rows) = column {
                if rows
                    .iter()
                    .any(|r| !tidy_already(r, |c| matches!(c, Cell::Separator)))
                {
                    out.push(format!(
                        "panel {:?}, column {i}: a separator at an end of a row or next to another",
                        self.title
                    ));
                }
                if rows.iter().any(|row| row.len() > MAX_CELLS) {
                    out.push(format!(
                        "panel {:?}, column {i}: a row has more than {MAX_CELLS} controls",
                        self.title
                    ));
                }
            }
        }
        out
    }
}

/// Take out the separators of `list` at its ends and next to another.
fn tidy<T>(list: &mut Vec<T>, is_separator: impl Fn(&T) -> bool) {
    let mut after_separator = true;
    list.retain(|x| {
        let this = is_separator(x);
        let drop = this && after_separator;
        if !drop {
            after_separator = this;
        }
        !drop
    });
    while list.last().is_some_and(&is_separator) {
        list.pop();
    }
}

/// Whether [`tidy`] would leave `list` as it is.
fn tidy_already<T>(list: &[T], is_separator: impl Fn(&T) -> bool) -> bool {
    let mut after_separator = true;
    for x in list {
        let this = is_separator(x);
        if this && after_separator {
            return false;
        }
        after_separator = this;
    }
    list.last().is_none_or(|x| !is_separator(x))
}

/// The items a cell holds (none for a slot or a separator, which have no command).
fn cell_items(cell: &Cell) -> Vec<Item> {
    match cell {
        Cell::Button(item) | Cell::Icon(item) => vec![*item],
        Cell::Split(s) | Cell::IconSplit(s) => s.items.clone(),
        Cell::Slot { .. } | Cell::Separator => Vec::new(),
    }
}

impl Tab {
    pub fn fitted(mut self) -> Tab {
        self.panels = self.panels.into_iter().map(Panel::fitted).collect();
        self.panels.retain(|p| !p.columns.is_empty());
        self
    }

    pub fn problems(&self) -> Vec<String> {
        let mut out: Vec<String> = self.panels.iter().flat_map(Panel::problems).collect();
        for panel in &self.panels {
            let stretches = panel
                .columns
                .iter()
                .filter(|c| matches!(c, Column::Stretch { .. }))
                .count();
            if stretches > 1 {
                out.push(format!(
                    "panel {:?}: {stretches} stretch columns",
                    panel.title
                ));
            }
        }
        out.iter()
            .map(|p| format!("tab {:?}, {p}", self.title))
            .collect()
    }
}

impl Ribbon {
    /// Every panel fitted (see [`Panel::fitted`]).
    pub fn fitted(mut self) -> Ribbon {
        self.tabs = self.tabs.into_iter().map(Tab::fitted).collect();
        self.tabs.retain(|t| t.contextual || !t.panels.is_empty());
        self
    }

    /// What [`Ribbon::fitted`] would change; empty for a ribbon that fits.
    pub fn problems(&self) -> Vec<String> {
        self.tabs.iter().flat_map(Tab::problems).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(command: &'static str) -> Item {
        Item::new(command, command, '\u{e000}')
    }

    fn stack(n: usize) -> Column {
        const IDS: [&str; 5] = ["a", "b", "c", "d", "e"];
        Column::Stack(IDS[..n].iter().map(|id| item(id)).collect())
    }

    fn panel(columns: Vec<Column>) -> Panel {
        Panel {
            title: "P",
            columns,
            ..Default::default()
        }
    }

    #[test]
    fn a_fourth_row_goes_to_the_flyout() {
        let p = panel(vec![stack(5)]);
        assert_eq!(p.problems().len(), 1);
        let p = p.fitted();
        assert!(p.problems().is_empty());
        let Column::Stack(items) = &p.columns[0] else {
            panic!("a stack")
        };
        assert_eq!(items.len(), MAX_ROWS);
        let spilled: Vec<_> = p.extra.iter().map(|i| i.command).collect();
        assert_eq!(spilled, ["d", "e"]);
    }

    #[test]
    fn extra_rows_spill_their_buttons_once() {
        let row = |c| vec![Cell::Button(item(c))];
        let p = panel(vec![Column::Rows(vec![
            row("a"),
            row("b"),
            row("c"),
            row("d"),
            row("d"),
        ])])
        .fitted();
        let Column::Rows(rows) = &p.columns[0] else {
            panic!("rows")
        };
        assert_eq!(rows.len(), MAX_ROWS);
        assert_eq!(p.extra.len(), 1);
    }

    #[test]
    fn a_ribbon_that_fits_is_left_alone() {
        let p = panel(vec![stack(3), Column::Large(item("x"))]);
        assert!(p.problems().is_empty());
        let q = p.clone().fitted();
        assert_eq!(q.columns.len(), 2);
        assert!(q.extra.is_empty());
    }

    #[test]
    fn a_long_row_spills_its_last_controls() {
        let cells = |ids: &[&'static str]| -> Vec<Cell> {
            ids.iter().map(|id| Cell::Button(item(id))).collect()
        };
        let p = panel(vec![Column::Rows(vec![cells(&[
            "a", "b", "c", "d", "e", "f", "g",
        ])])]);
        assert_eq!(p.problems().len(), 1);
        let p = p.fitted();
        assert!(p.problems().is_empty());
        let spilled: Vec<_> = p.extra.iter().map(|i| i.command).collect();
        assert_eq!(spilled, ["f", "g"]);
    }

    #[test]
    fn stray_separators_are_taken_out() {
        let sep = Cell::Separator;
        let b = |id| Cell::Button(item(id));
        let p = panel(vec![
            Column::Separator,
            Column::Large(item("x")),
            Column::Separator,
            Column::Separator,
            Column::Rows(vec![vec![
                sep.clone(),
                b("a"),
                sep.clone(),
                sep.clone(),
                b("b"),
                sep,
            ]]),
            Column::Separator,
        ]);
        // The columns, the row, and the row's six controls.
        assert_eq!(p.problems().len(), 3);
        let p = p.fitted();
        assert!(p.problems().is_empty());
        let kinds: Vec<_> = p
            .columns
            .iter()
            .map(|c| matches!(c, Column::Separator))
            .collect();
        assert_eq!(kinds, [false, true, false]);
        let Column::Rows(rows) = &p.columns[2] else {
            panic!("rows")
        };
        assert_eq!(rows[0].len(), 3, "a, one separator, b");
    }

    #[test]
    fn empty_columns_are_dropped() {
        let p = panel(vec![Column::Stack(vec![]), Column::Rows(vec![vec![]])]);
        assert_eq!(p.problems().len(), 2);
        assert!(p.fitted().columns.is_empty());
    }
}
