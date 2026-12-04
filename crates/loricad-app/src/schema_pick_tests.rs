//! Picking, editing and erasing a parameter or action in the Block Editor.

use loricad_core::block::{ActionEdit, ActionId, DynamicItem, ParameterEdit, ParameterId};

use super::tests::{add_parameter, add_stretch, drafted, editing_bar};
use crate::schema_pick::SchemaEdit;

const PARAMETER: DynamicItem = DynamicItem::Parameter(ParameterId(1));
const ACTION: DynamicItem = DynamicItem::Action(ActionId(1));

#[test]
fn a_click_picks_an_item_and_a_click_on_an_object_or_nothing_drops_it() {
    let mut state = editing_bar();
    add_parameter(&mut state);
    state.click_schema(Some(PARAMETER));
    assert_eq!(state.schema_pick(), Some(PARAMETER));
    // An object selected next replaces it.
    state.click_schema(None);
    assert_eq!(state.schema_pick(), None);
    // A pick that the schema no longer has reads as none.
    state.click_schema(Some(ACTION));
    assert_eq!(state.schema_pick(), None);
}

#[test]
fn escape_drops_a_pick() {
    let mut state = editing_bar();
    add_parameter(&mut state);
    state.click_schema(Some(PARAMETER));
    // The Cancel command is on offer, and it deselects.
    assert!(state.can_cancel());
    state.cancel();
    assert_eq!(state.schema_pick(), None);
    assert!(!state.can_cancel());
}

#[test]
fn a_pick_only_works_in_the_block_editor() {
    let mut state = crate::state::AppState::new();
    state.click_schema(Some(PARAMETER));
    assert_eq!(state.schema_pick(), None);
}

#[test]
fn a_parameter_is_edited_in_one_undo_step_and_a_bad_name_changes_nothing() {
    let mut state = editing_bar();
    add_parameter(&mut state);
    state.click_schema(Some(PARAMETER));
    state.apply_schema_edit(SchemaEdit::Parameter(
        ParameterId(1),
        ParameterEdit::Name("Width".into()),
    ));
    assert_eq!(drafted(&state).unwrap().parameters[0].name, "Width");
    // The pick follows the id through the rename.
    assert_eq!(state.schema_pick(), Some(PARAMETER));
    state.apply_schema_edit(SchemaEdit::Parameter(
        ParameterId(1),
        ParameterEdit::Name(" ".into()),
    ));
    assert_eq!(drafted(&state).unwrap().parameters[0].name, "Width");
    state.undo();
    assert_eq!(drafted(&state).unwrap().parameters[0].name, "Distance1");
}

#[test]
fn an_action_gets_a_new_multiplier() {
    let mut state = editing_bar();
    add_parameter(&mut state);
    add_stretch(&mut state);
    state.click_schema(Some(ACTION));
    state.apply_schema_edit(SchemaEdit::Action(ActionId(1), ActionEdit::Multiplier(2.0)));
    let schema = drafted(&state).unwrap();
    assert!(matches!(
        schema.actions[0].kind,
        loricad_core::block::DynamicActionKind::Stretch { multiplier, .. } if multiplier == 2.0
    ));
}

#[test]
fn erase_takes_the_picked_action_or_a_parameter_with_its_actions_and_undo_brings_them_back() {
    let mut state = editing_bar();
    add_parameter(&mut state);
    add_stretch(&mut state);
    state.click_schema(Some(ACTION));
    assert!(state.erase_schema_item());
    let schema = drafted(&state).unwrap();
    assert_eq!((schema.parameters.len(), schema.actions.len()), (1, 0));
    assert_eq!(state.schema_pick(), None);
    state.undo();
    assert_eq!(drafted(&state).unwrap().actions.len(), 1);

    state.click_schema(Some(PARAMETER));
    assert!(state.erase_schema_item());
    // Nothing left to make the block dynamic.
    assert_eq!(drafted(&state), None);
    state.undo();
    let schema = drafted(&state).unwrap();
    assert_eq!((schema.parameters.len(), schema.actions.len()), (1, 1));
    // Nothing picked: Erase is for the selection.
    assert!(!state.erase_schema_item());
}

#[test]
fn pressing_a_handle_asks_for_a_place_and_moves_it_in_one_undo_step() {
    use loricad_core::block::{DynamicParameterKind, Handle};
    let mut state = editing_bar();
    add_parameter(&mut state);
    let end_of = |state: &crate::state::AppState| match drafted(state).unwrap().parameters[0].kind {
        DynamicParameterKind::Linear { end, .. } => end,
        _ => panic!("a linear parameter"),
    };
    assert_eq!(end_of(&state), loricad_core::Point::new(4.0, 0.0));
    state.click_schema(Some(PARAMETER));
    state.start_schema_move(PARAMETER, Handle::End);
    state.settle_command();
    assert!(state.command_running());
    state.answer_point(loricad_core::Point::new(7.0, 0.0));
    state.settle_command();
    assert_eq!(end_of(&state), loricad_core::Point::new(7.0, 0.0));
    state.undo();
    assert_eq!(end_of(&state), loricad_core::Point::new(4.0, 0.0));
    // Onto the start there is no length left: nothing moves.
    state.start_schema_move(PARAMETER, Handle::End);
    state.settle_command();
    state.answer_point(loricad_core::Point::new(0.0, 0.0));
    state.settle_command();
    assert_eq!(end_of(&state), loricad_core::Point::new(4.0, 0.0));
}

#[test]
fn a_typed_point_and_a_value_set_edit_the_schema() {
    use loricad_core::block::{DynamicValueSet, Handle};
    let mut state = editing_bar();
    add_parameter(&mut state);
    state.apply_schema_edit(SchemaEdit::Move(
        PARAMETER,
        Handle::End,
        loricad_core::Point::new(5.0, 0.0),
    ));
    let schema = drafted(&state).unwrap();
    assert_eq!(
        schema.handles(PARAMETER)[1].1,
        loricad_core::Point::new(5.0, 0.0)
    );
    state.apply_schema_edit(SchemaEdit::Parameter(
        ParameterId(1),
        ParameterEdit::ValueSet(DynamicValueSet::List(vec![2.0, 8.0])),
    ));
    let set = drafted(&state).unwrap().parameters[0].value_set().clone();
    // The block as drawn (5 long) is kept in the list.
    assert_eq!(set, DynamicValueSet::List(vec![2.0, 5.0, 8.0]));
}
