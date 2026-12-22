//! The palette's library side: the Recent list, the Library tab's folders
//! and chips, and placing a library block.

use std::sync::{Arc, Mutex};

use loricad_content::blocks_payload::BlockUuid;
use loricad_content::library::BlockInfo;
use loricad_core::{Entity, InsertUnits};

use super::lists::{self, Tile};
use super::recent::{noted, RecentBlock, KEPT};
use super::{place_from_library, InsertOptions};
use crate::library_add_cmd::library_add;
use crate::library_cmd_tests::drawing_with_box;
use crate::state::AppState;

pub(super) fn info(name: &str, folder: &str) -> BlockInfo {
    BlockInfo {
        id: BlockUuid::new(),
        name: name.into(),
        description: String::new(),
        tags: Vec::new(),
        folder: folder.into(),
        unit: InsertUnits::UNITLESS,
        dynamic: false,
        has_attributes: false,
        favourite: false,
        components: Vec::new(),
    }
}

fn names(tiles: &[Tile]) -> Vec<&str> {
    tiles.iter().map(Tile::name).collect()
}

fn infos(list: &[BlockInfo]) -> Vec<&str> {
    list.iter().map(|b| b.name.as_str()).collect()
}

#[test]
fn a_block_noted_again_moves_to_the_head_once_and_the_list_is_bounded() {
    let mut list = Vec::new();
    noted(&mut list, RecentBlock::Drawing("Door".into()));
    noted(&mut list, RecentBlock::Drawing("Tap".into()));
    noted(&mut list, RecentBlock::Drawing("DOOR".into()));
    assert_eq!(
        list,
        [
            RecentBlock::Drawing("DOOR".into()),
            RecentBlock::Drawing("Tap".into())
        ]
    );
    for i in 0..KEPT + 5 {
        noted(&mut list, RecentBlock::Drawing(format!("B{i}")));
    }
    assert_eq!(list.len(), KEPT);
}

#[test]
fn recent_shows_library_and_drawing_blocks_once_and_drawing_ones_only_if_the_drawing_has_them() {
    let mut state = AppState::new();
    for name in ["Door", "Bench"] {
        crate::blocks_palette::tests::with_block(&mut state, name);
    }
    let doc = state.session().document();
    let valve = info("Valve", "");
    let door = info("Door", "Joinery");
    let recents = [
        RecentBlock::Drawing("Bench".into()),
        RecentBlock::Drawing("Chair".into()),
        RecentBlock::Library(valve.id),
        RecentBlock::Drawing("door".into()),
        RecentBlock::Library(door.id),
    ];
    let tiles = lists::recent_tiles(&recents, &[valve.clone(), door.clone()], doc);
    assert_eq!(names(&tiles), ["Bench", "Valve", "Door"]);
    assert!(matches!(tiles[0], Tile::Drawing { .. }));
    assert!(matches!(
        tiles[1],
        Tile::Library {
            in_drawing: false,
            ..
        }
    ));
    // The drawing's Door is the library's too: shown once, as the library's,
    // with the mark.
    assert!(matches!(
        tiles[2],
        Tile::Library {
            in_drawing: true,
            ..
        }
    ));
}

#[test]
fn the_library_tab_lists_top_folders_with_counts_and_their_folders_as_chips() {
    let blocks = [
        info("Note", ""),
        info("Sink", "Plumbing"),
        info("Gate", "Plumbing/Valves"),
        info("Ball", "Plumbing/Valves/Bronze"),
        info("Basin", "Plumbing/Sanitary"),
        info("Door", "Joinery"),
    ];
    let folders: Vec<String> = [
        "Joinery",
        "Plumbing",
        "Plumbing/Sanitary",
        "Plumbing/Valves",
        "Plumbing/Valves/Bronze",
        "Empty",
    ]
    .map(String::from)
    .into();
    let shelves = lists::shelves(&blocks, &folders);
    let counted: Vec<(&str, usize)> = shelves.iter().map(|(n, c)| (n.as_str(), *c)).collect();
    assert_eq!(
        counted,
        [("", 1), ("Joinery", 1), ("Plumbing", 4), ("Empty", 0)]
    );
    assert_eq!(lists::chips(&folders, "plumbing"), ["Sanitary", "Valves"]);
    assert!(lists::chips(&folders, "").is_empty());
    assert_eq!(infos(&lists::on_shelf(&blocks, "", None)), ["Note"]);
    assert_eq!(
        infos(&lists::on_shelf(&blocks, "Plumbing", None)),
        ["Sink", "Gate", "Ball", "Basin"]
    );
    assert_eq!(
        infos(&lists::on_shelf(&blocks, "Plumbing", Some("Valves"))),
        ["Gate", "Ball"]
    );
    assert_eq!(lists::shelf_or_top(&shelves, "gone"), "");
}

#[test]
fn the_filter_reads_the_name_the_description_and_the_tags() {
    let mut tap = info("Robinet", "");
    tap.description = "Mélangeur de cuisine".into();
    tap.tags = vec!["eau".into()];
    let doc = loricad_core::Document::default();
    let tiles = lists::library_tiles(vec![tap, info("Porte", "")], &doc);
    let found = |filter| names(&lists::filtered(tiles.clone(), filter)).len();
    assert_eq!(found("melangeur"), 1);
    assert_eq!(found("EAU"), 1);
    assert_eq!(found("robinet cuisine"), 1);
    assert_eq!(found(""), 2);
    assert_eq!(found("chaise"), 0);
}

pub(super) fn inserts(state: &AppState) -> usize {
    state
        .session()
        .document()
        .objects()
        .iter()
        .filter(|o| matches!(o.entity, Entity::Insert(_)))
        .count()
}

#[test]
fn a_library_block_is_placed_with_the_palettes_options_and_repeated_each_its_own_undo_step() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut library = drawing_with_box(dir.path(), 2.0);
    library.start_command("LIBADD", library_add);
    library.settle_command();
    for answer in ["Box", ""] {
        library.cmd_submit(answer);
        library.settle_command();
    }
    let id = library
        .defaults
        .library
        .with(|lib| lib.blocks()[0].id)
        .expect("library opens");

    // Another drawing, with the same library and no block yet.
    let mut state = AppState::new();
    state.set_defaults(Arc::clone(library.defaults()));
    let live = Arc::new(Mutex::new(InsertOptions {
        scale_x: 2.0,
        repeat: true,
        ..InsertOptions::default()
    }));
    state.start_command("INSERT", move |ed| place_from_library(ed, id, live));
    state.settle_command();
    for answer in ["0,0", "10,0"] {
        state.cmd_submit(answer);
        state.settle_command();
    }
    assert!(state.command_running(), "offered again");
    state.answer_enter();
    state.settle_command();
    assert_eq!(inserts(&state), 2);
    let doc = state.session().document();
    assert!(
        doc.block_named("Box").is_some(),
        "the definition came along"
    );
    let scales: Vec<f64> = doc
        .objects()
        .iter()
        .filter_map(|o| match &o.entity {
            Entity::Insert(i) => Some(i.scale_x),
            _ => None,
        })
        .collect();
    assert_eq!(scales, [2.0, 2.0]);
    let recents = state.defaults().recent_blocks.get();
    assert_eq!(recents.first(), Some(&RecentBlock::Library(id)));

    state.undo();
    assert_eq!(inserts(&state), 1);
    state.undo();
    assert_eq!(inserts(&state), 0);
    assert!(
        state.session().document().block_named("Box").is_none(),
        "the first block's undo takes the definition away too"
    );
}

#[test]
fn minus_insert_notes_the_block_as_recent() {
    let mut state = AppState::new();
    crate::blocks_palette::tests::with_block(&mut state, "Box");
    state.start_command("-INSERT", crate::insert_cmd::insert_block);
    state.settle_command();
    for answer in ["Box", "5,5"] {
        state.cmd_submit(answer);
        state.settle_command();
    }
    let recents = state.defaults().recent_blocks.get();
    assert_eq!(recents.first(), Some(&RecentBlock::Drawing("Box".into())));
}
