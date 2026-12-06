use loricad_core::{Entity, EntityId, Point};

use super::*;
use crate::state::AppState;

fn drawing(count: usize) -> (AppState, Vec<EntityId>) {
    let mut state = AppState::new();
    for i in 0..count {
        state.add_entity(Entity::Line {
            start: Point::new(i as f64, 0.0),
            end: Point::new(i as f64, 1.0),
        });
    }
    let ids = state
        .session()
        .document()
        .objects()
        .iter()
        .map(|o| o.id)
        .collect();
    (state, ids)
}

fn said(state: &AppState, text: &str) -> bool {
    state.cmdline.log.iter().any(|l| l.contains(text))
}

fn groups(state: &AppState) -> Vec<(String, usize, usize)> {
    let doc = state.session().document();
    doc.groups()
        .iter()
        .map(|g| (g.name.clone(), g.entities.len(), g.children.len()))
        .collect()
}

#[test]
fn group_makes_an_unnamed_group_in_one_undo_step() {
    let (mut state, _) = drawing(3);
    state.select_all();
    state.start_command("GROUP", group);
    state.settle_command();
    assert_eq!(groups(&state), vec![("*A1".to_owned(), 3, 0)]);
    assert!(said(&state, "Group *A1 created with 3 objects"));
    state.undo();
    assert!(groups(&state).is_empty());
}

#[test]
fn grouping_a_whole_group_again_nests_it() {
    let (mut state, ids) = drawing(3);
    state.select_ids(ids[..2].iter().copied(), false);
    state.start_command("GROUP", group);
    state.settle_command();
    state.select_all();
    state.start_command("GROUP", group);
    state.settle_command();
    let found = groups(&state);
    assert_eq!(found.len(), 2);
    assert!(found.contains(&("*A2".to_owned(), 1, 1)), "{found:?}");
}

#[test]
fn ungroup_dissolves_the_outer_group_and_keeps_its_child() {
    let (mut state, ids) = drawing(3);
    state.select_ids(ids[..2].iter().copied(), false);
    state.start_command("GROUP", group);
    state.settle_command();
    state.select_all();
    state.start_command("GROUP", group);
    state.settle_command();
    state.start_command("UNGROUP", ungroup);
    state.settle_command();
    state.answer_enter();
    state.settle_command();
    assert_eq!(groups(&state), vec![("*A1".to_owned(), 2, 0)]);
}

#[test]
fn ungroup_with_no_group_in_the_selection_says_so() {
    let (mut state, _) = drawing(2);
    state.select_all();
    state.start_command("UNGROUP", ungroup);
    state.settle_command();
    assert!(said(&state, "contains no group"));
}

#[test]
fn clicks_pick_single_objects_while_groupedit_asks_for_members() {
    let (mut state, ids) = drawing(3);
    state.select_ids(ids[..2].iter().copied(), false);
    state.start_command("GROUP", group);
    state.settle_command();
    state.select_ids(ids.iter().copied(), true);
    state.select_ids([ids[0]], false);
    state.start_command("GROUPEDIT", group_edit);
    state.settle_command();
    state.answer_keyword("Add");
    state.settle_command();
    state.click_select(Some(ids[1]), false);
    assert_eq!(state.selection().len(), 1, "one object, not its group");
}

#[test]
fn removing_a_member_of_a_child_group_is_reported_not_ignored() {
    let (mut state, ids) = drawing(3);
    state.select_ids(ids[..2].iter().copied(), false);
    state.start_command("GROUP", group);
    state.settle_command();
    state.select_all();
    state.start_command("GROUP", group);
    state.settle_command();
    let before = groups(&state);
    state.select_ids(ids.iter().copied(), true);
    state.select_ids([ids[2]], false);
    state.start_command("GROUPEDIT", group_edit);
    state.settle_command();
    state.answer_keyword("Remove");
    state.settle_command();
    // ids[0] belongs to the child group, so the outer group holds it only
    // through that child.
    state.select_ids([ids[0]], false);
    state.answer_enter();
    state.settle_command();
    assert!(said(&state, "direct member"));
    assert_eq!(groups(&state), before);
}

#[test]
fn group_selection_toggle_says_which_way_it_went() {
    let registry = crate::commands::build_registry();
    let mut state = AppState::new();
    let before = state.settings.select_groups;
    registry.execute("group.selection", &mut state).unwrap();
    let word = if before { "off" } else { "on" };
    assert!(said(&state, &format!("Group selection: {word}")));
}
