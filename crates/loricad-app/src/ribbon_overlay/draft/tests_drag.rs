use super::tests::{a_button, fresh, locate, made};
use super::*;
use crate::ribbon_overlay::spec::File;

/// How many buttons and controls the tree names, with repeats.
fn total(draft: &Draft) -> usize {
    let file = File {
        format: 1,
        hide: Vec::new(),
        tab: draft.tabs.clone(),
        order: Vec::new(),
    };
    file.refs().len()
}

fn checked(draft: &Draft) {
    let (_, _, problems) = made(draft);
    assert!(problems.is_empty(), "{problems:?}");
}

#[test]
fn a_node_is_not_dropped_on_itself_or_inside_itself() {
    let mut draft = fresh();
    let before = draft.tabs.clone();
    assert_eq!(
        draft.move_to(Node::Panel(0, 0), Node::Panel(0, 0)),
        Err(Refused::NoRoom)
    );
    assert_eq!(
        draft.move_to(Node::Panel(0, 0), Node::Column(0, 0, 0)),
        Err(Refused::NoRoom)
    );
    assert_eq!(draft.tabs, before);
}

#[test]
fn a_panel_moves_before_or_after_by_where_it_is_dropped() {
    let mut draft = fresh();
    let t = draft
        .tabs
        .iter()
        .position(|t| t.name == "Home")
        .expect("Home");
    let names =
        |d: &Draft| -> Vec<String> { d.tabs[t].panel.iter().map(|p| p.name.clone()).collect() };
    let before = names(&draft);
    let total_before = total(&draft);
    // A panel dropped on a tab goes to its end.
    let moved = draft
        .move_to(Node::Panel(t, 0), Node::Tab(t))
        .expect("moved");
    assert_eq!(moved, Node::Panel(t, before.len() - 1));
    assert_eq!(names(&draft)[before.len() - 1], before[0]);
    assert_eq!(names(&draft)[0], before[1]);
    assert_eq!(total(&draft), total_before);
    checked(&draft);
}

#[test]
fn a_button_moves_between_panels_and_what_it_left_is_not_lost() {
    let mut draft = fresh();
    let one = a_button(&draft, "Home");
    let at = locate(&draft, "Home", &one).expect("there");
    let total_before = total(&draft);
    let last = draft.tabs[at.tab()].panel.len() - 1;
    let moved = draft
        .move_to(at, Node::Panel(at.tab(), last))
        .expect("moved");
    assert!(matches!(moved, Node::Column(..)), "{moved:?}");
    assert_eq!(total(&draft), total_before);
    checked(&draft);
}

#[test]
fn the_last_button_of_a_stack_dropped_elsewhere_takes_the_stack_with_it() {
    let mut draft = fresh();
    let a = draft.add_tab().expect("a tab");
    let panel = draft.add_panel(a.tab()).expect("a panel");
    let stack = draft.add_column(panel, NewColumn::Stack).expect("a stack");
    let other = draft.add_column(panel, NewColumn::Stack).expect("another");
    let one = a_button(&draft, "Home");
    let item = draft.add_command(stack, &one).expect("added");
    let Node::Column(t, p, _) = panel
        .panel()
        .map_or(Node::Tab(0), |(t, p)| Node::Column(t, p, 0))
    else {
        panic!()
    };
    let columns = draft.tabs[t].panel[p].column.len();
    let moved = draft.move_to(item, other).expect("moved");
    assert_eq!(draft.tabs[t].panel[p].column.len(), columns - 1);
    assert!(matches!(moved, Node::Item(..)), "{moved:?}");
    checked(&draft);
}

#[test]
fn tabs_reorder_built_in_ones_too() {
    let mut draft = fresh();
    let a = draft.add_tab().expect("a tab");
    let b = draft.add_tab().expect("another");
    assert_eq!(draft.move_to(b, a), Ok(a));
    let name = draft.tabs[0].name.clone();
    assert_eq!(draft.move_to(Node::Tab(0), a), Ok(a));
    assert_ne!(draft.tabs[0].name, name);
    assert_eq!(draft.tabs[a.tab()].name, name);
    assert_eq!(
        draft.move_to(Node::Tab(0), Node::Tab(99)),
        Err(Refused::NoRoom)
    );
}

#[test]
fn a_move_that_cannot_be_made_leaves_the_draft_as_it_was() {
    let mut draft = fresh();
    let one = a_button(&draft, "Home");
    let at = locate(&draft, "Home", &one).expect("there");
    let before = draft.tabs.clone();
    // A button cannot be dropped on a tab with no panel to hold it.
    let a = draft.add_tab().expect("a tab");
    let before_add = {
        let mut kept = before.clone();
        kept.push(draft.tabs[a.tab()].clone());
        kept
    };
    assert_eq!(draft.move_to(at, a), Err(Refused::NoRoom));
    assert_eq!(draft.tabs, before_add);
}
