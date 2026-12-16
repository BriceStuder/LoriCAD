//! What can be done to the tree of a [`Draft`]: add, rename, delete,
//! duplicate and move its nodes, keeping the limits a file is read under, so
//! what the dialog writes reads back whole.

use loricad_ui::ribbon::{MAX_CELLS, MAX_ROWS};

use super::node::{unique_name, List};
pub use super::node::{NewColumn, Node, Refused};
use super::{ColumnSpec, Draft, PanelSpec, TabSpec};
use crate::ribbon_overlay::spec::{CellSpec, PANELS_MAX, SEPARATOR, TABS_MAX, TITLE_MAX};

fn is_control(cell: &CellSpec) -> bool {
    matches!(cell, CellSpec::Table(t) if t.control.is_some())
}

impl Draft {
    pub(super) fn panel_mut(&mut self, t: usize, p: usize) -> Option<&mut PanelSpec> {
        self.tabs.get_mut(t)?.panel.get_mut(p)
    }

    pub(super) fn column_mut(&mut self, t: usize, p: usize, c: usize) -> Option<&mut ColumnSpec> {
        self.panel_mut(t, p)?.column.get_mut(c)
    }

    /// The list `node` is in, and its place there.
    pub(super) fn list(&mut self, node: Node) -> Option<(&mut dyn List, usize)> {
        Some(match node {
            Node::Tab(t) => (&mut self.tabs, t),
            Node::Panel(t, p) => (&mut self.tabs.get_mut(t)?.panel, p),
            Node::Column(t, p, c) => (&mut self.panel_mut(t, p)?.column, c),
            Node::Flyout(t, p, i) => (&mut self.panel_mut(t, p)?.flyout, i),
            Node::Row(t, p, c, r) => match self.column_mut(t, p, c)? {
                ColumnSpec::Rows { rows } => (rows, r),
                _ => return None,
            },
            Node::Cell(t, p, c, r, i) => match self.column_mut(t, p, c)? {
                ColumnSpec::Rows { rows } => (rows.get_mut(r)?, i),
                _ => return None,
            },
            Node::Item(t, p, c, i) => match self.column_mut(t, p, c)? {
                ColumnSpec::Stack { items } | ColumnSpec::Split { items, .. } => (items, i),
                _ => return None,
            },
            Node::Launcher(..) => return None,
        })
    }

    fn tab_names(&self) -> Vec<&str> {
        self.tabs.iter().map(|t| t.name.as_str()).collect()
    }

    /// Take `node` out. What it was in goes too if nothing is left in it.
    /// Returns what to pick next.
    pub fn delete(&mut self, node: Node) -> Option<Node> {
        if matches!(node, Node::Tab(t) if self.tabs.get(t).is_some_and(|t| self.is_contextual(&t.name)))
        {
            return None;
        }
        if let Node::Launcher(t, p) = node {
            self.panel_mut(t, p)?.launcher = None;
            return Some(Node::Panel(t, p));
        }
        let (list, i) = self.list(node)?;
        if i >= list.count() {
            return None;
        }
        list.remove_at(i);
        let left = list.count();
        if left == 0 {
            match node {
                Node::Item(t, p, c, _) => return self.delete(Node::Column(t, p, c)),
                Node::Cell(t, p, c, r, _) => return self.delete(Node::Row(t, p, c, r)),
                Node::Row(t, p, c, _) => return self.delete(Node::Column(t, p, c)),
                _ => {}
            }
        }
        match left {
            0 => node.parent(),
            _ => Some(node.at(i.min(left - 1))),
        }
    }

    /// Put a copy of `node` after it.
    pub fn duplicate(&mut self, node: Node) -> Result<Node, Refused> {
        if matches!(node, Node::Tab(t) if self.tabs.get(t).is_some_and(|t| self.is_contextual(&t.name)))
        {
            return Err(Refused::NoRoom);
        }
        let full = match node {
            Node::Tab(_) => (self.tabs.len() >= TABS_MAX).then_some(Refused::TabLimit),
            Node::Panel(t, _) => {
                let n = self.tabs.get(t).map_or(0, |t| t.panel.len());
                (n >= PANELS_MAX).then_some(Refused::PanelLimit)
            }
            Node::Row(t, p, c, _) => match self.column_mut(t, p, c) {
                Some(ColumnSpec::Rows { rows }) if rows.len() >= MAX_ROWS => {
                    Some(Refused::RowLimit)
                }
                _ => None,
            },
            Node::Cell(t, p, c, r, _) => match self.column_mut(t, p, c) {
                Some(ColumnSpec::Rows { rows }) => {
                    let n = rows.get(r).map_or(0, Vec::len);
                    (n >= MAX_CELLS).then_some(Refused::CellLimit)
                }
                _ => None,
            },
            Node::Item(t, p, c, _) => match self.column_mut(t, p, c) {
                Some(ColumnSpec::Stack { items }) if items.len() >= MAX_ROWS => {
                    Some(Refused::StackLimit)
                }
                _ => None,
            },
            _ => None,
        };
        if let Some(why) = full {
            return Err(why);
        }
        if self.holds_control(node) {
            return Err(Refused::Control);
        }
        let (list, i) = self.list(node).ok_or(Refused::NoRoom)?;
        if i >= list.count() {
            return Err(Refused::NoRoom);
        }
        list.copy_after(i);
        let copy = node.at(i + 1);
        match copy {
            Node::Tab(t) => {
                let taken = self.tab_names();
                let name = unique_name(&taken, &self.tabs[t - 1].name);
                self.tabs[t].name = name;
            }
            Node::Panel(t, p) => {
                let taken: Vec<&str> = self.tabs[t].panel.iter().map(|x| x.name.as_str()).collect();
                let name = unique_name(&taken, &self.tabs[t].panel[p - 1].name);
                self.tabs[t].panel[p].name = name;
            }
            _ => {}
        }
        Ok(copy)
    }

    /// `node` is, or holds, a control the ribbon places once.
    pub(super) fn holds_control(&self, node: Node) -> bool {
        let column = |c: &ColumnSpec| match c {
            ColumnSpec::Control { .. } => true,
            ColumnSpec::Rows { rows } => rows.iter().flatten().any(is_control),
            _ => false,
        };
        let panel = |p: &PanelSpec| p.column.iter().any(column);
        match node {
            Node::Tab(t) => self.tabs.get(t).is_some_and(|t| t.panel.iter().any(panel)),
            Node::Panel(t, p) => self
                .tabs
                .get(t)
                .and_then(|t| t.panel.get(p))
                .is_some_and(panel),
            Node::Column(t, p, c) => self.cell_at(t, p, c).is_some_and(column),
            Node::Row(t, p, c, r) => match self.cell_at(t, p, c) {
                Some(ColumnSpec::Rows { rows }) => {
                    rows.get(r).is_some_and(|r| r.iter().any(is_control))
                }
                _ => false,
            },
            Node::Cell(t, p, c, r, i) => match self.cell_at(t, p, c) {
                Some(ColumnSpec::Rows { rows }) => {
                    rows.get(r).and_then(|r| r.get(i)).is_some_and(is_control)
                }
                _ => false,
            },
            _ => false,
        }
    }

    /// `node` is, or is in, a column of rows.
    pub fn holds_rows(&self, node: Node) -> bool {
        match node {
            Node::Column(t, p, c) | Node::Row(t, p, c, _) | Node::Cell(t, p, c, _, _) => {
                matches!(self.cell_at(t, p, c), Some(ColumnSpec::Rows { .. }))
            }
            _ => false,
        }
    }

    fn cell_at(&self, t: usize, p: usize, c: usize) -> Option<&ColumnSpec> {
        self.tabs.get(t)?.panel.get(p)?.column.get(c)
    }

    /// Move `node` one place later or earlier among its parent's.
    pub fn shift(&mut self, node: Node, later: bool) -> Option<Node> {
        let (list, i) = self.list(node)?;
        let to = if later { i + 1 } else { i.checked_sub(1)? };
        if to >= list.count() {
            return None;
        }
        list.swap_at(i, to);
        Some(node.at(to))
    }

    pub fn rename(&mut self, node: Node, name: &str) -> Result<(), Refused> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > TITLE_MAX {
            return Err(Refused::Name);
        }
        match node {
            Node::Tab(t) => {
                let tab = self.tabs.get(t).ok_or(Refused::NoRoom)?;
                if self.is_built_in(&tab.name) {
                    return Err(Refused::BuiltIn);
                }
                let taken = self.tabs.iter().enumerate();
                if taken.into_iter().any(|(i, x)| i != t && x.name == name) {
                    return Err(Refused::Taken);
                }
                self.tabs[t].name = name.to_owned();
            }
            Node::Panel(t, p) => {
                self.panel_mut(t, p).ok_or(Refused::NoRoom)?.name = name.to_owned()
            }
            _ => return Err(Refused::NoRoom),
        }
        Ok(())
    }

    /// A tab of no panels, after the others the user has made.
    pub fn add_tab(&mut self) -> Result<Node, Refused> {
        if self.tabs.len() >= TABS_MAX {
            return Err(Refused::TabLimit);
        }
        let name = unique_name(&self.tab_names(), "New Tab");
        let at = self.context_start();
        self.tabs.insert(
            at,
            TabSpec {
                name,
                panel: Vec::new(),
            },
        );
        Ok(Node::Tab(at))
    }

    pub fn add_panel(&mut self, t: usize) -> Result<Node, Refused> {
        let tab = self.tabs.get_mut(t).ok_or(Refused::NoRoom)?;
        if tab.panel.len() >= PANELS_MAX {
            return Err(Refused::PanelLimit);
        }
        let taken: Vec<&str> = tab.panel.iter().map(|p| p.name.as_str()).collect();
        let name = unique_name(&taken, "New Panel");
        tab.panel.push(PanelSpec {
            name,
            launcher: None,
            flyout: Vec::new(),
            column: Vec::new(),
        });
        Ok(Node::Panel(t, tab.panel.len() - 1))
    }

    /// A new column at the end of the panel `node` is in, or after the column.
    pub fn add_column(&mut self, node: Node, kind: NewColumn) -> Result<Node, Refused> {
        let (t, p) = node.panel().ok_or(Refused::NoRoom)?;
        let column = self.panel_mut(t, p).ok_or(Refused::NoRoom)?;
        let at = match node {
            Node::Panel(..) | Node::Launcher(..) | Node::Flyout(..) => column.column.len(),
            Node::Column(_, _, c) | Node::Row(_, _, c, _) | Node::Item(_, _, c, _) => c + 1,
            Node::Cell(_, _, c, _, _) => c + 1,
            Node::Tab(_) => return Err(Refused::NoRoom),
        };
        let new = match kind {
            NewColumn::Separator => ColumnSpec::Separator,
            NewColumn::Stack => ColumnSpec::Stack { items: Vec::new() },
            NewColumn::Rows => ColumnSpec::Rows {
                rows: vec![Vec::new()],
            },
        };
        let at = at.min(column.column.len());
        column.column.insert(at, new);
        Ok(Node::Column(t, p, at))
    }

    /// A new, empty row in the column of rows `node` is in.
    pub fn add_row(&mut self, node: Node) -> Result<Node, Refused> {
        let (t, p, c) = match node {
            Node::Column(t, p, c) | Node::Row(t, p, c, _) | Node::Cell(t, p, c, _, _) => (t, p, c),
            _ => return Err(Refused::NoRoom),
        };
        match self.column_mut(t, p, c) {
            Some(ColumnSpec::Rows { rows }) if rows.len() >= MAX_ROWS => Err(Refused::RowLimit),
            Some(ColumnSpec::Rows { rows }) => {
                rows.push(Vec::new());
                Ok(Node::Row(t, p, c, rows.len() - 1))
            }
            _ => Err(Refused::NoRoom),
        }
    }

    /// A separator after `node`: a column between columns, or a cell between cells.
    pub fn add_separator(&mut self, node: Node) -> Result<Node, Refused> {
        match node {
            Node::Row(t, p, c, r) | Node::Cell(t, p, c, r, _) => {
                let after = match node {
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
                let at = after.min(row.len());
                row.insert(at, CellSpec::Plain(SEPARATOR.to_owned()));
                Ok(Node::Cell(t, p, c, r, at))
            }
            _ => self.add_column(node, NewColumn::Separator),
        }
    }

    /// Put a built-in tab back as built.
    pub fn restore_tab(&mut self, name: &str) {
        let Some(built) = self.builtin.iter().position(|b| b.name == name) else {
            return;
        };
        let spec = self.builtin[built].clone();
        if let Some(at) = self.tabs.iter().position(|t| t.name == name) {
            self.tabs[at] = spec;
            return;
        }
        let rank = |tab: &TabSpec| self.builtin.iter().position(|b| b.name == tab.name);
        let at = self
            .tabs
            .iter()
            .position(|t| rank(t).is_none_or(|r| r > built));
        let at = at.unwrap_or(self.tabs.len());
        self.tabs.insert(at, spec);
    }

    /// The built-in tabs that are not in the draft.
    pub fn missing(&self) -> Vec<String> {
        let here = |name: &str| self.tabs.iter().any(|t| t.name == name);
        let gone = self.builtin.iter().filter(|b| !here(&b.name));
        gone.map(|b| b.name.clone()).collect()
    }
}
