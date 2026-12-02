//! "+1" numbering from end to end: ticked in the Edit Attributes dialog,
//! kept with the block's definition, offered to the next inserts (in the
//! dialog, at the command line and with `ATTREQ` 0), undone with the
//! insert, kept by the Block Editor.

use loricad_commands::{RemoveEntities, Reply, ValuesButton, Wants};
use loricad_core::block::values_draft::ValuesDraft;
use loricad_core::Entity;

use crate::attribute_flow_tests::{last_insert_values, run, tag_block};
use crate::insert_cmd::insert_block;
use crate::state::AppState;

fn opened(state: &AppState) -> ValuesDraft {
    let ask = state.waiting().expect("the dialog is asked for");
    assert_eq!(ask.wants, Wants::AttributeValuesDialog);
    ask.attribute_values.clone().map(|d| *d).expect("a draft")
}

fn answer(state: &mut AppState, draft: ValuesDraft, button: ValuesButton) {
    state.reply(Reply::AttributeValues(Box::new(draft), button));
    state.settle_command();
    assert!(!state.command_running());
}

/// Whether block "Tag"'s attribute NAME numbers itself.
fn numbered(state: &AppState) -> bool {
    let doc = state.session().document();
    let block = doc.block_named("Tag").expect("block Tag");
    block.attribute_definitions().all(|(_, d)| d.numbered)
}

/// Insert "Tag" and open the dialog on it.
fn insert(state: &mut AppState) -> ValuesDraft {
    run(state, "INSERT", insert_block, &["tag", "10,10"]);
    opened(state)
}

/// "Tag" inserted once more with "P-01" typed and "+1" ticked.
fn numbered_tag_block() -> AppState {
    let mut state = tag_block(&[]);
    let mut draft = insert(&mut state);
    draft.rows[0].set_text("P-01");
    draft.set_numbered(0, true);
    answer(&mut state, draft, ValuesButton::Ok);
    state
}

#[test]
fn ticking_plus_one_keeps_it_with_the_block_and_the_next_insert_takes_the_next_number() {
    let mut state = tag_block(&[]);
    let before = state.session().document().len();
    let mut draft = insert(&mut state);
    assert!(!draft.rows[0].numbered);
    assert_eq!(draft.rows[0].offered, None, "\"n/a\" holds no number");
    draft.rows[0].set_text("P-01");
    draft.set_numbered(0, true);
    assert_eq!(draft.rows[0].text(), "P-01", "a typed value stays");
    answer(&mut state, draft, ValuesButton::Ok);
    assert!(numbered(&state));
    assert_eq!(last_insert_values(&state), ["P-01"]);
    assert_eq!(state.session().document().validate(), Ok(()));

    // One undo takes back the insert and the tick.
    state.undo();
    assert_eq!(state.session().document().len(), before);
    assert!(!numbered(&state));

    let mut state = numbered_tag_block();
    for next in ["P-02", "P-03"] {
        let draft = insert(&mut state);
        assert!(draft.rows[0].numbered);
        assert_eq!(draft.rows[0].text(), next);
        answer(&mut state, draft, ValuesButton::Ok);
        assert_eq!(last_insert_values(&state), [next]);
    }
}

#[test]
fn the_command_line_and_attreq_off_take_the_next_number_too() {
    let mut state = numbered_tag_block();
    state
        .defaults()
        .attribute
        .change(|m| m.dialog_on_insert = false);
    run(&mut state, "INSERT", insert_block, &["tag", "20,10", ""]);
    assert!(!state.command_running());
    assert_eq!(
        last_insert_values(&state),
        ["P-02"],
        "Enter takes the offer"
    );
    state
        .defaults()
        .attribute
        .change(|m| m.prompt_on_insert = false);
    run(&mut state, "INSERT", insert_block, &["tag", "30,10"]);
    assert!(!state.command_running());
    assert_eq!(last_insert_values(&state), ["P-03"]);
}

#[test]
fn unticking_puts_the_default_back_and_is_kept_with_the_block() {
    let mut state = numbered_tag_block();
    let mut draft = insert(&mut state);
    draft.set_numbered(0, false);
    assert_eq!(draft.rows[0].text(), "n/a");
    answer(&mut state, draft, ValuesButton::Ok);
    assert!(!numbered(&state));
    assert_eq!(last_insert_values(&state), ["n/a"]);
    let draft = insert(&mut state);
    assert!(!draft.rows[0].numbered);
    assert_eq!(draft.rows[0].text(), "n/a");
}

#[test]
fn cancel_inserts_the_offer_and_changes_no_tick() {
    let mut state = numbered_tag_block();
    let mut draft = insert(&mut state);
    draft.set_numbered(0, false);
    answer(&mut state, draft, ValuesButton::Cancel);
    assert!(numbered(&state));
    assert_eq!(last_insert_values(&state), ["P-02"]);
}

#[test]
fn the_series_is_the_last_inserts_and_an_erased_one_no_longer_counts() {
    let mut state = numbered_tag_block();
    let mut draft = insert(&mut state);
    draft.rows[0].set_text("Q-10");
    answer(&mut state, draft, ValuesButton::Ok);
    let draft = insert(&mut state);
    assert_eq!(draft.rows[0].text(), "Q-11", "the last insert's series");
    answer(&mut state, draft, ValuesButton::Cancel);
    let q: Vec<_> = state
        .session()
        .document()
        .objects()
        .iter()
        .filter(|o| matches!(&o.entity, Entity::Insert(i) if i.attributes[0].value.display().starts_with('Q')))
        .map(|o| o.id)
        .collect();
    state.perform(RemoveEntities::new(q));
    let draft = insert(&mut state);
    assert_eq!(draft.rows[0].text(), "P-02");
}

#[test]
fn the_block_editor_keeps_the_tick() {
    let state = numbered_tag_block();
    let doc = state.session().document();
    let id = doc.block_named("Tag").expect("block Tag").id;
    let editor = doc.block_editor_document(id).expect("the editor opens");
    let save = doc.block_edit_save(&editor, id).expect("it saves");
    let saved = save.blocks.iter().find(|b| b.id == id).expect("the block");
    assert!(saved.attribute_definitions().all(|(_, d)| d.numbered));
}

#[test]
fn repeat_placement_in_the_palette_places_the_next_one_from_the_ticked_block() {
    use crate::blocks_palette::InsertOptions;
    let mut state = tag_block(&[]);
    let options = InsertOptions {
        repeat: true,
        ..InsertOptions::default()
    };
    state.insert_from_palette(
        "Tag".into(),
        std::sync::Arc::new(std::sync::Mutex::new(options)),
    );
    state.settle_command();
    state.cmd_submit("30,10");
    state.settle_command();
    let mut draft = opened(&state);
    draft.rows[0].set_text("P-01");
    draft.set_numbered(0, true);
    state.reply(Reply::AttributeValues(Box::new(draft), ValuesButton::Ok));
    state.settle_command();
    assert!(numbered(&state));
    state.cmd_submit("40,10");
    state.settle_command();
    let draft = opened(&state);
    assert_eq!(draft.rows[0].text(), "P-02");
    state.reply(Reply::AttributeValues(Box::new(draft), ValuesButton::Ok));
    state.settle_command();
    assert_eq!(last_insert_values(&state), ["P-02"]);
    assert_eq!(state.session().document().validate(), Ok(()));
    state.answer_enter();
    state.settle_command();
    assert!(!state.command_running());
}
