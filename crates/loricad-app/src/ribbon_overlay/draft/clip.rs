//! Copy, cut and paste in the tree of a [`Draft`].

use loricad_ui::ribbon::{MAX_CELLS, MAX_ROWS};

use super::node::{Node, Refused};
use super::{ColumnSpec, Draft, PanelSpec, TabSpec};
use crate::ribbon_overlay::spec::{CellSpec, CellTable, ItemRef, PANELS_MAX, SEPARATOR, TABS_MAX};

/// What was copied: a node and what is under it. A button copied from a
/// stack, a dropdown or a flyout is held as a cell.
#[derive(Clone, Debug, PartialEq)]
pub enum Clip {
    Tab(TabSpec),
    Panel(PanelSpec),
    Column(ColumnSpec),
    Row(Vec<CellSpec>),
    Cell(CellSpec),
}

fn cell_of(item: &ItemRef) -> CellSpec {
    match item {
        ItemRef::Id(id) => CellSpec::Plain(id.clone()),
        custom => CellSpec::Table(Box::new(CellTable {
            button: Some(custom.clone()),
            ..Default::default()
        })),
    }
}

/// The button a cell is, when it is one a stack or dropdown can hold.
pub(super) fn item_of(cell: &CellSpec) -> Option<ItemRef> {
    match cell {
        CellSpec::Plain(id) if id != SEPARATOR => Some(ItemRef::Id(id.clone())),
        CellSpec::Table(t)
            if t.split.is_none() && t.icon_split.is_none() && t.control.is_none() =>
        {
            t.button.clone().or_else(|| t.icon.clone())
        }
        _ => None,
    }
}

impl Draft {
    pub fn copy(&self, node: Node) -> Option<Clip> {
        let panel = |t: usize, p: usize| self.tabs.get(t)?.panel.get(p);
        let column = |t, p, c: usize| panel(t, p)?.column.get(c);
        Some(match node {
            Node::Tab(t) => Clip::Tab(self.tabs.get(t)?.clone()),
            Node::Panel(t, p) => Clip::Panel(panel(t, p)?.clone()),
            Node::Column(t, p, c) => Clip::Column(column(t, p, c)?.clone()),
            Node::Row(t, p, c, r) | Node::Cell(t, p, c, r, _) => {
                let ColumnSpec::Rows { rows } = column(t, p, c)? else {
                    return None;
                };
                let row = rows.get(r)?;
                match node {
                    Node::Cell(.., i) => Clip::Cell(row.get(i)?.clone()),
                    _ => Clip::Row(row.clone()),
                }
            }
            Node::Item(t, p, c, i) => match column(t, p, c)? {
                ColumnSpec::Stack { items } | ColumnSpec::Split { items, .. } => {
                    Clip::Cell(cell_of(items.get(i)?))
                }
                _ => return None,
            },
            Node::Launcher(t, p) => Clip::Cell(cell_of(panel(t, p)?.launcher.as_ref()?)),
            Node::Flyout(t, p, i) => Clip::Cell(cell_of(panel(t, p)?.flyout.get(i)?)),
        })
    }

    /// Put a copy of `clip` where `at` is: inside it when it can hold it,
    /// else after it.
    pub fn paste(&mut self, clip: &Clip, at: Node) -> Result<Node, Refused> {
        match clip {
            Clip::Tab(tab) => self.paste_tab(tab, at),
            Clip::Panel(panel) => {
                let after = match at {
                    Node::Tab(_) => usize::MAX,
                    n => n.panel().map_or(usize::MAX, |(_, p)| p + 1),
                };
                let tab = self.tabs.get_mut(at.tab()).ok_or(Refused::NoRoom)?;
                if tab.panel.len() >= PANELS_MAX {
                    return Err(Refused::PanelLimit);
                }
                let i = after.min(tab.panel.len());
                tab.panel.insert(i, panel.clone());
                Ok(Node::Panel(at.tab(), i))
            }
            Clip::Column(column) => {
                let (t, p) = at.panel().ok_or(Refused::NoRoom)?;
                let after = match at {
                    Node::Column(_, _, c)
                    | Node::Row(_, _, c, _)
                    | Node::Cell(_, _, c, _, _)
                    | Node::Item(_, _, c, _) => c + 1,
                    _ => usize::MAX,
                };
                let panel = self.panel_mut(t, p).ok_or(Refused::NoRoom)?;
                let i = after.min(panel.column.len());
                panel.column.insert(i, column.clone());
                Ok(Node::Column(t, p, i))
            }
            Clip::Row(row) => {
                let (t, p, c, after) = match at {
                    Node::Column(t, p, c) => (t, p, c, usize::MAX),
                    Node::Row(t, p, c, r) | Node::Cell(t, p, c, r, _) => (t, p, c, r + 1),
                    _ => return Err(Refused::NoRoom),
                };
                let Some(ColumnSpec::Rows { rows }) = self.column_mut(t, p, c) else {
                    return Err(Refused::NoRoom);
                };
                if rows.len() >= MAX_ROWS {
                    return Err(Refused::RowLimit);
                }
                let i = after.min(rows.len());
                rows.insert(i, row.clone());
                Ok(Node::Row(t, p, c, i))
            }
            Clip::Cell(cell) => self.paste_cell(cell, at),
        }
    }

    fn paste_tab(&mut self, tab: &TabSpec, at: Node) -> Result<Node, Refused> {
        if self.tabs.len() >= TABS_MAX {
            return Err(Refused::TabLimit);
        }
        let mut tab = tab.clone();
        let taken = |name: &str| self.tabs.iter().any(|t| t.name == name) || self.is_built_in(name);
        if taken(&tab.name) {
            let seen: Vec<&str> = self.tabs.iter().map(|t| t.name.as_str()).collect();
            let built: Vec<&str> = self.builtin.iter().map(|t| t.name.as_str()).collect();
            let all: Vec<&str> = seen.into_iter().chain(built).collect();
            tab.name = super::node::unique_name(&all, &tab.name);
        }
        let i = (at.tab() + 1).min(self.tabs.len());
        self.tabs.insert(i, tab);
        Ok(Node::Tab(i))
    }

    pub(super) fn paste_cell(&mut self, cell: &CellSpec, at: Node) -> Result<Node, Refused> {
        let item = || {
            let control = matches!(cell, CellSpec::Table(t) if t.control.is_some());
            item_of(cell).ok_or(if control {
                Refused::Control
            } else {
                Refused::NoRoom
            })
        };
        match at {
            Node::Row(t, p, c, r) | Node::Cell(t, p, c, r, _) => {
                let after = match at {
                    Node::Cell(.., i) => i + 1,
                    _ => usize::MAX,
                };
                let Some(ColumnSpec::Rows { rows }) = self.column_mut(t, p, c) else {
                    return Err(Refused::NoRoom);
                };
                let row = rows.get_mut(r).ok_or(Refused::NoRoom)?;
                if row.len() >= MAX_CELLS {
                    return Err(Refused::CellLimit);
                }
                let i = after.min(row.len());
                row.insert(i, cell.clone());
                Ok(Node::Cell(t, p, c, r, i))
            }
            Node::Column(t, p, c) | Node::Item(t, p, c, _) => {
                let after = match at {
                    Node::Item(.., i) => i + 1,
                    _ => usize::MAX,
                };
                match self.column_mut(t, p, c) {
                    Some(ColumnSpec::Rows { rows }) if matches!(at, Node::Column(..)) => {
                        if rows.is_empty() {
                            rows.push(Vec::new());
                        }
                        let r = rows.len() - 1;
                        let row = &mut rows[r];
                        if row.len() >= MAX_CELLS {
                            return Err(Refused::CellLimit);
                        }
                        row.push(cell.clone());
                        Ok(Node::Cell(t, p, c, r, row.len() - 1))
                    }
                    Some(ColumnSpec::Stack { items }) => {
                        if items.len() >= MAX_ROWS {
                            return Err(Refused::StackLimit);
                        }
                        let i = after.min(items.len());
                        items.insert(i, item()?);
                        Ok(Node::Item(t, p, c, i))
                    }
                    Some(ColumnSpec::Split { items, .. }) => {
                        let i = after.min(items.len());
                        items.insert(i, item()?);
                        Ok(Node::Item(t, p, c, i))
                    }
                    _ => Err(Refused::NoRoom),
                }
            }
            Node::Panel(t, p) | Node::Flyout(t, p, _) => {
                let after = match at {
                    Node::Flyout(.., i) => i + 1,
                    _ => usize::MAX,
                };
                let item = item()?;
                let flyout = &mut self.panel_mut(t, p).ok_or(Refused::NoRoom)?.flyout;
                let i = after.min(flyout.len());
                flyout.insert(i, item);
                Ok(Node::Flyout(t, p, i))
            }
            _ => Err(Refused::NoRoom),
        }
    }
}
