//! Putting a node of the tree of a [`Draft`] between two others: what a
//! drop on the line between two entries does. A place between entries is a
//! node whose index is where the new one goes (before the entry there, or at
//! the end of the list when it is one past).

use loricad_ui::ribbon::{ControlPlace, MAX_CELLS, MAX_ROWS};

use super::clip::item_of;
use super::node::{Node, Refused};
use super::size::column_of;
use super::{Clip, ColumnSpec, Draft};
use crate::ribbon_overlay::spec::{CellSpec, CellTable, PANELS_MAX};

impl Draft {
    /// Put a copy of `clip` at the place `slot` is. A button given to a list
    /// of columns becomes a large one, as a column; what does not go in that
    /// list is refused.
    pub(super) fn insert_at(&mut self, clip: &Clip, slot: Node) -> Result<Node, Refused> {
        let at = slot.index();
        match slot {
            Node::Panel(t, _) => {
                let Clip::Panel(panel) = clip else {
                    return Err(Refused::NoRoom);
                };
                let panels = &mut self.tabs.get_mut(t).ok_or(Refused::NoRoom)?.panel;
                if panels.len() >= PANELS_MAX {
                    return Err(Refused::PanelLimit);
                }
                let at = at.min(panels.len());
                panels.insert(at, panel.clone());
                Ok(Node::Panel(t, at))
            }
            Node::Column(t, p, _) => {
                let column = match clip {
                    Clip::Column(column) => column.clone(),
                    Clip::Cell(cell) => column_of(cell)
                        .or_else(|| {
                            let control = matches!(cell, CellSpec::Table(t) if t.control.is_some());
                            control.then(|| ColumnSpec::Rows {
                                rows: vec![vec![cell.clone()]],
                            })
                        })
                        .ok_or(Refused::NoRoom)?,
                    _ => return Err(Refused::NoRoom),
                };
                let columns = &mut self.panel_mut(t, p).ok_or(Refused::NoRoom)?.column;
                let at = at.min(columns.len());
                columns.insert(at, column);
                Ok(Node::Column(t, p, at))
            }
            Node::Row(t, p, c, _) => {
                let Some(ColumnSpec::Rows { rows }) = self.column_mut(t, p, c) else {
                    return Err(Refused::NoRoom);
                };
                let row = match clip {
                    Clip::Row(row) => row.clone(),
                    Clip::Cell(cell) => vec![cell.clone()],
                    _ => return Err(Refused::NoRoom),
                };
                if rows.len() >= MAX_ROWS {
                    return Err(Refused::RowLimit);
                }
                let at = at.min(rows.len());
                rows.insert(at, row);
                Ok(Node::Row(t, p, c, at))
            }
            Node::Cell(t, p, c, r, _) => {
                let (Some(ColumnSpec::Rows { rows }), Clip::Cell(cell)) =
                    (self.column_mut(t, p, c), clip)
                else {
                    return Err(Refused::NoRoom);
                };
                let row = rows.get_mut(r).ok_or(Refused::NoRoom)?;
                if row.len() >= MAX_CELLS {
                    return Err(Refused::CellLimit);
                }
                let at = at.min(row.len());
                row.insert(at, cell.clone());
                Ok(Node::Cell(t, p, c, r, at))
            }
            Node::Item(t, p, c, _) => {
                let item = leaf(clip)?;
                match self.column_mut(t, p, c) {
                    Some(ColumnSpec::Stack { items }) if items.len() >= MAX_ROWS => {
                        Err(Refused::StackLimit)
                    }
                    Some(ColumnSpec::Stack { items } | ColumnSpec::Split { items, .. }) => {
                        let at = at.min(items.len());
                        items.insert(at, item);
                        Ok(Node::Item(t, p, c, at))
                    }
                    _ => Err(Refused::NoRoom),
                }
            }
            Node::Flyout(t, p, _) => {
                let item = leaf(clip)?;
                let flyout = &mut self.panel_mut(t, p).ok_or(Refused::NoRoom)?.flyout;
                let at = at.min(flyout.len());
                flyout.insert(at, item);
                Ok(Node::Flyout(t, p, at))
            }
            Node::Tab(_) | Node::Launcher(..) => Err(Refused::NoRoom),
        }
    }

    /// Move `from` to the place `slot` is. A change that cannot be made
    /// leaves the draft as it was.
    pub fn move_to_slot(&mut self, from: Node, slot: Node) -> Result<Node, Refused> {
        if slot.parent().is_some_and(|parent| parent.is_inside(from)) {
            return Err(Refused::NoRoom);
        }
        if let Node::Tab(a) = from {
            return self.move_tab_to(a, slot);
        }
        let clip = self.copy(from).ok_or(Refused::NoRoom)?;
        let before = self.tabs.clone();
        let moved = self.take(from).and_then(|()| {
            let slot = slot.slot_after_removal(from).ok_or(Refused::NoRoom)?;
            let placed = self.insert_at(&clip, slot)?;
            Ok(self.prune_after(from, placed))
        });
        if moved.is_err() {
            self.tabs = before;
        }
        moved
    }

    /// The user's tabs go in any place after the built-in ones.
    fn move_tab_to(&mut self, from: usize, slot: Node) -> Result<Node, Refused> {
        let Node::Tab(at) = slot else {
            return Err(Refused::NoRoom);
        };
        let built_in = |draft: &Draft, i: usize| draft.is_built_in(&draft.tabs[i].name);
        let first_free = (0..self.tabs.len()).rev().find(|i| built_in(self, *i));
        let first_free = first_free.map_or(0, |i| i + 1);
        if from >= self.tabs.len() || built_in(self, from) || at < first_free {
            return Err(Refused::BuiltIn);
        }
        let at = at.min(self.tabs.len());
        let tab = self.tabs.remove(from);
        let at = if at > from { at - 1 } else { at };
        self.tabs.insert(at, tab);
        Ok(Node::Tab(at))
    }

    /// Add the button or control `id` at the place `slot` is.
    pub fn add_at(&mut self, id: &str, slot: Node) -> Result<Node, Refused> {
        let clip = match self.cat.control(id) {
            Some(control) if control.place == ControlPlace::Cell => {
                Clip::Cell(CellSpec::Table(Box::new(CellTable {
                    control: Some(id.to_owned()),
                    ..Default::default()
                })))
            }
            Some(_) => Clip::Column(ColumnSpec::Control { id: id.to_owned() }),
            None if self.cat.item(id).is_some() => Clip::Cell(CellSpec::Plain(id.to_owned())),
            None => return Err(Refused::NoRoom),
        };
        self.insert_at(&clip, slot)
    }
}

/// The button a clip is, for a stack or a flyout.
fn leaf(clip: &Clip) -> Result<crate::ribbon_overlay::spec::ItemRef, Refused> {
    match clip {
        Clip::Cell(cell) => item_of(cell).ok_or_else(|| {
            let control = matches!(cell, CellSpec::Table(t) if t.control.is_some());
            if control {
                Refused::Control
            } else {
                Refused::NoRoom
            }
        }),
        _ => Err(Refused::NoRoom),
    }
}
