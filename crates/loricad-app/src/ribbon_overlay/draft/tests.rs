use loricad_ui::ribbon::Ribbon;

use super::*;
use crate::ribbon_def::{catalogue, declared_normal, ribbon_for, RibbonContext};
use crate::ribbon_overlay::spec::CellSpec;

/// A button that is in no stack or cell with a control: the first large one on the tab.
fn a_button(draft: &Draft, tab: &str) -> String {
    let tab = draft.tabs.iter().find(|t| t.name == tab).expect("the tab");
    tab.panel
        .iter()
        .flat_map(|p| &p.column)
        .find_map(|c| match c {
            ColumnSpec::Large { item } => Some(item.command().to_owned()),
            _ => None,
        })
        .expect("a large button")
}

fn fresh() -> Draft {
    Draft::new(&Overlay::default(), &declared_normal())
}

/// Where `command` is in the tab called `tab`.
fn locate(draft: &Draft, tab: &str, command: &str) -> Option<Node> {
    let t = draft.tabs.iter().position(|x| x.name == tab)?;
    for (p, panel) in draft.tabs[t].panel.iter().enumerate() {
        for (c, column) in panel.column.iter().enumerate() {
            match column {
                ColumnSpec::Large { item } if item.command() == command => {
                    return Some(Node::Column(t, p, c));
                }
                ColumnSpec::Stack { items } | ColumnSpec::Split { items, .. } => {
                    if let Some(i) = items.iter().position(|i| i.command() == command) {
                        return Some(Node::Item(t, p, c, i));
                    }
                }
                ColumnSpec::Rows { rows } => {
                    for (r, row) in rows.iter().enumerate() {
                        let found = row.iter().position(|x| x.refs().contains(&command));
                        if let Some(i) = found {
                            return Some(Node::Cell(t, p, c, r, i));
                        }
                    }
                }
                _ => {}
            }
        }
    }
    None
}

/// The ribbon the draft's file makes, and the problems in reading it.
fn made(draft: &Draft) -> (Ribbon, Overlay, Vec<String>) {
    let (text, problems) = draft.text(&catalogue());
    let (overlay, more) = Overlay::parse(&text, &catalogue());
    assert!(more.is_empty(), "{more:?}");
    let ribbon = overlay.apply(ribbon_for(RibbonContext::Normal));
    (ribbon, overlay, problems)
}

fn count(ribbon: &Ribbon, command: &str, tab: &str) -> usize {
    let tab = ribbon.tabs.iter().find(|t| t.title == tab);
    let panels = tab.map(|t| t.panels.iter()).into_iter().flatten();
    panels
        .flat_map(|p| p.items().into_iter().chain(p.launcher))
        .filter(|i| i.command == command)
        .count()
}

#[test]
fn the_built_in_ribbon_is_an_empty_file() {
    let draft = fresh();
    assert!(draft.is_default());
    assert!(!draft.is_changed());
    let (_, problems) = draft.text(&catalogue());
    assert!(problems.is_empty(), "{problems:?}");
}

#[test]
fn a_deleted_button_is_gone_and_the_rest_is_as_built() {
    let mut draft = fresh();
    let gone = a_button(&draft, "Home");
    let at = locate(&draft, "Home", &gone).expect("it is on Home");
    draft.delete(at);
    assert!(draft.is_changed());
    let (ribbon, _, problems) = made(&draft);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(count(&ribbon, &gone, "Home"), 0);
    let built = ribbon_for(RibbonContext::Normal);
    let others = |r: &Ribbon| r.items().len();
    assert_eq!(others(&ribbon) + 1, others(&built));
}

#[test]
fn a_button_taken_off_one_tab_stays_on_the_other_that_has_it() {
    let built = ribbon_for(RibbonContext::Normal);
    let tabs: Vec<&str> = built
        .tabs
        .iter()
        .filter(|t| count(&built, "annotate.mtext", t.title) > 0)
        .map(|t| t.title)
        .collect();
    assert!(tabs.len() >= 2, "it is on {tabs:?}");
    let mut draft = fresh();
    let at = locate(&draft, tabs[0], "annotate.mtext").expect("there");
    draft.delete(at);
    let (ribbon, _, _) = made(&draft);
    assert_eq!(count(&ribbon, "annotate.mtext", tabs[0]), 0);
    assert_eq!(count(&ribbon, "annotate.mtext", tabs[1]), 1);
}

#[test]
fn a_draft_made_from_its_own_file_is_the_same_draft() {
    let mut draft = fresh();
    let gone = a_button(&draft, "Home");
    let at = locate(&draft, "Home", &gone).expect("there");
    draft.delete(at);
    let t = draft
        .tabs
        .iter()
        .position(|t| t.name == "Home")
        .expect("Home");
    draft.rename(Node::Panel(t, 0), "Mine").expect("renamed");
    draft.add_tab().expect("a tab");
    let panel = draft.add_panel(draft.tabs.len() - 1).expect("a panel");
    draft
        .add_column(panel, NewColumn::Separator)
        .expect("a column");
    let (_, overlay, _) = made(&draft);
    let again = Draft::new(&overlay, &declared_normal());
    assert_eq!(again.to_file(), draft.to_file());
    assert!(!again.is_changed());
}

#[test]
fn a_deleted_built_in_tab_stays_gone_and_comes_back_when_restored() {
    let mut draft = fresh();
    let t = draft
        .tabs
        .iter()
        .position(|t| t.name == "Annotate")
        .expect("Annotate");
    draft.delete(Node::Tab(t));
    assert_eq!(draft.missing(), ["Annotate"]);
    let (ribbon, _, _) = made(&draft);
    assert!(ribbon.tabs.iter().all(|t| t.title != "Annotate"));
    draft.restore_tab("Annotate");
    assert!(draft.is_default());
    let rank = draft.tabs.iter().position(|t| t.name == "Annotate");
    assert_eq!(rank, Some(t));
}

#[test]
fn the_built_in_tabs_keep_their_names_and_places() {
    let mut draft = fresh();
    assert_eq!(draft.rename(Node::Tab(0), "Mine"), Err(Refused::BuiltIn));
    assert_eq!(draft.shift(Node::Tab(1), false), None);
    let a = draft.add_tab().expect("a tab");
    let b = draft.add_tab().expect("another");
    assert_eq!(draft.shift(b, false), Some(a));
    assert_eq!(draft.rename(a, "Home"), Err(Refused::Taken));
    assert_eq!(draft.rename(a, ""), Err(Refused::Name));
    assert_eq!(draft.rename(a, &"x".repeat(25)), Err(Refused::Name));
}

#[test]
fn copies_are_named_apart_and_controls_are_not_copied() {
    let mut draft = fresh();
    let t = draft
        .tabs
        .iter()
        .position(|t| t.name == "View")
        .expect("View");
    let copy = draft.duplicate(Node::Tab(t)).expect("a copy");
    assert_eq!(draft.tabs[copy.tab()].name, "View 2");
    assert_eq!(draft.duplicate(Node::Tab(0)), Err(Refused::Control));
    let control = locate(&draft, "Home", "layer.list").expect("the layer list");
    assert_eq!(draft.duplicate(control), Err(Refused::Control));
}

#[test]
fn a_pasted_button_goes_where_a_button_goes_and_the_limits_hold() {
    let mut draft = fresh();
    let a = draft.add_tab().expect("a tab");
    let panel = draft.add_panel(a.tab()).expect("a panel");
    let stack = draft.add_column(panel, NewColumn::Stack).expect("a stack");
    let rows = draft.add_column(panel, NewColumn::Rows).expect("rows");
    let one = a_button(&draft, "Home");
    let clip = Clip::Cell(CellSpec::Plain(one.clone()));
    let Node::Column(t, p, s) = stack else {
        panic!()
    };
    for n in 0..3 {
        let at = draft.paste(&clip, stack).expect("room");
        assert_eq!(at, Node::Item(t, p, s, n));
    }
    assert_eq!(draft.paste(&clip, stack), Err(Refused::StackLimit));
    let row = draft.paste(&clip, rows).expect("a row has room");
    assert!(matches!(row, Node::Cell(..)));
    let (text, problems) = draft.text(&catalogue());
    assert!(problems.is_empty(), "{problems:?}");
    assert!(text.contains(&one));
}

#[test]
fn emptying_a_row_takes_the_row_and_the_column_with_it() {
    let mut draft = fresh();
    let (t, p, c) = draft
        .tabs
        .iter()
        .enumerate()
        .flat_map(|(t, tab)| {
            let panels = tab.panel.iter().enumerate();
            panels.flat_map(move |(p, panel)| {
                let columns = panel.column.iter().enumerate();
                columns
                    .filter(|(_, c)| matches!(c, ColumnSpec::Rows { .. }))
                    .map(move |(c, _)| (t, p, c))
            })
        })
        .next()
        .expect("a column of rows");
    let before = draft.tabs[t].panel[p].column.len();
    let ColumnSpec::Rows { rows } = draft.tabs[t].panel[p].column[c].clone() else {
        panic!("rows");
    };
    for _ in 0..rows[0].len() {
        draft.delete(Node::Cell(t, p, c, 0, 0));
    }
    let now = &draft.tabs[t].panel[p].column;
    if rows.len() == 1 {
        assert_eq!(now.len(), before - 1);
    } else {
        let ColumnSpec::Rows { rows: left } = &now[c] else {
            panic!("rows");
        };
        assert_eq!(left.len(), rows.len() - 1);
    }
}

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
