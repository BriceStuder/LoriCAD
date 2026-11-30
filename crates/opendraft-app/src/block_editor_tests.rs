use opendraft_core::Point;

use super::*;
use crate::block_cmd::define_block;
use crate::files::Choice;

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn submit_all(state: &mut AppState, answers: &[&str]) {
    for answer in answers {
        state.cmd_submit(answer);
        state.settle_command();
    }
}

/// A drawing with block "Box" (a 2 by 1 rectangle, base point at its lower
/// left corner, (10, 10)), converted to one reference, which is selected.
fn with_box() -> AppState {
    let mut state = AppState::new();
    state.add_entity(Entity::Rectangle {
        min: p(10.0, 10.0),
        max: p(12.0, 11.0),
    });
    state.select_all();
    state.start_command("BLOCK", define_block);
    state.settle_command();
    submit_all(&mut state, &["Box", "10,10"]);
    state.select_all();
    state
}

fn reference_bounds(state: &AppState) -> opendraft_core::Bounds {
    let doc = &state.docs[state.active];
    doc.drawing().document().objects()[0].entity.bounds()
}

fn said(state: &AppState, text: &str) -> bool {
    state.cmdline.log.iter().any(|l| l.contains(text))
}

#[test]
fn bedit_on_a_selected_reference_shows_the_block_at_the_origin() {
    let mut state = with_box();
    state.bedit();
    assert!(state.in_block_editor());
    let doc = &state.docs[state.active];
    assert_eq!(doc.session.document().len(), 1);
    let b = doc.session.document().objects()[0].entity.bounds();
    assert_eq!((b.min, b.max), (p(0.0, 0.0), p(2.0, 1.0)));
    assert!(doc.selection.is_empty());
    assert!(doc.tab_title().ends_with("Block Editor: Box"));
}

#[test]
fn bsave_redefines_the_block_in_the_drawing_and_bclose_puts_the_drawing_back() {
    let mut state = with_box();
    let before = reference_bounds(&state);
    state.bedit();
    state.add_entity(Entity::Line {
        start: p(0.0, 0.0),
        end: p(5.0, 0.0),
    });
    assert_eq!(reference_bounds(&state), before, "not saved yet");
    assert!(state.bsave());
    assert!(said(&state, "Block \"Box\" saved."));
    assert!(state.in_block_editor(), "BSAVE keeps editing");
    assert!((reference_bounds(&state).max.x - 15.0).abs() < 1e-9);

    state.bclose();
    assert!(!state.in_block_editor(), "nothing unsaved: closes at once");
    let doc = &state.docs[state.active];
    assert_eq!(doc.selection.len(), 1, "the selection comes back");
    assert_eq!(doc.session.document().validate(), Ok(()));
    assert_eq!(state.undo().as_deref(), Some("Save block Box"));
    assert_eq!(reference_bounds(&state), before);
}

#[test]
fn saving_keeps_the_ids_of_the_blocks_objects_and_gives_a_new_one_its_own() {
    let mut state = with_box();
    let block_ids = |state: &AppState| -> Vec<u64> {
        let doc = state.docs[state.active].drawing().document();
        doc.blocks()[0].entities.iter().map(|e| e.id.0).collect()
    };
    assert_eq!(block_ids(&state), [0]);
    state.bedit();
    state.add_entity(Entity::Line {
        start: p(0.0, 0.0),
        end: p(5.0, 0.0),
    });
    assert!(state.bsave());
    let saved = block_ids(&state);
    assert_eq!(saved.len(), 2);
    assert_eq!(saved[0], 0, "the rectangle keeps its id");
    assert_ne!(saved[0], saved[1], "the line has one of its own");
    // Editing again and saving with nothing changed leaves every id alone.
    state.bclose();
    state.bedit();
    state.bsave();
    assert_eq!(block_ids(&state), saved);
    assert_eq!(
        state.docs[state.active].drawing().document().validate(),
        Ok(())
    );
}

#[test]
fn bclose_asks_about_unsaved_changes_and_can_discard_them() {
    let mut state = with_box();
    let before = reference_bounds(&state);
    state.bedit();
    state.add_entity(Entity::Circle {
        center: p(0.0, 0.0),
        radius: 9.0,
    });
    state.bclose();
    assert!(state.in_block_editor(), "it waits for the answer");
    assert!(
        state.docs[state.active]
            .block_edit
            .as_ref()
            .unwrap()
            .closing
    );
    state.answer_block_close(Choice::Cancel);
    assert!(state.in_block_editor(), "Cancel stays in the Block Editor");
    assert!(
        !state.docs[state.active]
            .block_edit
            .as_ref()
            .unwrap()
            .closing
    );
    state.bclose();
    state.answer_block_close(Choice::Discard);
    assert!(!state.in_block_editor());
    assert_eq!(reference_bounds(&state), before);
}

#[test]
fn bclose_can_save_on_the_way_out() {
    let mut state = with_box();
    state.bedit();
    state.add_entity(Entity::Circle {
        center: p(0.0, 0.0),
        radius: 9.0,
    });
    state.bclose();
    state.answer_block_close(Choice::Save);
    assert!(!state.in_block_editor());
    assert!((reference_bounds(&state).min.x - 1.0).abs() < 1e-9);
}

#[test]
fn without_a_selection_bedit_asks_which_block() {
    let mut state = with_box();
    state.docs[state.active].selection.clear();
    state.bedit();
    state.settle_command();
    assert!(state.cmd_prompt().text.starts_with("Enter block name"));
    state.answer_keyword("Box");
    state.settle_command();
    assert!(state.in_block_editor());
}

#[test]
fn a_drawing_with_unsaved_block_changes_does_not_close() {
    let mut state = with_box();
    state.new_document();
    state.active = 0;
    state.bedit();
    state.add_entity(Entity::Circle {
        center: p(0.0, 0.0),
        radius: 9.0,
    });
    state.request_close(0);
    assert_eq!(state.docs.len(), 2);
    assert!(state.confirm.is_none());
    assert!(state.docs[0].block_edit.as_ref().unwrap().closing);
    assert!(!state.try_exit());
}

#[test]
fn the_block_editor_draws_on_layer_0_and_gives_the_drawing_its_layer_back() {
    use opendraft_core::LayerId;
    let mut state = with_box();
    let walls = state.new_layer();
    state.set_current_layer(walls);
    state.bedit();
    let current = |state: &AppState| state.docs[state.active].session.document().current_layer();
    assert_eq!(current(&state), LayerId::DEFAULT);
    // Choosing another layer in the editor, then saving and closing, leaves
    // the drawing's current layer as it was.
    let other = state.new_layer();
    state.set_current_layer(other);
    state.close_block_editor(true);
    assert!(!state.in_block_editor());
    assert_eq!(current(&state), walls);
}

/// `with_box`, with a current layer "Walls" and layer 0 changed by `change`.
fn with_layer_0(
    change: impl Fn(&mut opendraft_core::Layer),
) -> (AppState, opendraft_core::LayerId) {
    use opendraft_core::LayerId;
    let mut state = with_box();
    let walls = state.new_layer();
    state.set_current_layer(walls);
    let mut zero = state
        .session()
        .document()
        .layer(LayerId::DEFAULT)
        .unwrap()
        .clone();
    change(&mut zero);
    state.perform(opendraft_commands::ModifyLayers::new("Layers", vec![zero]));
    (state, walls)
}

/// Open the Block Editor on "Box" (its reference may not be selectable).
fn edit_box(state: &mut AppState) {
    let id = state.session().document().blocks()[0].id;
    state.open_block_editor(id);
    assert!(state.in_block_editor());
}

fn layer_0(state: &AppState) -> opendraft_core::Layer {
    let document = state.docs[state.active].session.document();
    document
        .layer(opendraft_core::LayerId::DEFAULT)
        .unwrap()
        .clone()
}

#[test]
fn layer_0_turned_off_is_on_in_the_block_editor_and_off_again_after() {
    use opendraft_core::LayerId;
    for save in [true, false] {
        let (mut state, walls) = with_layer_0(|l| l.on = false);
        edit_box(&mut state);
        assert!(layer_0(&state).on);
        let current = state.session().document().current_layer();
        assert_eq!(current, LayerId::DEFAULT);
        state.close_block_editor(save);
        assert!(!layer_0(&state).on);
        assert_eq!(state.session().document().current_layer(), walls);
    }
}

#[test]
fn layer_0_frozen_leaves_the_current_layer_in_the_block_editor() {
    let (mut state, walls) = with_layer_0(|l| l.frozen = true);
    edit_box(&mut state);
    assert_eq!(state.session().document().current_layer(), walls);
    assert!(layer_0(&state).frozen);
}

#[test]
fn layer_0_locked_is_current_and_stays_locked() {
    use opendraft_core::LayerId;
    let (mut state, _) = with_layer_0(|l| l.locked = true);
    edit_box(&mut state);
    assert_eq!(state.session().document().current_layer(), LayerId::DEFAULT);
    assert!(layer_0(&state).locked);
}
