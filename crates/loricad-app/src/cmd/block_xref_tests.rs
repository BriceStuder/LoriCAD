//! The commands that ask for a block never offer, list or redefine an
//! external reference.

use loricad_commands::{BlockDialogButton, Reply};
use loricad_core::{Entity, Point};

use super::*;
use crate::state::AppState;
use crate::xref_apply::guard_tests::attached;

fn answer(state: &mut AppState, answers: &[&str]) {
    state.settle_command();
    for text in answers {
        state.cmd_submit(text);
        state.settle_command();
    }
}

fn said(state: &AppState, text: &str) -> bool {
    state.cmdline.log.iter().any(|l| l.contains(text))
}

/// The reference "base" and, selected, a line of the drawing's own.
fn with_a_line() -> AppState {
    let (mut state, _root, _layer) = attached();
    let before: Vec<_> = state
        .session()
        .document()
        .objects()
        .iter()
        .map(|o| o.id)
        .collect();
    state.add_entity(Entity::Line {
        start: Point::new(0.0, 5.0),
        end: Point::new(2.0, 5.0),
    });
    let line = state.session().document().objects().iter().map(|o| o.id);
    let line: Vec<_> = line.filter(|id| !before.contains(id)).collect();
    state.select_ids(line, false);
    state
}

#[test]
fn a_drawing_with_only_a_reference_has_no_blocks_to_list() {
    let (state, root, _layer) = attached();
    let doc = state.session().document();
    assert_eq!(doc.own_blocks().count(), 0);
    assert!(doc.own_block_named("base").is_none());
    assert_eq!(doc.block_named("base").map(|b| b.id), Some(root));
    assert_eq!(list_blocks(doc), ["No blocks are defined in this drawing."]);
}

#[test]
fn block_does_not_redefine_a_reference_by_its_name() {
    let mut state = with_a_line();
    let before = state.session().document().clone();
    state.start_command("BLOCK", define_block);
    answer(&mut state, &["BASE"]);
    assert!(said(&state, NAME_OF_XREF));
    assert!(state.command_running(), "the name is asked again");
    state.cancel_command();
    state.settle_command();
    assert_eq!(state.session().document().blocks(), before.blocks());
}

#[test]
fn the_block_dialog_does_not_redefine_a_reference_by_its_name() {
    let mut state = with_a_line();
    let before = state.session().document().clone();
    state.start_command("BLOCK", crate::block_dialog_cmd::define_block_dialog);
    state.settle_command();
    let ask = state.waiting().expect("the dialog is open");
    let mut draft = ask.block_dialog.clone().expect("a draft");
    draft.name = "base".into();
    state.reply(Reply::BlockDialog(draft, BlockDialogButton::Ok));
    state.settle_command();
    assert!(said(&state, NAME_OF_XREF));
    assert!(state.command_running(), "the dialog is back");
    state.cancel_command();
    state.settle_command();
    assert_eq!(state.session().document().blocks(), before.blocks());
}

#[test]
fn libadd_and_attsync_do_not_find_a_reference_by_its_name() {
    let (mut state, _root, _layer) = attached();
    state.select_ids([], false);
    state.start_command("LIBADD", crate::library_add_cmd::library_add);
    answer(&mut state, &["base"]);
    assert!(said(&state, "Block \"base\" not found."));
    state.cancel_command();
    state.settle_command();
    state.start_command("ATTSYNC", crate::attribute_sync_cmd::sync_attributes);
    answer(&mut state, &["N", "base"]);
    assert!(said(&state, "Block not found."));
}
