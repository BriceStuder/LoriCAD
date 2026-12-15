//! The size of a button in the tree of a [`Draft`]: a large button or
//! dropdown is a column of its own, a small one is in a stack or a row.

use loricad_ui::ribbon::MAX_ROWS;

use super::node::{Node, Refused};
use super::{ColumnSpec, Draft};
use crate::ribbon_overlay::spec::{CellSpec, CellTable, ItemRef, SEPARATOR};

/// The column a cell becomes when made large, if it can be.
pub(super) fn column_of(cell: &CellSpec) -> Option<ColumnSpec> {
    match cell {
        CellSpec::Plain(id) if id != SEPARATOR => Some(ColumnSpec::Large {
            item: ItemRef::Id(id.clone()),
        }),
        CellSpec::Plain(_) => None,
        CellSpec::Table(t) => {
            if t.control.is_some() {
                return None;
            }
            if let Some(item) = t.button.clone().or_else(|| t.icon.clone()) {
                return Some(ColumnSpec::Large { item });
            }
            let items = t.split.clone().or_else(|| t.icon_split.clone())?;
            Some(ColumnSpec::Split {
                label: t.label.clone(),
                items,
            })
        }
    }
}

fn has_room(column: Option<&ColumnSpec>) -> bool {
    matches!(column, Some(ColumnSpec::Stack { items }) if items.len() < MAX_ROWS)
}

fn has_row(column: Option<&ColumnSpec>) -> bool {
    matches!(column, Some(ColumnSpec::Rows { rows }) if rows.len() < MAX_ROWS)
}

impl Draft {
    /// Whether `node` is a large button or dropdown (`Some(true)`), a small
    /// one (`Some(false)`), or neither.
    pub fn large(&self, node: Node) -> Option<bool> {
        let column = |t: usize, p: usize, c: usize| self.tabs.get(t)?.panel.get(p)?.column.get(c);
        match node {
            Node::Column(t, p, c) => match column(t, p, c)? {
                ColumnSpec::Large { .. } | ColumnSpec::Split { .. } => Some(true),
                _ => None,
            },
            Node::Item(t, p, c, _) => match column(t, p, c)? {
                ColumnSpec::Stack { .. } => Some(false),
                _ => None,
            },
            Node::Cell(t, p, c, r, i) => {
                let ColumnSpec::Rows { rows } = column(t, p, c)? else {
                    return None;
                };
                column_of(rows.get(r)?.get(i)?).map(|_| false)
            }
            _ => None,
        }
    }

    /// Make the button or dropdown at `node` large or small. Returns where
    /// it is after.
    pub fn set_size(&mut self, node: Node, large: bool) -> Result<Node, Refused> {
        if self.large(node).ok_or(Refused::NoRoom)? == large {
            return Ok(node);
        }
        if large {
            self.make_large(node)
        } else {
            self.make_small(node)
        }
    }

    /// A large button goes in the stack beside it that has room, else in a
    /// stack of its own; a large dropdown in a row of the column of rows
    /// beside it, else a column of rows of its own.
    fn make_small(&mut self, node: Node) -> Result<Node, Refused> {
        let Node::Column(t, p, c) = node else {
            return Err(Refused::NoRoom);
        };
        let columns = &mut self.panel_mut(t, p).ok_or(Refused::NoRoom)?.column;
        let before = c.checked_sub(1);
        match columns.get(c).cloned().ok_or(Refused::NoRoom)? {
            ColumnSpec::Large { item } => {
                if before.is_some_and(|b| has_room(columns.get(b))) {
                    columns.remove(c);
                    let Some(ColumnSpec::Stack { items }) = columns.get_mut(c - 1) else {
                        return Err(Refused::NoRoom);
                    };
                    items.push(item);
                    return Ok(Node::Item(t, p, c - 1, items.len() - 1));
                }
                if has_room(columns.get(c + 1)) {
                    columns.remove(c);
                    let Some(ColumnSpec::Stack { items }) = columns.get_mut(c) else {
                        return Err(Refused::NoRoom);
                    };
                    items.insert(0, item);
                    return Ok(Node::Item(t, p, c, 0));
                }
                columns[c] = ColumnSpec::Stack { items: vec![item] };
                Ok(Node::Item(t, p, c, 0))
            }
            ColumnSpec::Split { label, items } => {
                let cell = CellSpec::Table(Box::new(CellTable {
                    split: Some(items),
                    label,
                    ..Default::default()
                }));
                if before.is_some_and(|b| has_row(columns.get(b))) {
                    columns.remove(c);
                    let Some(ColumnSpec::Rows { rows }) = columns.get_mut(c - 1) else {
                        return Err(Refused::NoRoom);
                    };
                    rows.push(vec![cell]);
                    return Ok(Node::Cell(t, p, c - 1, rows.len() - 1, 0));
                }
                columns[c] = ColumnSpec::Rows {
                    rows: vec![vec![cell]],
                };
                Ok(Node::Cell(t, p, c, 0, 0))
            }
            _ => Err(Refused::NoRoom),
        }
    }

    /// A small button or dropdown becomes a column of its own, before the
    /// stack or rows it was first in and after it otherwise; one that was
    /// alone takes its place.
    fn make_large(&mut self, node: Node) -> Result<Node, Refused> {
        let (t, p, c) = match node {
            Node::Item(t, p, c, _) | Node::Cell(t, p, c, _, _) => (t, p, c),
            _ => return Err(Refused::NoRoom),
        };
        let columns = &mut self.panel_mut(t, p).ok_or(Refused::NoRoom)?.column;
        let (new, first, emptied) = match (node, columns.get_mut(c).ok_or(Refused::NoRoom)?) {
            (Node::Item(_, _, _, i), ColumnSpec::Stack { items }) => {
                let item = items.get(i).cloned().ok_or(Refused::NoRoom)?;
                items.remove(i);
                (ColumnSpec::Large { item }, i == 0, items.is_empty())
            }
            (Node::Cell(_, _, _, r, i), ColumnSpec::Rows { rows }) => {
                let cell = rows
                    .get(r)
                    .and_then(|row| row.get(i))
                    .ok_or(Refused::NoRoom)?;
                let new = column_of(cell).ok_or(Refused::NoRoom)?;
                rows[r].remove(i);
                if rows[r].is_empty() {
                    rows.remove(r);
                }
                (new, r == 0 && i == 0, rows.is_empty())
            }
            _ => return Err(Refused::NoRoom),
        };
        if emptied {
            columns[c] = new;
            return Ok(Node::Column(t, p, c));
        }
        let at = if first { c } else { c + 1 };
        columns.insert(at, new);
        Ok(Node::Column(t, p, at))
    }
}
