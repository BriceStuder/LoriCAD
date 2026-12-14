//! A place in the tree of a [`Draft`], and why a change to it was refused.

use crate::ribbon_overlay::spec::TITLE_MAX;

/// A place in the tree, by position.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Node {
    Tab(usize),
    Panel(usize, usize),
    Column(usize, usize, usize),
    /// A row of a column of rows.
    Row(usize, usize, usize, usize),
    /// A cell of a row.
    Cell(usize, usize, usize, usize, usize),
    /// A button of a stack or a dropdown column.
    Item(usize, usize, usize, usize),
    Launcher(usize, usize),
    /// A button in the flyout under a panel's title.
    Flyout(usize, usize, usize),
}

impl Node {
    pub fn parent(self) -> Option<Node> {
        Some(match self {
            Node::Tab(_) => return None,
            Node::Panel(t, _) => Node::Tab(t),
            Node::Column(t, p, _) | Node::Launcher(t, p) | Node::Flyout(t, p, _) => {
                Node::Panel(t, p)
            }
            Node::Row(t, p, c, _) | Node::Item(t, p, c, _) => Node::Column(t, p, c),
            Node::Cell(t, p, c, r, _) => Node::Row(t, p, c, r),
        })
    }

    /// The node at position `i` among the same parent's.
    pub fn at(self, i: usize) -> Node {
        match self {
            Node::Tab(_) => Node::Tab(i),
            Node::Panel(t, _) => Node::Panel(t, i),
            Node::Column(t, p, _) => Node::Column(t, p, i),
            Node::Row(t, p, c, _) => Node::Row(t, p, c, i),
            Node::Cell(t, p, c, r, _) => Node::Cell(t, p, c, r, i),
            Node::Item(t, p, c, _) => Node::Item(t, p, c, i),
            Node::Flyout(t, p, _) => Node::Flyout(t, p, i),
            Node::Launcher(t, p) => Node::Launcher(t, p),
        }
    }

    /// The tab and panel the node is in, when it is in a panel.
    pub fn panel(self) -> Option<(usize, usize)> {
        match self {
            Node::Tab(_) => None,
            Node::Panel(t, p)
            | Node::Column(t, p, _)
            | Node::Row(t, p, _, _)
            | Node::Cell(t, p, _, _, _)
            | Node::Item(t, p, _, _)
            | Node::Launcher(t, p)
            | Node::Flyout(t, p, _) => Some((t, p)),
        }
    }

    pub fn tab(self) -> usize {
        match self {
            Node::Tab(t)
            | Node::Panel(t, _)
            | Node::Column(t, _, _)
            | Node::Row(t, _, _, _)
            | Node::Cell(t, _, _, _, _)
            | Node::Item(t, _, _, _)
            | Node::Launcher(t, _)
            | Node::Flyout(t, _, _) => t,
        }
    }
}

/// Why a change was not made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// A name is 1 to 24 characters.
    Name,
    /// Another tab has the name.
    Taken,
    /// The ribbon has the most tabs, or a tab the most panels.
    TabLimit,
    PanelLimit,
    /// A column holds three rows, a row five cells, a stack three buttons.
    RowLimit,
    CellLimit,
    StackLimit,
    /// The ribbon's own tabs keep their names and their place.
    BuiltIn,
    /// The ribbon's own controls are placed once; they cannot be copied.
    Control,
    /// What was copied does not go there.
    NoRoom,
}

pub(super) trait List {
    fn count(&self) -> usize;
    fn swap_at(&mut self, a: usize, b: usize);
    fn remove_at(&mut self, i: usize);
    fn copy_after(&mut self, i: usize);
}

impl<T: Clone> List for Vec<T> {
    fn count(&self) -> usize {
        self.len()
    }
    fn swap_at(&mut self, a: usize, b: usize) {
        self.swap(a, b);
    }
    fn remove_at(&mut self, i: usize) {
        self.remove(i);
    }
    fn copy_after(&mut self, i: usize) {
        let copy = self[i].clone();
        self.insert(i + 1, copy);
    }
}

/// What a new column starts as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewColumn {
    Separator,
    Stack,
    Rows,
}

/// `base` made not one of `taken`, within the length a name may have.
pub(super) fn unique_name(taken: &[&str], base: &str) -> String {
    let mut n = 2;
    loop {
        let tail = format!(" {n}");
        let room = TITLE_MAX.saturating_sub(tail.chars().count());
        let name: String = base.chars().take(room).collect::<String>() + &tail;
        if !taken.contains(&name.as_str()) {
            return name;
        }
        n += 1;
    }
}
