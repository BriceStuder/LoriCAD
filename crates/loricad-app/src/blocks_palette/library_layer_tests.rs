//! Placing library blocks on the layer of their folder.

use std::sync::{Arc, Mutex};

use loricad_content::blocks_payload::BlockUuid;
use loricad_content::library::{BlockInfo, FolderLayer, LayerLinetype};
use loricad_core::{Color, Entity, Lineweight};

use super::library_tests::{info, inserts};
use super::{library_layer, lists, place_from_library, InsertOptions};
use crate::library_add_cmd::library_add;
use crate::library_cmd_tests::drawing_with_box;
use crate::state::AppState;

/// A library with block "Box" in the folder Water, whose layer is Pipes:
/// blue, 0.50 mm and in a linetype no drawing has.
fn library_with_layer(dir: &std::path::Path) -> (AppState, BlockUuid) {
    let mut library = drawing_with_box(dir, 2.0);
    library.start_command("LIBADD", library_add);
    library.settle_command();
    for answer in ["Box", ""] {
        library.cmd_submit(answer);
        library.settle_command();
    }
    let layer = FolderLayer {
        name: "Pipes".into(),
        color: Some([0, 0, 255]),
        lineweight: 50,
        linetype: Some(LayerLinetype {
            name: "WATERLINE".into(),
            description: String::new(),
            pattern: vec![4.0, -2.0],
            metric: true,
        }),
    };
    let id = library
        .defaults()
        .library
        .with(|lib| {
            let id = lib.blocks()[0].id;
            lib.move_block(id, "Water").expect("moves");
            lib.set_folder_layer("Water", Some(&layer)).expect("sets");
            id
        })
        .expect("library opens");
    let mut state = AppState::new();
    state.set_defaults(Arc::clone(library.defaults()));
    (state, id)
}

/// The names of the layers the inserts are on.
fn insert_layers(state: &AppState) -> Vec<String> {
    let doc = state.session().document();
    doc.objects()
        .iter()
        .filter(|o| matches!(o.entity, Entity::Insert(_)))
        .filter_map(|o| doc.layer(o.attrs.layer).map(|l| l.name.clone()))
        .collect()
}

fn submit(state: &mut AppState, answers: &[&str]) {
    for answer in answers {
        state.cmd_submit(answer);
        state.settle_command();
    }
}

#[test]
fn library_layer_puts_the_block_on_its_folders_layer_made_in_the_same_undo_step() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut state, id) = library_with_layer(dir.path());
    let current = state.session().document().current_layer();
    let live = Arc::new(Mutex::new(InsertOptions {
        library_layer: true,
        repeat: true,
        ..InsertOptions::default()
    }));
    state.start_command("INSERT", move |ed| place_from_library(ed, id, live));
    state.settle_command();
    submit(&mut state, &["0,0", "10,0"]);
    state.answer_enter();
    state.settle_command();
    assert_eq!(insert_layers(&state), ["Pipes", "Pipes"]);
    let doc = state.session().document();
    assert_eq!(doc.current_layer(), current);
    let layer = library_layer::named(doc, "Pipes").expect("made");
    assert_eq!(layer.color, Color::Rgb(0, 0, 255));
    assert_eq!(layer.lineweight, Lineweight(50));
    let linetype = doc.linetypes().get(layer.linetype).expect("loaded");
    assert_eq!(linetype.name, "WATERLINE");

    state.undo();
    assert_eq!(insert_layers(&state), ["Pipes"]);
    state.undo();
    let doc = state.session().document();
    assert_eq!(inserts(&state), 0);
    assert!(library_layer::named(doc, "Pipes").is_none());
    assert!(doc.linetypes().named("WATERLINE").is_none());
    state.redo();
    assert_eq!(insert_layers(&state), ["Pipes"]);
}

#[test]
fn a_layer_the_drawing_has_is_used_as_it_is_and_one_that_is_off_is_said() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut state, id) = library_with_layer(dir.path());
    state.add_layer_named("PIPES");
    let layer = library_layer::named(state.session().document(), "Pipes")
        .expect("there")
        .id;
    state.toggle_layer(layer, crate::layers::LayerFlag::On);
    let live = Arc::new(Mutex::new(InsertOptions {
        library_layer: true,
        ..InsertOptions::default()
    }));
    state.start_command("INSERT", move |ed| place_from_library(ed, id, live));
    state.settle_command();
    submit(&mut state, &["0,0"]);
    assert_eq!(insert_layers(&state), ["PIPES"]);
    let doc = state.session().document();
    assert_eq!(doc.layer(layer).map(|l| l.color), Some(Color::Foreground));
    let log = &state.cmdline.log;
    assert!(log.iter().any(|l| l.contains("is off or frozen")));
}

#[test]
fn without_library_layer_and_from_a_typed_libinsert_the_current_layer_is_used() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut state, id) = library_with_layer(dir.path());
    let live = Arc::new(Mutex::new(InsertOptions::default()));
    state.start_command("INSERT", move |ed| place_from_library(ed, id, live));
    state.settle_command();
    submit(&mut state, &["0,0"]);
    let libinsert = crate::library_insert_cmd::library_insert;
    state.start_command("LIBINSERT", libinsert);
    state.settle_command();
    submit(&mut state, &["Box", "10,0"]);
    assert_eq!(insert_layers(&state), ["0", "0"]);
    // Chosen in the Content Manager with Library layer ticked.
    state.defaults().library.queue_pick(id, true);
    state.start_command("LIBINSERT", libinsert);
    state.settle_command();
    submit(&mut state, &["20,0"]);
    assert_eq!(insert_layers(&state), ["0", "0", "Pipes"]);
}

#[test]
fn a_block_of_the_drawing_goes_on_the_layer_of_the_library_block_of_its_name() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut state, id) = library_with_layer(dir.path());
    let first = Arc::new(Mutex::new(InsertOptions::default()));
    state.start_command("INSERT", move |ed| place_from_library(ed, id, first));
    state.settle_command();
    submit(&mut state, &["0,0"]);

    let ticked = || {
        Arc::new(Mutex::new(InsertOptions {
            library_layer: true,
            ..InsertOptions::default()
        }))
    };
    state.insert_from_palette("BOX".into(), ticked());
    state.settle_command();
    submit(&mut state, &["10,0"]);
    assert_eq!(insert_layers(&state), ["0", "Pipes"]);
    state.undo();
    assert!(library_layer::named(state.session().document(), "Pipes").is_none());

    // Not ticked, or renamed in the drawing: the current layer.
    state.insert_from_palette("Box".into(), Arc::default());
    state.settle_command();
    submit(&mut state, &["10,0"]);
    let block = state
        .session()
        .document()
        .block_named("Box")
        .expect("there");
    let block = block.id;
    state.rename_block(block, "Crate").expect("renames");
    state.insert_from_palette("Crate".into(), ticked());
    state.settle_command();
    submit(&mut state, &["20,0"]);
    assert_eq!(insert_layers(&state), ["0", "0", "0"]);
}

#[test]
fn the_drawing_tab_notes_the_layer_of_the_library_block_of_the_same_name() {
    let dir = tempfile::tempdir().expect("temp dir");
    let state = drawing_with_box(dir.path(), 2.0);
    let layers = [("Water".to_owned(), FolderLayer::plain("Pipes"))];
    let common = |library: &[BlockInfo]| {
        let tiles = lists::drawing_tiles(state.session().document());
        lists::common_layer(&lists::with_layers(tiles, library, &layers))
    };
    let known = [info("box", "Water/Valves")];
    assert_eq!(common(&known).as_deref(), Some("Pipes"));
    assert_eq!(common(&[info("Tap", "Water")]), None);
}

#[test]
fn the_palette_names_the_layer_only_when_every_block_shown_goes_on_it() {
    let doc = loricad_core::Document::default();
    let layers = [
        ("Water".to_owned(), FolderLayer::plain("Pipes")),
        ("Power".to_owned(), FolderLayer::plain("Cables")),
    ];
    let common = |infos: Vec<BlockInfo>| {
        let tiles = lists::library_tiles(infos, &doc);
        lists::common_layer(&lists::with_layers(tiles, &[], &layers))
    };
    let (tap, valve) = (info("Tap", "Water"), info("Valve", "Water/Valves"));
    assert_eq!(common(vec![tap.clone(), valve]).as_deref(), Some("Pipes"));
    assert_eq!(common(vec![tap.clone(), info("Plug", "Power")]), None);
    assert_eq!(common(vec![tap, info("Note", "")]), None);
    assert_eq!(common(Vec::new()), None);
}
