//! Inserting a block with attributes when `ATTDIA` is 1 (the default): the
//! values are typed in the Edit Attributes dialog once the block is placed.

use opendraft_commands::{Reply, Wants};
use opendraft_core::block::values_draft::ValuesDraft;

use crate::attribute_flow_tests::{last_insert_values, run, tag_block};
use crate::insert_cmd::insert_block;
use crate::state::AppState;

/// The draft the dialog opens on; the command is waiting for it.
fn opened(state: &AppState) -> ValuesDraft {
    let ask = state.waiting().expect("the dialog is asked for");
    assert_eq!(ask.wants, Wants::AttributeValuesDialog);
    ask.attribute_values
        .clone()
        .map(|d| *d)
        .expect("it opens on a draft")
}

fn answer(state: &mut AppState, draft: ValuesDraft, accepted: bool) {
    state.reply(Reply::AttributeValues(Box::new(draft), accepted));
    state.settle_command();
}

#[test]
fn the_dialog_opens_after_placement_and_ok_inserts_what_was_typed() {
    let mut state = tag_block(&[]);
    let before = state.session().document().len();
    run(&mut state, "INSERT", insert_block, &["tag", "10,10"]);
    let mut draft = opened(&state);
    assert_eq!(draft.rows.len(), 1);
    assert_eq!(draft.rows[0].text, "n/a", "it starts from the default");
    draft.rows[0].text = "Bob".into();
    answer(&mut state, draft, true);
    assert!(!state.command_running());
    assert_eq!(last_insert_values(&state), ["Bob"]);
    assert_eq!(state.session().document().validate(), Ok(()));
    state.undo();
    assert_eq!(state.session().document().len(), before, "one undo step");
}

#[test]
fn cancel_still_inserts_the_block_with_the_defaults() {
    let mut state = tag_block(&[]);
    let before = state.session().document().len();
    run(&mut state, "INSERT", insert_block, &["tag", "10,10"]);
    let mut draft = opened(&state);
    draft.rows[0].text = "typed, then cancelled".into();
    answer(&mut state, draft, false);
    assert!(!state.command_running());
    assert_eq!(state.session().document().len(), before + 1);
    assert_eq!(last_insert_values(&state), ["n/a"]);
}

#[test]
fn a_verify_attribute_is_not_asked_again_after_the_dialog() {
    let mut state = tag_block(&["V"]);
    run(&mut state, "INSERT", insert_block, &["tag", "10,10"]);
    let mut draft = opened(&state);
    draft.rows[0].text = "checked".into();
    answer(&mut state, draft, true);
    assert!(!state.command_running(), "nothing more is asked");
    assert_eq!(last_insert_values(&state), ["checked"]);
}

#[test]
fn a_block_whose_attributes_are_all_preset_opens_no_dialog() {
    let mut state = tag_block(&["P"]);
    run(&mut state, "INSERT", insert_block, &["tag", "10,10"]);
    assert!(!state.command_running());
    assert_eq!(last_insert_values(&state), ["n/a"]);
}

#[test]
fn attreq_off_opens_no_dialog() {
    let mut state = tag_block(&[]);
    state
        .defaults()
        .attribute
        .change(|m| m.prompt_on_insert = false);
    run(&mut state, "INSERT", insert_block, &["tag", "10,10"]);
    assert!(!state.command_running());
    assert_eq!(last_insert_values(&state), ["n/a"]);
}

#[test]
fn attdia_off_asks_at_the_command_line() {
    let mut state = tag_block(&[]);
    state
        .defaults()
        .attribute
        .change(|m| m.dialog_on_insert = false);
    run(&mut state, "INSERT", insert_block, &["tag", "10,10", "Bob"]);
    assert!(!state.command_running());
    assert_eq!(last_insert_values(&state), ["Bob"]);
}

#[test]
fn esc_while_the_dialog_is_open_inserts_nothing_only_when_the_command_is_cancelled() {
    // Esc in the dialog is its Cancel (the defaults); cancelling the whole
    // command (another command started, the drawing closed) inserts nothing.
    let mut state = tag_block(&[]);
    let before = state.session().document().len();
    run(&mut state, "INSERT", insert_block, &["tag", "10,10"]);
    opened(&state);
    state.cancel_command();
    assert_eq!(state.session().document().len(), before);
}
