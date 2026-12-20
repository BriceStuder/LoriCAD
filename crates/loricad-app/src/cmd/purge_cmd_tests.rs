use super::*;
use crate::purge_line::purge_prompt;
use crate::state::AppState;
use loricad_core::{Attr, Attributes, Entity, LayerId, Point};

fn line(x1: f64, x2: f64) -> Entity {
    Entity::Line {
        start: Point::new(x1, 0.0),
        end: Point::new(x2, 0.0),
    }
}

fn said(state: &AppState, text: &str) -> bool {
    state.cmdline.log.iter().any(|l| l.contains(text))
}

fn run(state: &mut AppState, purge: Purge) {
    state.start_command("PURGE", move |ed| purge_run(ed, purge));
    state.settle_command();
}

fn linetype_count(state: &AppState) -> usize {
    state.session().document().linetypes().records().len()
}

fn answer(state: &mut AppState, answers: &[&str]) {
    for a in answers {
        state.cmd_submit(a);
        state.settle_command();
    }
}

#[test]
fn purging_everything_named_is_one_undo_step() {
    let mut state = AppState::new();
    state.add_entity(line(0.0, 5.0));
    let before = linetype_count(&state);
    run(&mut state, Purge::default());
    assert!(linetype_count(&state) < before);
    assert_eq!(state.session().document().objects().len(), 1);
    state.undo();
    assert_eq!(linetype_count(&state), before);
}

#[test]
fn unnamed_objects_go_only_when_asked_for() {
    let mut state = AppState::new();
    state.add_entity(line(0.0, 5.0));
    state.add_entity(line(1.0, 1.0));
    run(&mut state, Purge::default());
    assert_eq!(state.session().document().objects().len(), 2);
    run(
        &mut state,
        Purge {
            only: Some(Vec::new()),
            zero_length: true,
            ..Purge::default()
        },
    );
    assert_eq!(state.session().document().objects().len(), 1);
    assert!(said(&state, "Deleting 1 object of zero-length geometry."));
}

#[test]
fn what_a_drawing_uses_is_kept() {
    let mut state = AppState::new();
    let mut attrs = Attributes::on_layer(LayerId::DEFAULT);
    attrs.linetype = Attr::Set(loricad_core::LinetypeId::DASHED);
    state.perform(loricad_commands::AddCopies::new(
        "Add",
        vec![(line(0.0, 5.0), attrs)],
    ));
    run(&mut state, Purge::default());
    let doc = state.session().document();
    assert!(doc.linetypes().named("DASHED").is_some());
    assert!(doc.linetypes().named("DOT").is_none());
    run(&mut state, Purge::default());
    assert!(said(&state, "Nothing to purge."));
}

#[test]
fn purging_chosen_items_leaves_the_rest() {
    let mut state = AppState::new();
    run(
        &mut state,
        Purge {
            only: Some(vec![Item::Linetype(loricad_core::LinetypeId::DOT)]),
            ..Purge::default()
        },
    );
    let doc = state.session().document();
    assert!(doc.linetypes().named("DOT").is_none());
    assert!(doc.linetypes().named("DASHED").is_some());
}

#[test]
fn confirming_each_item_deletes_only_those_answered_yes() {
    let mut state = AppState::new();
    let only = Some(vec![
        Item::Linetype(loricad_core::LinetypeId::DASHED),
        Item::Linetype(loricad_core::LinetypeId::DOT),
        Item::Linetype(loricad_core::LinetypeId::HIDDEN),
    ]);
    run(
        &mut state,
        Purge {
            only,
            confirm: true,
            ..Purge::default()
        },
    );
    answer(&mut state, &["Y", "N", "A"]);
    let doc = state.session().document();
    assert!(doc.linetypes().named("DASHED").is_none());
    assert!(doc.linetypes().named("DOT").is_some(), "answered No");
    assert!(doc.linetypes().named("HIDDEN").is_none(), "All");
    assert!(doc.linetypes().named("CENTER").is_some(), "not offered");
}

#[test]
fn escape_while_confirming_changes_nothing() {
    let mut state = AppState::new();
    let before = linetype_count(&state);
    run(
        &mut state,
        Purge {
            nested: true,
            confirm: true,
            ..Purge::default()
        },
    );
    state.cancel_command();
    assert_eq!(linetype_count(&state), before);
}

#[test]
fn the_command_line_asks_the_kind_then_the_names_then_whether_to_verify() {
    let mut state = AppState::new();
    state.start_command("-PURGE", purge_prompt);
    state.settle_command();
    answer(&mut state, &["LT", "DA*,HID*", "N"]);
    let doc = state.session().document();
    assert!(doc.linetypes().named("DOT").is_some(), "not named");
    assert!(doc.linetypes().named("DASHED").is_none());
    assert!(doc.linetypes().named("DASHDOT").is_none());
    assert!(doc.linetypes().named("HIDDEN").is_none());
    assert!(doc.linetypes().named("CENTER").is_some());
}

#[test]
fn the_command_line_says_why_a_named_item_stays_and_what_it_does_not_have() {
    let mut state = AppState::new();
    state.start_command("-PURGE", purge_prompt);
    state.settle_command();
    answer(&mut state, &["LA", "0"]);
    assert!(said(&state, "\"0\" cannot be purged: Layer 0 is permanent"));
    assert!(said(&state, "Nothing to purge."));

    state.start_command("-PURGE", purge_prompt);
    state.settle_command();
    answer(&mut state, &["R"]);
    assert!(said(&state, "LoriCAD does not store them."));
}

#[test]
fn the_command_line_without_verifying_takes_one_level_and_all_takes_names_only() {
    let mut state = AppState::new();
    state.add_entity(line(1.0, 1.0));
    state.start_command("-PURGE", purge_prompt);
    state.settle_command();
    answer(&mut state, &["A", "N"]);
    assert_eq!(
        state.session().document().objects().len(),
        1,
        "All leaves unnamed objects"
    );
    state.start_command("-PURGE", purge_prompt);
    state.settle_command();
    answer(&mut state, &["Z", "N"]);
    assert!(state.session().document().objects().is_empty());
}

#[test]
fn the_dialog_opens_with_nothing_ticked_and_keeps_ticks_when_it_refreshes() {
    let mut state = AppState::new();
    state.open_purge();
    assert!(!state.command_dialogs.purge.items.is_empty());
    assert!(state.command_dialogs.purge.items.iter().all(|(_, on)| !on));
    assert!(
        !state.command_dialogs.purge.blocked.is_empty(),
        "layer 0 stays, with a reason"
    );
    state.command_dialogs.purge.items[0].1 = true;
    let ticked = state.command_dialogs.purge.items[0].0.item.clone();
    state.refresh_purge();
    let again = state
        .command_dialogs
        .purge
        .items
        .iter()
        .find(|(p, _)| p.item == ticked);
    assert!(again.is_some_and(|(_, on)| *on));
    assert_eq!(
        state
            .command_dialogs
            .purge
            .items
            .iter()
            .filter(|(_, on)| *on)
            .count(),
        1
    );
}

#[test]
fn a_block_has_a_picture_and_an_unknown_one_does_not() {
    let mut state = AppState::new();
    state.add_entity(line(0.0, 5.0));
    state.select_all();
    state.start_command("BLOCK", crate::block_cmd::define_block);
    state.settle_command();
    answer(&mut state, &["Tick", "0,0"]);
    let doc = state.session().document();
    let id = doc.blocks()[0].id;
    let picture = block_picture(doc, id);
    assert!(picture.is_some_and(|p| p.width > 0 && p.height > 0));
    assert!(block_picture(doc, loricad_core::BlockId(9_999)).is_none());
}

#[test]
fn a_block_picture_shows_parts_on_a_layer_switched_off_or_frozen() {
    let mut state = AppState::new();
    state.add_entity(line(0.0, 5.0));
    state.select_all();
    state.start_command("BLOCK", crate::block_cmd::define_block);
    state.settle_command();
    answer(&mut state, &["Tick", "0,0"]);
    let doc = state.session().document();
    let id = doc.blocks()[0].id;
    let shown = block_picture(doc, id).map(|p| p.rgba);
    for hide in [
        |l: &mut loricad_core::Layer| l.on = false,
        |l: &mut loricad_core::Layer| l.frozen = true,
        |l: &mut loricad_core::Layer| l.frozen_in_model = true,
    ] {
        let mut copy = doc.clone();
        for layer in doc.layers() {
            let mut hidden = layer.clone();
            hide(&mut hidden);
            copy.replace_layer(hidden);
        }
        assert_eq!(block_picture(&copy, id).map(|p| p.rgba), shown);
    }
}

#[test]
fn a_block_picture_is_the_same_while_a_layout_is_shown() {
    let mut state = AppState::new();
    state.add_entity(line(0.0, 5.0));
    state.select_all();
    state.start_command("BLOCK", crate::block_cmd::define_block);
    state.settle_command();
    answer(&mut state, &["Tick", "0,0"]);
    let mut doc = state.session().document().clone();
    let id = doc.blocks()[0].id;
    doc.set_active_layout(None);
    let in_model = block_picture(&doc, id).map(|p| p.rgba);
    let blank = loricad_canvas::preview::blank().rgba;
    assert!(in_model.as_ref().is_some_and(|p| *p != blank));
    doc.set_active_layout(Some(loricad_core::LayoutId(1)));
    // Not `assert_eq!`: a failure would print every pixel.
    assert!(block_picture(&doc, id).map(|p| p.rgba) == in_model);
}

/// A drawing with the reference "plan", inserted nowhere, whose layer
/// "plan|Murs" holds its one line.
fn unreferenced_xref(state: &mut AppState) {
    use loricad_core::{
        BlockDef, BlockEntity, BlockObjectId, Layer, XrefDef, XrefKind, XrefLayer, XrefPathType,
    };
    let mut doc = state.session().document().clone();
    let walls = doc.allocate_layer_id();
    doc.push_layer(Layer::new(walls, "plan|Murs"));
    let id = doc.allocate_block_id();
    doc.push_block(std::sync::Arc::new(BlockDef {
        id,
        name: "plan".to_owned(),
        base: Point::default(),
        description: String::new(),
        unit: Default::default(),
        entities: vec![BlockEntity::new(
            BlockObjectId(0),
            line(0.0, 5.0),
            Attributes::on_layer(walls),
        )],
        dynamic: None,
    }));
    doc.push_xref(XrefDef {
        block: id,
        path: "plan.dwg".to_owned(),
        path_type: XrefPathType::Relative,
        kind: XrefKind::Attach,
        unloaded: false,
        stamp: None,
        layers: vec![XrefLayer {
            source: "Murs".to_owned(),
            layer: walls,
        }],
        blocks: Vec::new(),
        clip: None,
        report: Default::default(),
    });
    let active = state.active;
    state.docs[active].session = loricad_commands::Session::with_document(doc);
}

#[test]
fn the_command_line_detaches_a_reference_inserted_nowhere_with_its_layers() {
    let mut state = AppState::new();
    unreferenced_xref(&mut state);
    state.start_command("-PURGE", purge_prompt);
    state.settle_command();
    answer(&mut state, &["X", "*", "N"]);
    let doc = state.session().document();
    assert!(doc.xrefs().is_empty());
    assert!(doc.blocks().is_empty());
    assert!(!doc.layers().iter().any(|l| l.name == "plan|Murs"));
    assert!(said(&state, "Detaching external reference \"plan\"."));
    state.undo();
    let doc = state.session().document();
    assert_eq!(doc.xrefs().len(), 1);
    assert!(doc.layers().iter().any(|l| l.name == "plan|Murs"));
}

#[test]
fn purging_blocks_leaves_references_and_purging_all_takes_them() {
    let mut state = AppState::new();
    unreferenced_xref(&mut state);
    state.start_command("-PURGE", purge_prompt);
    state.settle_command();
    answer(&mut state, &["B", "*", "N"]);
    assert_eq!(state.session().document().xrefs().len(), 1);
    run(&mut state, Purge::default());
    assert!(state.session().document().xrefs().is_empty());
}
