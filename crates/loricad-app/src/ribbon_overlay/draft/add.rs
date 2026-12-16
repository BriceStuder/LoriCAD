//! Adding a button or control of the ribbon, by command, to the tree of a
//! [`Draft`]: what the dialog's command list does.

use std::collections::HashSet;

use loricad_ui::ribbon::ControlPlace;

use super::node::{Node, Refused};
use super::{ColumnSpec, Draft};
use crate::ribbon_overlay::spec::{CellSpec, CellTable, ItemRef};

impl Draft {
    /// Every id the tree names: what the ribbon shows, not what is hidden.
    pub fn mentions(&self) -> HashSet<String> {
        super::names_in(&self.tabs)
    }

    /// Put the button or control `id` where `at` is: in what can hold it,
    /// else as a column of its own after it, or at the end of the panel.
    pub fn add_command(&mut self, at: Node, id: &str) -> Result<Node, Refused> {
        if let Some(control) = self.cat.control(id) {
            return match control.place {
                ControlPlace::Cell => {
                    let cell = CellSpec::Table(Box::new(CellTable {
                        control: Some(id.to_owned()),
                        ..Default::default()
                    }));
                    match at {
                        Node::Row(..) | Node::Cell(..) => self.paste_cell(&cell, at),
                        Node::Column(t, p, c) if self.holds_rows(at) => {
                            self.paste_cell(&cell, Node::Column(t, p, c))
                        }
                        _ => {
                            let rows = ColumnSpec::Rows {
                                rows: vec![vec![cell]],
                            };
                            self.add_column_spec(at, rows)
                        }
                    }
                }
                _ => self.add_column_spec(at, ColumnSpec::Control { id: id.to_owned() }),
            };
        }
        if self.cat.item(id).is_none() {
            return Err(Refused::NoRoom);
        }
        let item = ItemRef::Id(id.to_owned());
        match at {
            Node::Launcher(t, p) => {
                self.panel_mut(t, p).ok_or(Refused::NoRoom)?.launcher = Some(item);
                Ok(at)
            }
            Node::Column(t, p, c) => match self.column_mut(t, p, c) {
                Some(
                    ColumnSpec::Stack { .. } | ColumnSpec::Split { .. } | ColumnSpec::Rows { .. },
                ) => self.paste_cell(&CellSpec::Plain(id.to_owned()), at),
                _ => self.add_column_spec(at, ColumnSpec::Large { item }),
            },
            Node::Item(..) | Node::Row(..) | Node::Cell(..) | Node::Flyout(..) => {
                self.paste_cell(&CellSpec::Plain(id.to_owned()), at)
            }
            Node::Tab(_) | Node::Panel(..) => self.add_column_spec(at, ColumnSpec::Large { item }),
        }
    }

    /// A column after the one `at` is in, or at the end of the panel; on a
    /// tab, in its last panel.
    fn add_column_spec(&mut self, at: Node, column: ColumnSpec) -> Result<Node, Refused> {
        let (t, p) = match at.panel() {
            Some(found) => found,
            None => {
                let tab = self.tabs.get(at.tab()).ok_or(Refused::NoRoom)?;
                (
                    at.tab(),
                    tab.panel.len().checked_sub(1).ok_or(Refused::NoRoom)?,
                )
            }
        };
        let after = match at {
            Node::Column(_, _, c)
            | Node::Row(_, _, c, _)
            | Node::Cell(_, _, c, _, _)
            | Node::Item(_, _, c, _) => c + 1,
            _ => usize::MAX,
        };
        let panel = self.panel_mut(t, p).ok_or(Refused::NoRoom)?;
        let i = after.min(panel.column.len());
        panel.column.insert(i, column);
        Ok(Node::Column(t, p, i))
    }
}
