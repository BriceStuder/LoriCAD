//! The properties of a button in the tree of a [`Draft`]: its label, its
//! icon, whether a cell shows its label, and the label of a dropdown.

use loricad_ui::icons;

use super::node::{Node, Refused};
use super::{ColumnSpec, Draft};
use crate::ribbon_overlay::spec::{CellSpec, CellTable, ItemCustom, ItemRef, SEPARATOR, TITLE_MAX};

/// What a node's properties can be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A button whose label and icon can be set.
    Button,
    /// A cell of a row: also shows its label, or its icon alone.
    Cell { icon_only: bool },
    /// A dropdown: only its label can be set.
    Dropdown,
}

#[derive(Clone, Debug)]
pub struct Props {
    pub kind: Kind,
    /// The label the user set, or empty.
    pub label: String,
    /// What the label is without one: the ribbon's own, in English.
    pub default_label: String,
    /// The icon the user set (a constant of `loricad_ui::icons`), or empty.
    pub icon: String,
    pub default_icon: String,
    /// Large (`Some(true)`) or small, when the button can be either.
    pub large: Option<bool>,
}

pub(super) fn icon_name(icon: char) -> String {
    let found = icons::ALL.iter().find(|(_, c)| *c == icon);
    found
        .map(|(name, _)| (*name).to_owned())
        .unwrap_or_default()
}

/// `item` with its label and icon changed by `change`; it is a plain id again
/// when neither is left.
fn edit(item: &mut ItemRef, change: impl FnOnce(&mut Option<String>, &mut Option<String>)) {
    let (command, mut label, mut icon) = match item {
        ItemRef::Id(id) => (id.clone(), None, None),
        ItemRef::Custom(c) => (c.command.clone(), c.label.clone(), c.icon.clone()),
    };
    change(&mut label, &mut icon);
    *item = if label.is_none() && icon.is_none() {
        ItemRef::Id(command)
    } else {
        ItemRef::Custom(ItemCustom {
            command,
            label,
            icon,
        })
    };
}

/// A cell that is a plain button written as the table it is edited as.
fn tabled(cell: &mut CellSpec) {
    if let CellSpec::Plain(id) = cell {
        if id != SEPARATOR {
            let button = Some(ItemRef::Id(id.clone()));
            *cell = CellSpec::Table(Box::new(CellTable {
                button,
                ..Default::default()
            }));
        }
    }
}

/// The reverse: a table of only a plain button is that button's id.
fn untabled(cell: &mut CellSpec) {
    let plain = match cell {
        CellSpec::Table(t) => match (&t.button, &t.icon, &t.split, &t.icon_split, &t.control) {
            (Some(ItemRef::Id(id)), None, None, None, None) => Some(id.clone()),
            _ => None,
        },
        CellSpec::Plain(_) => None,
    };
    if let Some(id) = plain {
        *cell = CellSpec::Plain(id);
    }
}

fn some(text: &str) -> Option<String> {
    (!text.trim().is_empty()).then(|| text.to_owned())
}

impl Draft {
    fn cell_mut(&mut self, node: Node) -> Option<&mut CellSpec> {
        let Node::Cell(t, p, c, r, i) = node else {
            return None;
        };
        let ColumnSpec::Rows { rows } = self.column_mut(t, p, c)? else {
            return None;
        };
        rows.get_mut(r)?.get_mut(i)
    }

    /// The button a node is, to change.
    fn item_mut(&mut self, node: Node) -> Option<&mut ItemRef> {
        match node {
            Node::Column(t, p, c) => match self.column_mut(t, p, c)? {
                ColumnSpec::Large { item } => Some(item),
                _ => None,
            },
            Node::Item(t, p, c, i) => match self.column_mut(t, p, c)? {
                ColumnSpec::Stack { items } | ColumnSpec::Split { items, .. } => items.get_mut(i),
                _ => None,
            },
            Node::Flyout(t, p, i) => self.panel_mut(t, p)?.flyout.get_mut(i),
            Node::Launcher(t, p) => self.panel_mut(t, p)?.launcher.as_mut(),
            Node::Cell(..) => {
                let cell = self.cell_mut(node)?;
                tabled(cell);
                let CellSpec::Table(t) = cell else {
                    return None;
                };
                if t.button.is_some() {
                    t.button.as_mut()
                } else {
                    t.icon.as_mut()
                }
            }
            _ => None,
        }
    }

    /// The label of the dropdown `node` is, to change.
    fn dropdown_mut(&mut self, node: Node) -> Option<&mut Option<String>> {
        match node {
            Node::Column(t, p, c) => match self.column_mut(t, p, c)? {
                ColumnSpec::Split { label, .. } => Some(label),
                _ => None,
            },
            Node::Cell(..) => match self.cell_mut(node)? {
                CellSpec::Table(t) if t.split.is_some() || t.icon_split.is_some() => {
                    Some(&mut t.label)
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// The button a node is, and whether it is a cell showing an icon alone.
    fn item_of(&self, node: Node) -> Option<(ItemRef, Kind)> {
        let column = |t: usize, p: usize, c: usize| self.tabs.get(t)?.panel.get(p)?.column.get(c);
        let panel = |t: usize, p: usize| self.tabs.get(t)?.panel.get(p);
        match node {
            Node::Column(t, p, c) => match column(t, p, c)? {
                ColumnSpec::Large { item } => Some((item.clone(), Kind::Button)),
                _ => None,
            },
            Node::Item(t, p, c, i) => match column(t, p, c)? {
                ColumnSpec::Stack { items } | ColumnSpec::Split { items, .. } => {
                    Some((items.get(i)?.clone(), Kind::Button))
                }
                _ => None,
            },
            Node::Flyout(t, p, i) => Some((panel(t, p)?.flyout.get(i)?.clone(), Kind::Button)),
            Node::Launcher(t, p) => Some((panel(t, p)?.launcher.clone()?, Kind::Button)),
            Node::Cell(t, p, c, r, i) => {
                let ColumnSpec::Rows { rows } = column(t, p, c)? else {
                    return None;
                };
                match rows.get(r)?.get(i)? {
                    CellSpec::Plain(id) if id != SEPARATOR => {
                        Some((ItemRef::Id(id.clone()), Kind::Cell { icon_only: false }))
                    }
                    CellSpec::Table(t) => match (&t.button, &t.icon) {
                        (Some(b), _) => Some((b.clone(), Kind::Cell { icon_only: false })),
                        (None, Some(i)) => Some((i.clone(), Kind::Cell { icon_only: true })),
                        _ => None,
                    },
                    CellSpec::Plain(_) => None,
                }
            }
            _ => None,
        }
    }

    /// The label and what is in a dropdown `node` is.
    fn dropdown_of(&self, node: Node) -> Option<(Option<String>, Vec<ItemRef>)> {
        let column = |t: usize, p: usize, c: usize| self.tabs.get(t)?.panel.get(p)?.column.get(c);
        match node {
            Node::Column(t, p, c) => match column(t, p, c)? {
                ColumnSpec::Split { label, items } => Some((label.clone(), items.clone())),
                _ => None,
            },
            Node::Cell(t, p, c, r, i) => {
                let ColumnSpec::Rows { rows } = column(t, p, c)? else {
                    return None;
                };
                match rows.get(r)?.get(i)? {
                    CellSpec::Table(x) => {
                        let items = x.split.as_ref().or(x.icon_split.as_ref())?;
                        Some((x.label.clone(), items.clone()))
                    }
                    CellSpec::Plain(_) => None,
                }
            }
            _ => None,
        }
    }

    /// What can be set on `node`, and what it is now.
    pub fn props(&self, node: Node) -> Option<Props> {
        if let Some((label, items)) = self.dropdown_of(node) {
            let first = items.first().and_then(|i| self.cat.item(i.command()));
            return Some(Props {
                kind: Kind::Dropdown,
                label: label.unwrap_or_default(),
                default_label: first.map(|i| i.label.to_owned()).unwrap_or_default(),
                icon: String::new(),
                default_icon: String::new(),
                large: self.large(node),
            });
        }
        let (item, kind) = self.item_of(node)?;
        let base = self.cat.item(item.command());
        let (label, icon) = match &item {
            ItemRef::Id(_) => (None, None),
            ItemRef::Custom(c) => (c.label.clone(), c.icon.clone()),
        };
        Some(Props {
            kind,
            label: label.unwrap_or_default(),
            default_label: base.map(|b| b.label.to_owned()).unwrap_or_default(),
            icon: icon.unwrap_or_default(),
            default_icon: base.map(|b| icon_name(b.icon)).unwrap_or_default(),
            large: self.large(node),
        })
    }

    /// Give the button, or the dropdown, the label `text`; none is its own.
    pub fn set_label(&mut self, node: Node, text: &str) -> Result<(), Refused> {
        if text.chars().count() > TITLE_MAX {
            return Err(Refused::Name);
        }
        if let Some(label) = self.dropdown_mut(node) {
            *label = some(text);
            return Ok(());
        }
        let item = self.item_mut(node).ok_or(Refused::NoRoom)?;
        edit(item, |label, _| *label = some(text));
        self.simplify(node);
        Ok(())
    }

    /// Give the button the icon `name` (a constant of `loricad_ui::icons`),
    /// or its own with none.
    pub fn set_icon(&mut self, node: Node, name: Option<&str>) -> Result<(), Refused> {
        if name.is_some_and(|n| !icons::ALL.iter().any(|(known, _)| *known == n)) {
            return Err(Refused::NoRoom);
        }
        let item = self.item_mut(node).ok_or(Refused::NoRoom)?;
        edit(item, |_, icon| *icon = name.map(str::to_owned));
        self.simplify(node);
        Ok(())
    }

    /// Show a cell's icon alone, or its icon and label.
    pub fn set_icon_only(&mut self, node: Node, only: bool) -> Result<(), Refused> {
        self.item_mut(node).ok_or(Refused::NoRoom)?;
        let Some(CellSpec::Table(t)) = self.cell_mut(node) else {
            return Err(Refused::NoRoom);
        };
        let (from, to) = if only {
            (t.button.take(), &mut t.icon)
        } else {
            (t.icon.take(), &mut t.button)
        };
        if from.is_some() {
            *to = from;
        }
        self.simplify(node);
        Ok(())
    }

    fn simplify(&mut self, node: Node) {
        if let Some(cell) = self.cell_mut(node) {
            untabled(cell);
        }
    }
}
