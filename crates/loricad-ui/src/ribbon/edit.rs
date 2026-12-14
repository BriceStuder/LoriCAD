//! Finding and removing buttons in a declared ribbon, for whatever changes a
//! ribbon after it is declared (the user's customisation). Neither touches
//! layout rules: run [`Ribbon::fitted`] afterwards.

use super::{Cell, Column, Item, Panel, Ribbon};

/// Where a control the app draws sits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlPlace {
    /// A column of its own ([`Column::Slot`]).
    Column,
    /// A column of its own that also takes the room the tab leaves
    /// ([`Column::Stretch`]).
    Stretch,
    /// A cell in a row ([`Cell::Slot`]).
    Cell,
}

/// A control the app draws, named by an id the app matches on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Control {
    pub id: &'static str,
    pub width: f32,
    pub place: ControlPlace,
}

impl Panel {
    /// The buttons of the panel in order, as drawn (a button in two places is
    /// listed twice), the flyout's last. The launcher is not among them.
    pub fn items(&self) -> Vec<Item> {
        let mut found: Vec<Item> = Vec::new();
        for column in &self.columns {
            match column {
                Column::Large(item) => found.push(*item),
                Column::LargeSplit(s) => found.extend(&s.items),
                Column::Stack(items) => found.extend(items),
                Column::Rows(rows) => {
                    for cell in rows.iter().flatten() {
                        match cell {
                            Cell::Button(item) | Cell::Icon(item) => found.push(*item),
                            Cell::Split(s) | Cell::IconSplit(s) => found.extend(&s.items),
                            Cell::Slot { .. } | Cell::Separator => {}
                        }
                    }
                }
                Column::Slot { .. } | Column::Stretch { .. } | Column::Separator => {}
            }
        }
        found.extend(&self.extra);
        found
    }

    /// The controls the app draws in the panel, in order.
    pub fn controls(&self) -> Vec<Control> {
        let mut found = Vec::new();
        for column in &self.columns {
            match column {
                Column::Slot { id, width } => found.push(Control {
                    id,
                    width: *width,
                    place: ControlPlace::Column,
                }),
                Column::Stretch { id, width } => found.push(Control {
                    id,
                    width: *width,
                    place: ControlPlace::Stretch,
                }),
                Column::Rows(rows) => {
                    for cell in rows.iter().flatten() {
                        if let Cell::Slot { id, width } = cell {
                            found.push(Control {
                                id,
                                width: *width,
                                place: ControlPlace::Cell,
                            });
                        }
                    }
                }
                _ => {}
            }
        }
        found
    }
}

impl Ribbon {
    /// Every button the ribbon declares, launchers included, once each by
    /// command id.
    pub fn items(&self) -> Vec<Item> {
        let mut found: Vec<Item> = Vec::new();
        for panel in self.tabs.iter().flat_map(|t| &t.panels) {
            for item in panel.items().into_iter().chain(panel.launcher) {
                if !found.iter().any(|f| f.command == item.command) {
                    found.push(item);
                }
            }
        }
        found
    }

    /// Every control the app draws, once each by id.
    pub fn controls(&self) -> Vec<Control> {
        let mut found: Vec<Control> = Vec::new();
        for control in self
            .tabs
            .iter()
            .flat_map(|t| &t.panels)
            .flat_map(Panel::controls)
        {
            if !found.iter().any(|f| f.id == control.id) {
                found.push(control);
            }
        }
        found
    }

    /// Take out every button whose command, and every control whose id,
    /// `gone` accepts, and what is left empty (a split with no items, a row,
    /// a column).
    pub fn remove_commands(&mut self, gone: &dyn Fn(&str) -> bool) {
        for panel in self.tabs.iter_mut().flat_map(|t| &mut t.panels) {
            panel.extra.retain(|i| !gone(i.command));
            panel.launcher = panel.launcher.filter(|i| !gone(i.command));
            let mut kept = Vec::with_capacity(panel.columns.len());
            for mut column in std::mem::take(&mut panel.columns) {
                let alive = match &mut column {
                    Column::Large(item) => !gone(item.command),
                    Column::LargeSplit(s) => {
                        s.items.retain(|i| !gone(i.command));
                        !s.items.is_empty()
                    }
                    Column::Stack(items) => {
                        items.retain(|i| !gone(i.command));
                        !items.is_empty()
                    }
                    Column::Rows(rows) => {
                        for row in rows.iter_mut() {
                            row.retain_mut(|cell| match cell {
                                Cell::Button(item) | Cell::Icon(item) => !gone(item.command),
                                Cell::Split(s) | Cell::IconSplit(s) => {
                                    s.items.retain(|i| !gone(i.command));
                                    !s.items.is_empty()
                                }
                                Cell::Slot { id, .. } => !gone(id),
                                Cell::Separator => true,
                            });
                        }
                        rows.retain(|row| !row.is_empty());
                        !rows.is_empty()
                    }
                    Column::Slot { id, .. } | Column::Stretch { id, .. } => !gone(id),
                    Column::Separator => true,
                };
                if alive {
                    kept.push(column);
                }
            }
            panel.columns = kept;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::Tab;
    use super::*;

    fn item(command: &'static str) -> Item {
        Item::new(command, command, '\u{e000}')
    }

    fn ribbon() -> Ribbon {
        Ribbon {
            tabs: vec![Tab {
                title: "T",
                panels: vec![Panel {
                    title: "P",
                    columns: vec![
                        Column::Large(item("a")),
                        Column::Stack(vec![item("b"), item("c")]),
                        Column::Rows(vec![vec![
                            Cell::Button(item("d")),
                            Cell::Separator,
                            Cell::Icon(item("b")),
                            Cell::Slot {
                                id: "list",
                                width: 80.0,
                            },
                        ]]),
                        Column::Stretch {
                            id: "gallery",
                            width: 200.0,
                        },
                    ],
                    extra: vec![item("e")],
                    launcher: Some(item("dialog")),
                }],
                contextual: false,
                collapse_first: vec![],
            }],
        }
    }

    #[test]
    fn items_are_listed_once_each_and_the_launcher_is_one() {
        let commands: Vec<_> = ribbon().items().iter().map(|i| i.command).collect();
        assert_eq!(commands, ["a", "b", "c", "d", "e", "dialog"]);
    }

    #[test]
    fn controls_are_listed_with_where_they_sit() {
        let found = ribbon().controls();
        let places: Vec<_> = found.iter().map(|c| (c.id, c.place)).collect();
        assert_eq!(
            places,
            [
                ("list", ControlPlace::Cell),
                ("gallery", ControlPlace::Stretch)
            ]
        );
    }

    #[test]
    fn removing_a_command_removes_it_everywhere_and_what_it_empties() {
        let mut r = ribbon();
        r.remove_commands(&|c| matches!(c, "a" | "b" | "d" | "list" | "dialog"));
        let panel = &r.tabs[0].panels[0];
        assert!(panel.launcher.is_none());
        let kinds: Vec<_> = panel
            .columns
            .iter()
            .map(|c| match c {
                Column::Stack(s) => format!("stack {}", s.len()),
                Column::Rows(rows) => format!("rows {}", rows[0].len()),
                _ => "other".to_owned(),
            })
            .collect();
        assert_eq!(kinds, ["stack 1", "rows 1", "other"]);
        assert_eq!(panel.extra.len(), 1);
        let mut r = ribbon();
        r.remove_commands(&|c| c == "gallery");
        assert_eq!(r.controls().len(), 1);
    }
}
