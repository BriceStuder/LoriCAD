//! Blocks and external references on a layout count in millimetres while `LAYOUTMM` is 1.

use std::sync::atomic::AtomicBool;

use loricad_core::{
    Document, Entity, Insert, InsertUnits, PaperUnits, Point, XrefKind, XrefLoadRequest,
    XrefPathType,
};
use loricad_files::{plan_xref, XrefLimits};

use crate::block_cmd::define_block;
use crate::blocks_palette::place::place;
use crate::blocks_palette::recent::RecentBlock;
use crate::insert_cmd::insert_block;
use crate::state::AppState;
use crate::xref_apply::attach;

const METRES: i64 = 6;
const MM: i64 = 4;

fn set_unit(state: &mut AppState, code: i64) {
    let mut units = *state.session().document().units();
    units.insert = InsertUnits::from_code(code).unwrap();
    state.set_units(units);
}

fn submit_all(state: &mut AppState, answers: &[&str]) {
    for answer in answers {
        state.cmd_submit(answer);
        state.settle_command();
    }
    assert!(!state.command_running());
}

/// Makes block `name` from a new 2 by 1 rectangle in the space being edited.
fn make_box(state: &mut AppState, name: &str) {
    state.add_entity(Entity::Rectangle {
        min: Point::new(10.0, 10.0),
        max: Point::new(12.0, 11.0),
    });
    let id = state.session().document().objects().last().unwrap().id;
    state.select_ids([id], false);
    state.start_command("BLOCK", define_block);
    state.settle_command();
    submit_all(state, &[name, "10,10"]);
}

/// A drawing in metres, on a new layout, with "Box" made in millimetres.
fn on_a_layout() -> AppState {
    let mut state = AppState::new();
    set_unit(&mut state, MM);
    make_box(&mut state, "Box");
    set_unit(&mut state, METRES);
    state.new_layout();
    assert!(state.session().document().active_layout().is_some());
    state
}

fn insert(state: &mut AppState, name: &str) {
    state.start_command("INSERT", insert_block);
    state.settle_command();
    submit_all(state, &[name, "5,5"]);
}

fn last_insert(state: &AppState) -> Insert {
    match state
        .session()
        .document()
        .objects()
        .last()
        .map(|o| &o.entity)
    {
        Some(Entity::Insert(i)) => (**i).clone(),
        _ => panic!("an insert was added"),
    }
}

fn scale(state: &AppState) -> f64 {
    last_insert(state).scale_x
}

#[track_caller]
fn assert_close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9 * b.abs(), "{a} is not {b}");
}

#[test]
fn a_block_on_a_layout_is_scaled_to_mm_whatever_the_drawing_s_unit() {
    let mut state = on_a_layout();
    for code in [METRES, 1, 0] {
        set_unit(&mut state, code);
        insert(&mut state, "Box");
        assert_close(scale(&state), 1.0);
    }
}

#[test]
fn with_the_setting_off_the_drawing_s_unit_counts_on_a_layout() {
    let mut state = on_a_layout();
    state.settings.layouts_in_mm = false;
    insert(&mut state, "Box");
    assert_close(scale(&state), 0.001);
}

#[test]
fn model_space_follows_the_drawing_s_unit() {
    let mut state = on_a_layout();
    state.enter_model();
    insert(&mut state, "Box");
    assert_close(scale(&state), 0.001);
}

#[test]
fn a_sheet_set_up_in_inches_counts_in_mm_too() {
    let mut state = on_a_layout();
    let layout = state.session().document().active_layout().unwrap();
    let space = loricad_core::plot::PlotSpace::Layout(layout);
    let mut draft = crate::layouts::PageDraft::of(state.session().document(), space).unwrap();
    draft.plot.paper_units = PaperUnits::Inches;
    state.set_page_setup(&draft).unwrap();
    insert(&mut state, "Box");
    assert_close(scale(&state), 1.0);
}

#[test]
fn the_blocks_palette_counts_in_mm_on_a_layout() {
    let mut state = on_a_layout();
    let doc = state.session().document();
    let block = doc.block_named("Box").unwrap().clone();
    state.start_command("INSERT", move |ed| {
        let recent = RecentBlock::Drawing(block.name.clone());
        place(ed, block, Default::default(), recent, None)
    });
    state.settle_command();
    submit_all(&mut state, &["5,5"]);
    assert_close(scale(&state), 1.0);
}

#[test]
fn a_block_made_on_a_layout_comes_back_there_at_the_same_size() {
    let mut state = on_a_layout();
    make_box(&mut state, "Frame");
    insert(&mut state, "Frame");
    assert_close(scale(&state), 1.0);
    let made = last_insert(&state);
    assert_eq!(made.block.unit.code(), MM);
}

/// Attaches a source drawn in millimetres, in the space being edited.
fn attach_mm_source(state: &mut AppState) {
    let mut source = Document::from_entities([Entity::Line {
        start: Point::new(0.0, 0.0),
        end: Point::new(180.0, 0.0),
    }]);
    let mut units = *source.units();
    units.insert = InsertUnits::from_code(MM).unwrap();
    source.set_units(units);
    let request = XrefLoadRequest {
        block: None,
        name: "title".to_owned(),
        source_path: "/work/title.dxf".to_owned(),
        path_type: XrefPathType::Full,
        kind: XrefKind::Attach,
        host_dir: None,
        host_path: None,
    };
    let plan = plan_xref(
        state.session().document(),
        &source,
        &request,
        &XrefLimits::default(),
        &AtomicBool::new(false),
    )
    .unwrap();
    state.start_command("XATTACH", move |ed| {
        attach(ed, plan, Point::new(5.0, 5.0), (2.0, 2.0), 0.0)
    });
    state.settle_command();
}

#[test]
fn an_external_reference_attached_on_a_layout_counts_in_mm() {
    let mut state = on_a_layout();
    attach_mm_source(&mut state);
    assert!(last_insert(&state).is_xref);
    assert_close(scale(&state), 2.0);
}

#[test]
fn an_external_reference_follows_the_drawing_s_unit_in_model_or_with_the_setting_off() {
    let mut state = on_a_layout();
    state.enter_model();
    attach_mm_source(&mut state);
    assert_close(scale(&state), 0.002);

    let mut state = on_a_layout();
    state.settings.layouts_in_mm = false;
    attach_mm_source(&mut state);
    assert_close(scale(&state), 0.002);
}
