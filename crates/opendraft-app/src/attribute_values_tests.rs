//! Inserting a block with attributes when `ATTDIA` is 1 (the default): the
//! values are typed in the Edit Attributes dialog once the block is placed.

use opendraft_commands::{Reply, ValuesButton, Wants};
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

fn answer(state: &mut AppState, draft: ValuesDraft, button: ValuesButton) {
    state.reply(Reply::AttributeValues(Box::new(draft), button));
    state.settle_command();
}

#[test]
fn the_dialog_opens_after_placement_and_ok_inserts_what_was_typed() {
    let mut state = tag_block(&[]);
    let before = state.session().document().len();
    run(&mut state, "INSERT", insert_block, &["tag", "10,10"]);
    let mut draft = opened(&state);
    assert_eq!(draft.rows.len(), 1);
    assert_eq!(draft.rows[0].text(), "n/a", "it starts from the default");
    draft.rows[0].set_text("Bob");
    answer(&mut state, draft, ValuesButton::Ok);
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
    draft.rows[0].set_text("typed, then cancelled");
    answer(&mut state, draft, ValuesButton::Cancel);
    assert!(!state.command_running());
    assert_eq!(state.session().document().len(), before + 1);
    assert_eq!(last_insert_values(&state), ["n/a"]);
}

#[test]
fn a_verify_attribute_is_not_asked_again_after_the_dialog() {
    let mut state = tag_block(&["V"]);
    run(&mut state, "INSERT", insert_block, &["tag", "10,10"]);
    let mut draft = opened(&state);
    draft.rows[0].set_text("checked");
    answer(&mut state, draft, ValuesButton::Ok);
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

#[test]
fn the_field_button_puts_a_field_after_the_text_and_comes_back_to_it() {
    use opendraft_core::block::{DataField, FieldText};
    use opendraft_core::drawing_properties::DrawingProperties;
    let mut state = tag_block(&[]);
    state.set_drawing_properties(DrawingProperties {
        title: "Plant room".into(),
        ..DrawingProperties::default()
    });
    run(&mut state, "INSERT", insert_block, &["tag", "10,10"]);
    let mut draft = opened(&state);
    draft.rows[0].set_text("Room: ");
    answer(&mut state, draft, ValuesButton::Field(0));
    assert_eq!(state.waiting().map(|a| a.wants), Some(Wants::FieldDialog));
    state.reply(Reply::Field(Box::new(DataField::variable("Title", ""))));
    state.settle_command();
    let back = opened(&state);
    assert_eq!(back.resume_at, Some(0), "it comes back on that row");
    assert_eq!(back.rows[0].text(), "Room: Plant room", "at the caret");
    answer(&mut state, back, ValuesButton::Ok);
    assert!(!state.command_running());
    assert_eq!(last_insert_values(&state), ["Room: Plant room"]);
    let doc = state.session().document();
    let Some(opendraft_core::Entity::Insert(insert)) = doc.objects().last().map(|o| &o.entity)
    else {
        panic!("an insert")
    };
    assert!(
        matches!(&insert.attributes[0].value, FieldText::Runs(r) if r.len() == 2),
        "text, then a field that still updates"
    );
}

#[test]
fn cancelling_the_field_dialog_comes_back_to_the_form_unchanged() {
    let mut state = tag_block(&[]);
    run(&mut state, "INSERT", insert_block, &["tag", "10,10"]);
    let mut draft = opened(&state);
    draft.rows[0].set_text("typed");
    answer(&mut state, draft, ValuesButton::Field(0));
    state.reply(Reply::Cancel);
    state.settle_command();
    let back = opened(&state);
    assert_eq!(back.rows[0].text(), "typed");
}
