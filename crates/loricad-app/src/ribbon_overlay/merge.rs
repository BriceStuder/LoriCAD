//! What a release adds to a tab the user has laid out: the built-in buttons
//! and controls the file does not name, and has not hidden, are new, and
//! are put back where they were, so a customised tab still gets them.

use std::collections::HashSet;

use loricad_ui::ribbon::{Cell, Column, Item, Panel};

/// What is new in one built-in panel.
pub struct New {
    /// The built-in panel's title: where the new things go if the user's tab
    /// has a panel of that name.
    pub title: &'static str,
    pub columns: Vec<Column>,
    pub flyout: Vec<Item>,
}

/// The ids a column names: its buttons' commands and its control's id.
fn ids(column: &Column) -> Vec<&'static str> {
    let mut found: Vec<&'static str> = Vec::new();
    match column {
        Column::Large(item) => found.push(item.command),
        Column::LargeSplit(s) => found.extend(s.items.iter().map(|i| i.command)),
        Column::Stack(items) => found.extend(items.iter().map(|i| i.command)),
        Column::Rows(rows) => {
            for cell in rows.iter().flatten() {
                match cell {
                    Cell::Button(item) | Cell::Icon(item) => found.push(item.command),
                    Cell::Split(s) | Cell::IconSplit(s) => {
                        found.extend(s.items.iter().map(|i| i.command));
                    }
                    Cell::Slot { id, .. } => found.push(id),
                    Cell::Separator => {}
                }
            }
        }
        Column::Slot { id, .. } | Column::Stretch { id, .. } => found.push(id),
        Column::Separator => {}
    }
    found
}

/// The buttons of a column that has some new and some not, as plain items.
fn loose(column: &Column, mentioned: &HashSet<&str>) -> Vec<Item> {
    let panel = Panel {
        columns: vec![column.clone()],
        ..Default::default()
    };
    let wanted = |i: &Item| !mentioned.contains(i.command);
    panel.items().into_iter().filter(wanted).collect()
}

/// What `original`, a built-in tab's panels, has that the file does not name.
pub fn new_in(original: &[Panel], mentioned: &HashSet<&str>) -> Vec<New> {
    let mut found = Vec::new();
    for panel in original {
        let mut new = New {
            title: panel.title,
            columns: Vec::new(),
            flyout: panel
                .extra
                .iter()
                .filter(|i| !mentioned.contains(i.command))
                .copied()
                .collect(),
        };
        for column in &panel.columns {
            let named = ids(column);
            let fresh = named.iter().filter(|id| !mentioned.contains(*id)).count();
            if fresh == 0 {
                continue;
            }
            if fresh == named.len() {
                new.columns.push(column.clone());
            } else {
                let items = loose(column, mentioned);
                new.columns
                    .extend(items.chunks(3).map(|c| Column::Stack(c.to_vec())));
            }
        }
        if !new.columns.is_empty() || !new.flyout.is_empty() {
            found.push(new);
        }
    }
    found
}
