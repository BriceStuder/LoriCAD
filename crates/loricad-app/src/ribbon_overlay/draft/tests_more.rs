use super::tests::{a_button, count, fresh, locate, made};
use super::*;
use crate::ribbon_def::catalogue;

#[test]
fn a_deleted_button_comes_back_where_it_is_added_and_is_no_longer_hidden() {
    let mut draft = fresh();
    let gone = a_button(&draft, "Home");
    let at = locate(&draft, "Home", &gone).expect("it is on Home");
    draft.delete(at);
    assert!(draft.to_file().hide.contains(&gone));
    assert!(!draft.mentions().contains(&gone));
    let t = at.tab();
    let added = draft.add_command(Node::Panel(t, 1), &gone).expect("added");
    assert!(matches!(added, Node::Column(..)));
    assert!(draft.mentions().contains(&gone));
    let (ribbon, _, problems) = made(&draft);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(count(&ribbon, &gone, "Home"), 1);
}

#[test]
fn a_button_added_to_a_stack_or_a_row_is_a_button_there() {
    let mut draft = fresh();
    let a = draft.add_tab().expect("a tab");
    let panel = draft.add_panel(a.tab()).expect("a panel");
    let stack = draft.add_column(panel, NewColumn::Stack).expect("a stack");
    let rows = draft.add_column(panel, NewColumn::Rows).expect("rows");
    let one = a_button(&draft, "Home");
    assert!(matches!(draft.add_command(stack, &one), Ok(Node::Item(..))));
    assert!(matches!(draft.add_command(rows, &one), Ok(Node::Cell(..))));
    assert!(matches!(
        draft.add_command(Node::Tab(a.tab()), &one),
        Ok(Node::Column(..))
    ));
    assert_eq!(draft.add_command(stack, "no.such"), Err(Refused::NoRoom));
}

#[test]
fn a_control_taken_out_goes_back_in_its_own_kind_of_place() {
    let mut draft = fresh();
    let at = locate(&draft, "Home", "layer.list").expect("the layer list");
    draft.delete(at);
    assert!(!draft.mentions().contains("layer.list"));
    let panel = Node::Panel(at.tab(), at.panel().map_or(0, |(_, p)| p));
    draft.add_command(panel, "layer.list").expect("added");
    assert!(draft.mentions().contains("layer.list"));
    let (_, problems) = draft.text(&catalogue());
    assert!(problems.is_empty(), "{problems:?}");
}

#[test]
fn a_label_and_an_icon_are_set_and_taken_off_again() {
    let mut draft = fresh();
    let one = a_button(&draft, "Home");
    let at = locate(&draft, "Home", &one).expect("there");
    let base = draft.props(at).expect("properties");
    assert_eq!(base.kind, Kind::Button);
    assert!(base.label.is_empty() && !base.default_label.is_empty());
    draft.set_label(at, "Mine").expect("label");
    draft.set_icon(at, Some("DRAW_LINE")).expect("icon");
    assert_eq!(
        draft.set_icon(at, Some("NO_SUCH_ICON")),
        Err(Refused::NoRoom)
    );
    assert_eq!(draft.set_label(at, &"x".repeat(25)), Err(Refused::Name));
    let (ribbon, _, problems) = made(&draft);
    assert!(problems.is_empty(), "{problems:?}");
    let tab = ribbon
        .tabs
        .iter()
        .find(|t| t.title == "Home")
        .expect("Home");
    let found = tab
        .panels
        .iter()
        .flat_map(|p| p.items())
        .find(|i| i.command == one);
    assert_eq!(found.map(|i| i.label), Some("Mine"));
    draft.set_label(at, "").expect("label off");
    draft.set_icon(at, None).expect("icon off");
    assert!(draft.is_default());
}

#[test]
fn a_cell_shows_its_icon_alone_and_a_dropdown_takes_a_label() {
    let mut draft = fresh();
    let cell = locate(&draft, "Home", "modify.erase").expect("a cell");
    assert!(matches!(cell, Node::Cell(..)));
    let was = draft.props(cell).expect("properties").kind;
    assert!(matches!(was, Kind::Cell { .. }));
    draft.set_icon_only(cell, true).expect("icon only");
    assert_eq!(
        draft.props(cell).expect("properties").kind,
        Kind::Cell { icon_only: true }
    );
    draft.set_icon_only(cell, false).expect("label back");
    let back = draft.props(cell).expect("properties").kind;
    assert_eq!(back, Kind::Cell { icon_only: false });
    let t = cell.tab();
    let split = draft.tabs[t]
        .panel
        .iter()
        .enumerate()
        .find_map(|(p, panel)| {
            let at = panel
                .column
                .iter()
                .position(|c| matches!(c, ColumnSpec::Split { .. }));
            at.map(|c| Node::Column(t, p, c))
        });
    let split = split.expect("a dropdown column on Home");
    assert_eq!(draft.props(split).expect("properties").kind, Kind::Dropdown);
    draft.set_label(split, "Pick").expect("label");
    let (_, _, problems) = made(&draft);
    assert!(problems.is_empty(), "{problems:?}");
}

#[test]
fn a_large_button_goes_small_and_back_and_the_ribbon_still_reads_it() {
    let mut draft = fresh();
    let one = a_button(&draft, "Home");
    let at = locate(&draft, "Home", &one).expect("there");
    assert_eq!(draft.large(at), Some(true));
    let small = draft.set_size(at, false).expect("small");
    assert_eq!(draft.large(small), Some(false));
    assert_eq!(draft.set_size(small, false), Ok(small));
    let (ribbon, _, problems) = made(&draft);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(count(&ribbon, &one, "Home"), 1);
    let large = draft.set_size(small, true).expect("large");
    assert_eq!(draft.large(large), Some(true));
    assert_eq!(draft.props(large).expect("props").large, Some(true));
    let (_, problems) = draft.text(&catalogue());
    assert!(problems.is_empty(), "{problems:?}");
}

#[test]
fn a_large_dropdown_goes_small_and_a_small_one_large() {
    let mut draft = fresh();
    let t = draft
        .tabs
        .iter()
        .position(|t| t.name == "Home")
        .expect("Home");
    let split = draft.tabs[t]
        .panel
        .iter()
        .enumerate()
        .find_map(|(p, panel)| {
            let at = panel
                .column
                .iter()
                .position(|c| matches!(c, ColumnSpec::Split { .. }));
            at.map(|c| Node::Column(t, p, c))
        });
    let split = split.expect("a dropdown column");
    let small = draft.set_size(split, false).expect("small");
    assert!(matches!(small, Node::Cell(..)));
    let (_, _, problems) = made(&draft);
    assert!(problems.is_empty(), "{problems:?}");
    let back = draft.set_size(small, true).expect("large");
    assert!(matches!(
        draft.tabs[t].panel[back.panel().map_or(0, |x| x.1)].column[match back {
            Node::Column(_, _, c) => c,
            _ => 0,
        }],
        ColumnSpec::Split { .. }
    ));
}

#[test]
fn a_button_from_the_middle_of_a_stack_is_large_after_it_and_what_cannot_be_sized_is_refused() {
    let mut draft = fresh();
    let a = draft.add_tab().expect("a tab");
    let panel = draft.add_panel(a.tab()).expect("a panel");
    let stack = draft.add_column(panel, NewColumn::Stack).expect("a stack");
    let one = a_button(&draft, "Home");
    for _ in 0..3 {
        draft.add_command(stack, &one).expect("added");
    }
    let Node::Column(t, p, c) = stack else {
        panic!()
    };
    let large = draft.set_size(Node::Item(t, p, c, 1), true).expect("large");
    assert_eq!(large, Node::Column(t, p, c + 1));
    let first = draft.set_size(Node::Item(t, p, c, 0), true).expect("large");
    assert_eq!(first, Node::Column(t, p, c));
    assert_eq!(
        draft.set_size(Node::Panel(t, p), true),
        Err(Refused::NoRoom)
    );
    let separator = draft.add_separator(Node::Panel(t, p)).expect("separator");
    assert_eq!(draft.large(separator), None);
}
