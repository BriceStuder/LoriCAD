use super::tests::{a_button, fresh, made};
use super::*;
use crate::ribbon_overlay::spec::File;

fn total(draft: &Draft) -> usize {
    let file = File {
        format: 1,
        hide: Vec::new(),
        tab: draft.tabs.clone(),
        order: Vec::new(),
    };
    file.refs().len()
}

fn kinds(draft: &Draft, t: usize, p: usize) -> Vec<String> {
    let columns = &draft.tabs[t].panel[p].column;
    columns
        .iter()
        .map(|c| {
            format!("{c:?}")
                .split([' ', '{'])
                .next()
                .unwrap_or("")
                .to_owned()
        })
        .collect()
}

fn home(draft: &Draft) -> usize {
    draft
        .tabs
        .iter()
        .position(|t| t.name == "Home")
        .expect("Home")
}

#[test]
fn a_column_dropped_between_columns_goes_between_them() {
    let mut draft = fresh();
    let t = home(&draft);
    let count = draft.tabs[t].panel[0].column.len();
    let first = draft.tabs[t].panel[0].column[0].clone();
    let total_before = total(&draft);
    // The first column after the third: the slot is the place before the fourth.
    let at = draft
        .move_to_slot(Node::Column(t, 0, 0), Node::Column(t, 0, 3))
        .expect("moved");
    assert_eq!(at, Node::Column(t, 0, 2));
    assert_eq!(draft.tabs[t].panel[0].column[2], first);
    assert_eq!(draft.tabs[t].panel[0].column.len(), count);
    // And to the very end: one past the last.
    let end = draft
        .move_to_slot(at, Node::Column(t, 0, count))
        .expect("moved");
    assert_eq!(end, Node::Column(t, 0, count - 1));
    assert_eq!(total(&draft), total_before);
    let (_, _, problems) = made(&draft);
    assert!(problems.is_empty(), "{problems:?}");
}

#[test]
fn a_button_dropped_between_columns_becomes_a_large_one_and_between_stack_items_a_small_one() {
    let mut draft = fresh();
    let a = draft.add_tab().expect("a tab");
    let panel = draft.add_panel(a.tab()).expect("a panel");
    let stack = draft.add_column(panel, NewColumn::Stack).expect("a stack");
    let one = a_button(&draft, "Home");
    let Node::Column(t, p, c) = stack else {
        panic!()
    };
    draft
        .add_at(&one, Node::Item(t, p, c, 0))
        .expect("into the stack");
    draft
        .add_at(&one, Node::Item(t, p, c, 0))
        .expect("before the first");
    draft
        .add_at(&one, Node::Item(t, p, c, 2))
        .expect("after the last");
    assert_eq!(
        draft.add_at(&one, Node::Item(t, p, c, 1)),
        Err(Refused::StackLimit)
    );
    let large = draft.add_at(&one, Node::Column(t, p, 0)).expect("a column");
    assert_eq!(large, Node::Column(t, p, 0));
    assert!(matches!(
        draft.tabs[t].panel[p].column[0],
        ColumnSpec::Large { .. }
    ));
    // A small button taken out of the stack and dropped between columns is large.
    let big = draft
        .move_to_slot(Node::Item(t, p, 1, 0), Node::Column(t, p, 0))
        .expect("moved");
    assert!(matches!(
        draft.tabs[t].panel[p].column[big.index()],
        ColumnSpec::Large { .. }
    ));
    let (_, _, problems) = made(&draft);
    assert!(problems.is_empty(), "{problems:?}");
}

#[test]
fn a_place_inside_what_is_moved_is_refused_and_a_failed_move_changes_nothing() {
    let mut draft = fresh();
    let t = home(&draft);
    let before = draft.tabs.clone();
    let inside = Node::Column(t, 0, 0);
    assert_eq!(
        draft.move_to_slot(Node::Panel(t, 0), inside),
        Err(Refused::NoRoom)
    );
    // A panel between columns does not go.
    assert_eq!(
        draft.move_to_slot(Node::Panel(t, 1), Node::Column(t, 0, 1)),
        Err(Refused::NoRoom)
    );
    assert_eq!(draft.tabs, before);
}

#[test]
fn tabs_go_between_tabs_built_in_or_not() {
    let mut draft = fresh();
    let built = draft.tabs.len();
    let a = draft.add_tab().expect("a tab");
    let b = draft.add_tab().expect("another");
    let c = draft.add_tab().expect("a third");
    let name = draft.tabs[c.tab()].name.clone();
    let moved = draft.move_to_slot(c, Node::Tab(a.tab())).expect("moved");
    assert_eq!(moved, Node::Tab(built));
    assert_eq!(draft.tabs[built].name, name);
    let first = draft
        .move_to_slot(b, Node::Tab(0))
        .expect("before the first");
    assert_eq!(first, Node::Tab(0));
    let end = draft
        .move_to_slot(moved, Node::Tab(draft.tabs.len()))
        .expect("to the end");
    assert_eq!(end, Node::Tab(draft.tabs.len() - 1));
}

#[test]
fn a_reordered_ribbon_is_written_as_an_order_and_read_back_the_same() {
    let mut draft = fresh();
    assert!(draft.to_file().order.is_empty());
    let first = draft.tabs[0].name.clone();
    let second = draft.tabs[1].name.clone();
    draft
        .move_to_slot(Node::Tab(1), Node::Tab(0))
        .expect("moved");
    assert!(draft.is_changed());
    let file = draft.to_file();
    assert_eq!(file.order[0], second);
    assert_eq!(file.order[1], first);
    let (ribbon, overlay, problems) = made(&draft);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(ribbon.tabs[0].title, second);
    assert_eq!(ribbon.tabs[1].title, first);
    let again = Draft::new(&overlay, &crate::ribbon_def::declared_normal());
    assert_eq!(again.to_file(), file);
    draft
        .move_to_slot(Node::Tab(0), Node::Tab(2))
        .expect("moved back");
    assert!(draft.is_default());
}

#[test]
fn a_control_goes_between_columns_in_its_own_kind_of_place() {
    let mut draft = fresh();
    let a = draft.add_tab().expect("a tab");
    let panel = draft.add_panel(a.tab()).expect("a panel");
    let (t, p) = panel.panel().expect("panel");
    draft
        .add_column(panel, NewColumn::Separator)
        .expect("a column");
    let id = draft
        .cat
        .controls
        .iter()
        .find(|c| c.id == "layer.list")
        .map(|c| c.id)
        .expect("control");
    draft.add_at(id, Node::Column(t, p, 0)).expect("added");
    assert!(draft.mentions().contains(id));
    assert!(!kinds(&draft, t, p).is_empty());
}
