use loricad_core::{Entity, Insert, InsertUnits, Point};

use super::*;
use crate::block_cmd::define_block;
use crate::content_manager::thumbnails::Thumbnails;
use crate::content_manager::Env as LibraryEnv;
use crate::state::AppState;

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

/// A drawing with block `name`: a 2 by 1 rectangle based at its lower left
/// corner, (10, 10).
pub(super) fn with_block(state: &mut AppState, name: &str) {
    state.docs[state.active].selection.clear();
    state.add_entity(Entity::Rectangle {
        min: p(10.0, 10.0),
        max: p(12.0, 11.0),
    });
    let id = state.session().document().objects().last().map(|o| o.id);
    state.select_ids(id, false);
    state.start_command("BLOCK", define_block);
    state.settle_command();
    for answer in [name, "10,10"] {
        state.cmd_submit(answer);
        state.settle_command();
    }
    assert!(!state.command_running());
}

fn live(options: InsertOptions) -> LiveOptions {
    std::sync::Arc::new(std::sync::Mutex::new(options))
}

fn submit_all(state: &mut AppState, answers: &[&str]) {
    for answer in answers {
        state.cmd_submit(answer);
        state.settle_command();
    }
}

/// The blocks placed by the palette (BLOCK leaves one at the block's base
/// point, (10, 10), in place of the rectangle).
fn inserts(state: &AppState) -> Vec<Insert> {
    state
        .session()
        .document()
        .objects()
        .iter()
        .filter_map(|o| match &o.entity {
            Entity::Insert(i) if i.insertion != p(10.0, 10.0) => Some((**i).clone()),
            _ => None,
        })
        .collect()
}

fn names(doc: &loricad_core::Document, filter: &str) -> Vec<String> {
    lists::filtered(lists::drawing_tiles(doc), filter)
        .iter()
        .map(|t| t.name().to_owned())
        .collect()
}

#[test]
fn the_drawing_tab_lists_named_blocks_by_name_and_the_filter_ignores_accents_and_case() {
    let mut state = AppState::new();
    for name in ["Vanne", "évier", "Porte"] {
        with_block(&mut state, name);
    }
    let doc = state.session().document();
    assert_eq!(names(doc, ""), ["évier", "Porte", "Vanne"]);
    assert_eq!(names(doc, "EVI"), ["évier"]);
    assert_eq!(names(doc, "  ").len(), 3);
    assert!(names(doc, "chaise").is_empty());
}

/// `doc` with an empty block called `name`, attached as an xref.
fn attach_xref(doc: &mut loricad_core::Document, name: &str) {
    use loricad_core::{BlockDef, XrefDef, XrefKind, XrefPathType, XrefReport};
    let id = doc.allocate_block_id();
    doc.push_block(std::sync::Arc::new(BlockDef {
        id,
        name: name.to_owned(),
        base: Point::default(),
        description: String::new(),
        unit: Default::default(),
        entities: Vec::new(),
        dynamic: None,
    }));
    doc.push_xref(XrefDef {
        block: id,
        path: format!("{name}.dwg"),
        path_type: XrefPathType::Relative,
        kind: XrefKind::Attach,
        unloaded: false,
        stamp: None,
        layers: Vec::new(),
        blocks: Vec::new(),
        clip: None,
        report: XrefReport::default(),
    });
}

#[test]
fn an_attached_xref_is_not_listed_as_a_block_nor_as_a_recent_one() {
    let mut state = AppState::new();
    with_block(&mut state, "Porte");
    let mut doc = state.session().document().clone();
    attach_xref(&mut doc, "Plan");
    assert_eq!(names(&doc, ""), ["Porte"]);
    let recents = [
        recent::RecentBlock::Drawing("Plan".to_owned()),
        recent::RecentBlock::Drawing("Porte".to_owned()),
    ];
    let recent: Vec<_> = lists::recent_tiles(&recents, &[], &doc)
        .iter()
        .map(|t| t.name().to_owned())
        .collect();
    assert_eq!(recent, ["Porte"]);
}

#[test]
fn uniform_scale_makes_y_follow_x_and_an_unusable_factor_counts_as_one() {
    let mut options = InsertOptions {
        scale_x: 2.0,
        scale_y: 3.0,
        ..InsertOptions::default()
    };
    assert_eq!(options.scale(), (2.0, 2.0));
    options.uniform = false;
    assert_eq!(options.scale(), (2.0, 3.0));
    options.scale_y = 0.0;
    assert_eq!(options.scale(), (2.0, 2.0));
    options.scale_x = f64::NAN;
    assert_eq!(options.scale(), (1.0, 1.0));
}

#[test]
fn a_click_places_the_block_with_the_palettes_scale_and_angle_in_one_undo_step() {
    let mut state = AppState::new();
    with_block(&mut state, "Box");
    let options = InsertOptions {
        scale_x: 2.0,
        scale_y: -3.0,
        uniform: false,
        angle: 90.0,
        ..InsertOptions::default()
    };
    state.insert_from_palette("Box".into(), live(options));
    state.settle_command();
    submit_all(&mut state, &["100,0"]);
    assert!(!state.command_running(), "one block, then done");
    let placed = inserts(&state);
    assert_eq!(placed.len(), 1);
    let i = &placed[0];
    assert_eq!((i.scale_x, i.scale_y), (2.0, -3.0));
    assert!((i.rotation - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
    assert_eq!(i.insertion, p(100.0, 0.0));
    state.undo();
    assert!(inserts(&state).is_empty());
}

#[test]
fn repeat_placement_offers_the_block_again_until_enter_each_one_its_own_undo_step() {
    let mut state = AppState::new();
    with_block(&mut state, "Box");
    let options = InsertOptions {
        repeat: true,
        ..InsertOptions::default()
    };
    state.insert_from_palette("Box".into(), live(options));
    state.settle_command();
    submit_all(&mut state, &["0,0", "10,0", "20,0"]);
    assert!(state.command_running(), "still offering the block");
    state.answer_enter();
    state.settle_command();
    assert!(!state.command_running());
    assert_eq!(inserts(&state).len(), 3);
    state.undo();
    assert_eq!(inserts(&state).len(), 2, "one block per undo step");
}

#[test]
fn rotate_on_screen_asks_the_angle_after_the_point() {
    let mut state = AppState::new();
    with_block(&mut state, "Box");
    let options = InsertOptions {
        rotate_on_screen: true,
        angle: 10.0,
        ..InsertOptions::default()
    };
    state.insert_from_palette("Box".into(), live(options));
    state.settle_command();
    submit_all(&mut state, &["5,5", "45"]);
    assert!(!state.command_running());
    let i = &inserts(&state)[0];
    assert!(
        (i.rotation - 45f64.to_radians()).abs() < 1e-12,
        "{}",
        i.rotation
    );
}

#[test]
fn rotate_at_the_point_prompt_is_not_asked_again_on_screen() {
    let mut state = AppState::new();
    with_block(&mut state, "Box");
    let options = InsertOptions {
        rotate_on_screen: true,
        ..InsertOptions::default()
    };
    state.insert_from_palette("Box".into(), live(options));
    state.settle_command();
    submit_all(&mut state, &["R", "30", "S", "4", "5,5"]);
    assert!(!state.command_running());
    let i = &inserts(&state)[0];
    assert!((i.rotation - 30f64.to_radians()).abs() < 1e-12);
    assert_eq!((i.scale_x, i.scale_y), (4.0, 4.0));
}

#[test]
fn enter_at_the_first_point_places_nothing() {
    let mut state = AppState::new();
    with_block(&mut state, "Box");
    state.insert_from_palette("Box".into(), live(InsertOptions::default()));
    state.settle_command();
    state.answer_enter();
    state.settle_command();
    assert!(!state.command_running());
    assert!(inserts(&state).is_empty());
}

#[test]
fn starting_from_the_palette_ends_the_command_running() {
    let mut state = AppState::new();
    with_block(&mut state, "Box");
    state.start_command("LINE", crate::draw::draw_line);
    state.settle_command();
    state.insert_from_palette("Box".into(), live(InsertOptions::default()));
    state.settle_command();
    assert!(state.is_running("INSERT"));
}

#[test]
fn a_rename_refused_keeps_the_field_with_the_reason_and_one_accepted_closes_it() {
    let mut palette = Palette {
        renaming: Some(Renaming {
            id: loricad_core::BlockId(1),
            text: "Box".into(),
            focused: true,
        }),
        ..Palette::default()
    };
    palette.renamed(Err("taken".into()));
    assert!(palette.renaming());
    assert_eq!(palette.status, "taken");
    palette.renamed(Ok(Some("Old".into())));
    assert!(!palette.renaming());
    assert!(palette.status.is_empty());
}

#[test]
fn missing_settings_take_the_defaults() {
    let kept: Remembered = serde_json::from_str(r#"{"large":true}"#).unwrap_or_default();
    assert!(kept.large);
    assert_eq!(kept.insert, InsertOptions::default());
    assert_eq!(kept.tab, Tab::Drawing);
}

#[test]
fn inserting_a_block_keeps_the_pictures_and_a_changed_block_alone_is_drawn_again() {
    let mut state = AppState::new();
    with_block(&mut state, "Box");
    with_block(&mut state, "Crate");
    let ctx = egui::Context::default();
    let defaults = std::sync::Arc::clone(state.defaults());
    let mut thumbs = Thumbnails::default();
    let frame = |state: &AppState, thumbs: &mut Thumbnails| {
        let doc = state.session().document();
        let env = LibraryEnv {
            library: &defaults.library,
            document: doc,
            revision: state.session().revision(),
        };
        thumbs.keep_current(&env);
        for tile in lists::drawing_tiles(doc) {
            if let lists::Tile::Drawing { id, name, .. } = tile {
                let _ = thumbs.drawing_block(&ctx, &env, &name, id);
            }
        }
    };
    frame(&state, &mut thumbs);
    assert_eq!(thumbs.drawing_pictures(), ["Box", "Crate"]);

    state.insert_from_palette("Box".into(), live(InsertOptions::default()));
    state.settle_command();
    submit_all(&mut state, &["50,50"]);
    let doc = state.session().document();
    let env = LibraryEnv {
        library: &defaults.library,
        document: doc,
        revision: state.session().revision(),
    };
    thumbs.keep_current(&env);
    assert_eq!(
        thumbs.drawing_pictures(),
        ["Box", "Crate"],
        "kept through an insert"
    );

    let crate_id = doc.block_named("Crate").map(|b| b.id).unwrap_or(BlockId(0));
    let unit = InsertUnits::from_code(4).unwrap_or(InsertUnits::UNITLESS);
    assert!(state.set_block_units(&[crate_id], unit).is_ok());
    let env = LibraryEnv {
        library: &defaults.library,
        document: state.session().document(),
        revision: state.session().revision(),
    };
    thumbs.keep_current(&env);
    assert_eq!(
        thumbs.drawing_pictures(),
        ["Box"],
        "the changed block is drawn again"
    );
}

#[test]
fn a_change_in_the_palette_counts_for_the_block_following_the_pointer() {
    let mut state = AppState::new();
    with_block(&mut state, "Box");
    let options = live(InsertOptions::default());
    state.insert_from_palette("Box".into(), std::sync::Arc::clone(&options));
    state.settle_command();
    if let Ok(mut o) = options.lock() {
        o.scale_x = 3.0;
        o.repeat = true;
    }
    submit_all(&mut state, &["0,0"]);
    assert!(
        state.command_running(),
        "Repeat ticked meanwhile: offered again"
    );
    if let Ok(mut o) = options.lock() {
        o.repeat = false;
        o.angle = 90.0;
    }
    submit_all(&mut state, &["20,0"]);
    assert!(!state.command_running());
    let placed = inserts(&state);
    assert_eq!(placed.len(), 2);
    assert_eq!((placed[0].scale_x, placed[0].scale_y), (3.0, 3.0));
    assert!((placed[1].rotation - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
}
