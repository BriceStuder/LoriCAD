//! Moving a node of the tree of a [`Draft`] to another place in it: what
//! dragging an entry in the dialog does.

use super::node::{Node, Refused};
use super::{ColumnSpec, Draft};

impl Draft {
    /// Move `from` to where `to` is: inside it when it can hold it, else
    /// after it (the rule of paste). Returns where it is after. A change
    /// that cannot be made leaves the draft as it was.
    pub fn move_to(&mut self, from: Node, to: Node) -> Result<Node, Refused> {
        if to.is_inside(from) {
            return Err(Refused::NoRoom);
        }
        if let Node::Tab(a) = from {
            return self.move_tab(a, to.tab());
        }
        let clip = self.copy(from).ok_or(Refused::NoRoom)?;
        let before = self.tabs.clone();
        let moved = self.take(from).and_then(|()| {
            let to = to.after_removal(from).ok_or(Refused::NoRoom)?;
            let placed = self.paste(&clip, to)?;
            Ok(self.prune_after(from, placed))
        });
        if moved.is_err() {
            self.tabs = before;
        }
        moved
    }

    /// The user's tabs can be put in any order among themselves.
    fn move_tab(&mut self, from: usize, to: usize) -> Result<Node, Refused> {
        let user = |draft: &Draft, i: usize| {
            let tab = draft.tabs.get(i);
            tab.is_some_and(|t| !draft.is_built_in(&t.name))
        };
        if !user(self, from) || !user(self, to) {
            return Err(Refused::BuiltIn);
        }
        let tab = self.tabs.remove(from);
        self.tabs.insert(to, tab);
        Ok(Node::Tab(to))
    }

    /// Take `node` out of its list, leaving what it was in as it is.
    pub(super) fn take(&mut self, node: Node) -> Result<(), Refused> {
        if let Node::Launcher(t, p) = node {
            self.panel_mut(t, p).ok_or(Refused::NoRoom)?.launcher = None;
            return Ok(());
        }
        let (list, i) = self.list(node).ok_or(Refused::NoRoom)?;
        if i >= list.count() {
            return Err(Refused::NoRoom);
        }
        list.remove_at(i);
        Ok(())
    }

    /// A row or column that `from` was the last in, and nothing was put in,
    /// goes too. `placed` is where the node was put; returns where it is now.
    pub(super) fn prune_after(&mut self, from: Node, placed: Node) -> Node {
        let mut now = placed;
        let mut up = from.parent();
        while let Some(parent) = up {
            if !matches!(parent, Node::Row(..) | Node::Column(..)) {
                break;
            }
            up = parent.parent();
            let here = parent.after_insert(placed);
            if !self.is_empty(here) {
                break;
            }
            if self.take(here).is_err() {
                break;
            }
            now = now.after_removal(here).unwrap_or(now);
        }
        now
    }

    fn is_empty(&self, node: Node) -> bool {
        let column = |t: usize, p: usize, c: usize| self.tabs.get(t)?.panel.get(p)?.column.get(c);
        match node {
            Node::Row(t, p, c, r) => match column(t, p, c) {
                Some(ColumnSpec::Rows { rows }) => rows.get(r).is_some_and(Vec::is_empty),
                _ => false,
            },
            Node::Column(t, p, c) => match column(t, p, c) {
                Some(ColumnSpec::Stack { items } | ColumnSpec::Split { items, .. }) => {
                    items.is_empty()
                }
                Some(ColumnSpec::Rows { rows }) => rows.is_empty(),
                _ => false,
            },
            _ => false,
        }
    }
}
