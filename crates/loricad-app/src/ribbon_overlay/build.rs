//! A tab of the file as ribbon panels, from the buttons the ribbon has.

use std::collections::HashSet;
use std::sync::Mutex;

use loricad_ui::icons;
use loricad_ui::ribbon::{Cell, Column, ControlPlace, Item, Panel, Split};

use super::spec::{Catalogue, CellSpec, ColumnSpec, ItemRef, PanelSpec, SEPARATOR};
#[cfg(test)]
use super::spec::{CellTable, ItemCustom};

/// Text the ribbon keeps for the run. The ribbon wants `'static` text, and it
/// is rebuilt often, so each text is made once however often it is asked for.
#[derive(Debug, Default)]
pub struct Names(Mutex<HashSet<&'static str>>);

impl Clone for Names {
    fn clone(&self) -> Self {
        Names(Mutex::new(self.set().clone()))
    }
}

impl Names {
    fn set(&self) -> std::sync::MutexGuard<'_, HashSet<&'static str>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn get(&self, text: &str) -> &'static str {
        let text = text.trim();
        let mut set = self.set();
        if let Some(&kept) = set.get(text) {
            return kept;
        }
        let kept: &'static str = Box::leak(text.to_owned().into_boxed_str());
        set.insert(kept);
        kept
    }
}

/// The button `r` stands for, with its own label and icon if it has them.
fn resolve(r: &ItemRef, cat: &Catalogue, names: &Names) -> Option<Item> {
    let mut item = cat.item(r.command())?;
    if let ItemRef::Custom(c) = r {
        item.label = c.label.as_deref().map_or(item.label, |l| names.get(l));
        let named = |n: &str| icons::ALL.iter().find(|(k, _)| *k == n);
        item.icon = c
            .icon
            .as_deref()
            .and_then(named)
            .map_or(item.icon, |(_, ch)| *ch);
    }
    Some(item)
}

fn items(refs: &[ItemRef], cat: &Catalogue, names: &Names) -> Vec<Item> {
    refs.iter().filter_map(|r| resolve(r, cat, names)).collect()
}

/// The panel `spec` stands for; a button or control the ribbon does not have
/// is left out.
pub fn panel(spec: &PanelSpec, cat: &Catalogue, names: &Names) -> Panel {
    let mut columns = Vec::new();
    for column in &spec.column {
        match column {
            ColumnSpec::Large { item } => {
                columns.extend(resolve(item, cat, names).map(Column::Large));
            }
            ColumnSpec::Split { label, items: refs } => {
                let list = items(refs, cat, names);
                if !list.is_empty() {
                    columns.push(Column::LargeSplit(split(list, label, names)));
                }
            }
            ColumnSpec::Stack { items: refs } => {
                columns.push(Column::Stack(items(refs, cat, names)));
            }
            ColumnSpec::Rows { rows } => {
                let rows = rows.iter().map(|row| cells(row, cat, names)).collect();
                columns.push(Column::Rows(rows));
            }
            ColumnSpec::Separator => columns.push(Column::Separator),
            ColumnSpec::Control { id } => {
                columns.extend(cat.control(id).and_then(|c| match c.place {
                    ControlPlace::Column => Some(Column::Slot {
                        id: c.id,
                        width: c.width,
                    }),
                    ControlPlace::Stretch => Some(Column::Stretch {
                        id: c.id,
                        width: c.width,
                    }),
                    ControlPlace::Cell => None,
                }));
            }
        }
    }
    Panel {
        title: names.get(&spec.name),
        columns,
        extra: items(&spec.flyout, cat, names),
        launcher: spec.launcher.as_ref().and_then(|r| resolve(r, cat, names)),
    }
}

fn split(items: Vec<Item>, label: &Option<String>, names: &Names) -> Split {
    match label {
        Some(label) => Split::labelled(names.get(label), items),
        None => Split::new(items),
    }
}

fn cells(row: &[CellSpec], cat: &Catalogue, names: &Names) -> Vec<Cell> {
    let mut found = Vec::new();
    for cell in row {
        match cell {
            CellSpec::Plain(id) if id == SEPARATOR => found.push(Cell::Separator),
            CellSpec::Plain(id) => found.extend(cat.item(id).map(Cell::Button)),
            CellSpec::Table(t) => {
                let one = |r: &ItemRef| resolve(r, cat, names);
                if let Some(item) = t.button.as_ref().and_then(one) {
                    found.push(Cell::Button(item));
                } else if let Some(item) = t.icon.as_ref().and_then(one) {
                    found.push(Cell::Icon(item));
                } else if let Some(refs) = &t.split {
                    let list = items(refs, cat, names);
                    if !list.is_empty() {
                        found.push(Cell::Split(split(list, &t.label, names)));
                    }
                } else if let Some(refs) = &t.icon_split {
                    let list = items(refs, cat, names);
                    if !list.is_empty() {
                        found.push(Cell::IconSplit(split(list, &t.label, names)));
                    }
                } else if let Some(id) = &t.control {
                    let control = cat.control(id).filter(|c| c.place == ControlPlace::Cell);
                    found.extend(control.map(|c| Cell::Slot {
                        id: c.id,
                        width: c.width,
                    }));
                }
            }
        }
    }
    found
}

/// The file's form of `panel`: what [`panel`] reads back as the same panel.
/// For the tests until the editor, which starts from a built-in tab, uses it.
#[cfg(test)]
pub fn spec_of(panel: &Panel, cat: &Catalogue) -> PanelSpec {
    let one = |i: &Item| item_ref(i, cat);
    let many = |items: &[Item]| -> Vec<ItemRef> { items.iter().map(one).collect() };
    let label = |s: &Split| s.label.map(str::to_owned);
    let column = panel
        .columns
        .iter()
        .map(|column| match column {
            Column::Large(item) => ColumnSpec::Large { item: one(item) },
            Column::LargeSplit(s) => ColumnSpec::Split {
                label: label(s),
                items: many(&s.items),
            },
            Column::Stack(items) => ColumnSpec::Stack { items: many(items) },
            Column::Rows(rows) => ColumnSpec::Rows {
                rows: rows
                    .iter()
                    .map(|row| row.iter().map(|c| cell_spec(c, cat)).collect())
                    .collect(),
            },
            Column::Separator => ColumnSpec::Separator,
            Column::Slot { id, .. } | Column::Stretch { id, .. } => ColumnSpec::Control {
                id: (*id).to_owned(),
            },
        })
        .collect();
    PanelSpec {
        name: panel.title.to_owned(),
        launcher: panel.launcher.as_ref().map(one),
        flyout: many(&panel.extra),
        column,
    }
}

/// `item` by command, with a label or icon of its own only where it differs
/// from the one the ribbon first gives that command.
#[cfg(test)]
fn item_ref(item: &Item, cat: &Catalogue) -> ItemRef {
    let base = cat.item(item.command);
    let label = base.is_none_or(|b| b.label != item.label);
    let icon = base.is_none_or(|b| b.icon != item.icon);
    if !label && !icon {
        return ItemRef::Id(item.command.to_owned());
    }
    let name = icons::ALL.iter().find(|(_, c)| *c == item.icon);
    ItemRef::Custom(ItemCustom {
        command: item.command.to_owned(),
        label: label.then(|| item.label.to_owned()),
        icon: icon.then(|| name.map(|(n, _)| (*n).to_owned())).flatten(),
    })
}

#[cfg(test)]
fn cell_spec(cell: &Cell, cat: &Catalogue) -> CellSpec {
    let one = |i: &Item| item_ref(i, cat);
    let many = |s: &Split| s.items.iter().map(one).collect();
    let label = |s: &Split| s.label.map(str::to_owned);
    match cell {
        Cell::Button(item) => match item_ref(item, cat) {
            ItemRef::Id(id) => CellSpec::Plain(id),
            custom => CellSpec::Table(Box::new(CellTable {
                button: Some(custom),
                ..Default::default()
            })),
        },
        Cell::Separator => CellSpec::Plain(SEPARATOR.to_owned()),
        Cell::Icon(item) => CellSpec::Table(Box::new(CellTable {
            icon: Some(one(item)),
            ..Default::default()
        })),
        Cell::Split(s) => CellSpec::Table(Box::new(CellTable {
            split: Some(many(s)),
            label: label(s),
            ..Default::default()
        })),
        Cell::IconSplit(s) => CellSpec::Table(Box::new(CellTable {
            icon_split: Some(many(s)),
            label: label(s),
            ..Default::default()
        })),
        Cell::Slot { id, .. } => CellSpec::Table(Box::new(CellTable {
            control: Some((*id).to_owned()),
            ..Default::default()
        })),
    }
}
