//! A place in the tree of a [`super::Draft`], and why a change to it was refused.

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

impl Node {
    /// What kind of node it is, and its indices from the tab down.
    fn parts(self) -> (u8, [usize; 5], usize) {
        match self {
            Node::Tab(t) => (0, [t, 0, 0, 0, 0], 1),
            Node::Panel(t, p) => (1, [t, p, 0, 0, 0], 2),
            Node::Column(t, p, c) => (2, [t, p, c, 0, 0], 3),
            Node::Row(t, p, c, r) => (3, [t, p, c, r, 0], 4),
            Node::Cell(t, p, c, r, i) => (4, [t, p, c, r, i], 5),
            Node::Item(t, p, c, i) => (5, [t, p, c, i, 0], 4),
            Node::Launcher(t, p) => (6, [t, p, 0, 0, 0], 2),
            Node::Flyout(t, p, i) => (7, [t, p, i, 0, 0], 3),
        }
    }

    fn rebuild(kind: u8, a: [usize; 5]) -> Node {
        match kind {
            0 => Node::Tab(a[0]),
            1 => Node::Panel(a[0], a[1]),
            2 => Node::Column(a[0], a[1], a[2]),
            3 => Node::Row(a[0], a[1], a[2], a[3]),
            4 => Node::Cell(a[0], a[1], a[2], a[3], a[4]),
            5 => Node::Item(a[0], a[1], a[2], a[3]),
            6 => Node::Launcher(a[0], a[1]),
            _ => Node::Flyout(a[0], a[1], a[2]),
        }
    }

    /// The node's place in its list.
    pub fn index(self) -> usize {
        let (_, a, len) = self.parts();
        a[len - 1]
    }

    /// The node is `outer`, or is somewhere under it.
    pub fn is_inside(self, outer: Node) -> bool {
        let mut at = Some(self);
        while let Some(node) = at {
            if node == outer {
                return true;
            }
            at = node.parent();
        }
        false
    }

    /// Where the node is after `at`'s list has changed there: `f` gives the
    /// new place of an index in that list, or none when it is gone.
    fn moved(self, at: Node, f: impl Fn(usize) -> Option<usize>) -> Option<Node> {
        let (kind, mut a, _) = self.parts();
        let (at_kind, _, _) = at.parts();
        if at_kind == 6 {
            return Some(self);
        }
        let mut level = Some(self);
        while let Some(node) = level {
            let (k, _, len) = node.parts();
            if k == at_kind && node.parent() == at.parent() {
                a[len - 1] = f(a[len - 1])?;
                break;
            }
            level = node.parent();
        }
        Some(Node::rebuild(kind, a))
    }

    /// Where a place to insert is after `at` was taken out of its list: the
    /// place `at` was in is still a place to insert, before what followed it.
    pub fn slot_after_removal(self, at: Node) -> Option<Node> {
        let gone = at.index();
        self.moved(at, |i| Some(if i > gone { i - 1 } else { i }))
    }

    /// Where the node is after something was put in `at`.
    pub fn after_insert(self, at: Node) -> Node {
        let from = at.index();
        let found = self.moved(at, |i| Some(if i >= from { i + 1 } else { i }));
        found.unwrap_or(self)
    }

    /// Where the node is after `at` was taken out; none if it was in it.
    pub fn after_removal(self, at: Node) -> Option<Node> {
        let gone = at.index();
        self.moved(at, |i| match i.cmp(&gone) {
            std::cmp::Ordering::Equal => None,
            std::cmp::Ordering::Greater => Some(i - 1),
            std::cmp::Ordering::Less => Some(i),
        })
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
