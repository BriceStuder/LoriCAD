use std::path::{Path, PathBuf};
use std::sync::Arc;

use loricad_commands::{SetRasterDefinitions, SetXrefs};
use loricad_core::{
    BlockDef, Document, Entity, Insert, Point, RasterImageDef, RasterImageDefId,
    RasterResolutionUnits, XrefDef, XrefKind, XrefPathType, XrefReport,
};
use tempfile::TempDir;

use crate::state::AppState;

/// `work/sheets/plan.<kind>` referring to `work/parts/base.dxf`, with a
/// picture beside the drawing, and an empty folder `work/sent/monday`.
fn project(kind: &str) -> (TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    for folder in ["sheets", "parts", "sent/monday"] {
        std::fs::create_dir_all(dir.path().join(folder)).unwrap();
    }
    let mut source = Document::default();
    source.add(Entity::Line {
        start: Point::new(0.0, 0.0),
        end: Point::new(10.0, 0.0),
    });
    loricad_files::save(&dir.path().join("parts/base.dxf"), &source).unwrap();
    std::fs::write(dir.path().join("sheets/scan.png"), b"not read here").unwrap();

    let mut doc = Document::default();
    let id = doc.allocate_block_id();
    let root = Arc::new(BlockDef {
        id,
        name: "base".into(),
        base: Point::default(),
        description: String::new(),
        unit: Default::default(),
        entities: Vec::new(),
        dynamic: None,
    });
    doc.push_block(root.clone());
    doc.add(Entity::Insert(Box::new(Insert::new_xref(
        root,
        Point::new(0.0, 0.0),
    ))));
    doc.set_xrefs(vec![XrefDef {
        block: id,
        path: "../parts/base.dxf".into(),
        path_type: XrefPathType::Relative,
        kind: XrefKind::Attach,
        unloaded: false,
        stamp: None,
        layers: Vec::new(),
        blocks: Vec::new(),
        clip: None,
        report: XrefReport::default(),
    }]);
    doc.push_raster_def(RasterImageDef {
        id: RasterImageDefId(1),
        name: "scan".into(),
        path: "scan.png".into(),
        size_px: (4, 3),
        pixel_size: (1.0, 1.0),
        loaded: true,
        resolution_units: RasterResolutionUnits::None,
    });
    let plan = dir.path().join("sheets").join(format!("plan.{kind}"));
    loricad_files::save(&plan, &doc).unwrap();
    (dir, plan)
}

/// Open `path` and let every read finish, as frames would.
fn open(path: &Path) -> AppState {
    let mut state = AppState::new();
    assert!(state.open_path(path));
    for _ in 0..10 {
        state.poll_io();
        state.sync_xref_open();
    }
    state
}

fn paths(state: &AppState) -> Vec<String> {
    let document = state.docs[state.active].session.document();
    document.reference_paths().map(str::to_owned).collect()
}

fn joined(parts: &[&str]) -> String {
    parts.join(std::path::MAIN_SEPARATOR_STR)
}

fn from_sent() -> Vec<String> {
    vec![
        joined(&["..", "..", "parts", "base.dxf"]),
        joined(&["..", "..", "sheets", "scan.png"]),
    ]
}

#[test]
fn references_are_found_after_a_save_as_to_another_folder() {
    let (dir, plan) = project("lcad");
    for name in ["plan.lcad", "plan.dxf"] {
        let mut state = open(&plan);
        let new = dir.path().join("sent/monday").join(name);
        assert!(state.begin_save(state.active, &new));
        assert_eq!(paths(&state), from_sent(), "{name}");
        let doc = &state.docs[state.active];
        assert!(!doc.is_modified());
        assert!(!doc.session.history().can_undo());
        drop(state); // it holds the drawing open

        let mut state = open(&new);
        assert!(state.missing_xrefs().is_none(), "{name}");
        let document = state.docs[state.active].session.document();
        assert!(document.xrefs()[0].is_loaded(), "{name}");
        assert_eq!(document.xrefs()[0].path, from_sent()[0]);
    }
}

#[test]
fn a_save_in_the_same_folder_or_one_that_fails_changes_no_path() {
    let (dir, plan) = project("lcad");
    let mut state = open(&plan);
    let before = paths(&state);
    assert!(state.begin_save(state.active, &plan.with_file_name("other.lcad")));
    assert_eq!(paths(&state), before);
    state.begin_save(state.active, &dir.path().join("no such folder/plan.lcad"));
    assert_eq!(paths(&state), before);
}

#[test]
fn an_export_changes_the_copy_and_not_the_drawing() {
    let (dir, plan) = project("lcad");
    let mut state = open(&plan);
    let before = paths(&state);
    let copy = dir.path().join("sent/monday/plan.dxf");
    state.begin_export(&copy);
    assert_eq!(paths(&state), before);
    let written = loricad_files::load(&copy).unwrap().document;
    assert_eq!(written.xrefs()[0].path, from_sent()[0]);
}

#[test]
fn undo_after_the_move_keeps_paths_that_lead_to_the_file() {
    let (dir, plan) = project("lcad");
    let mut state = open(&plan);
    let session = &mut state.docs[state.active].session;
    let mut xrefs = session.document().xrefs().to_vec();
    xrefs[0].path = "other.dxf".into();
    session.perform(SetXrefs::new("Edit path", xrefs));
    session.perform(SetRasterDefinitions::new(Vec::new(), 2));

    assert!(state.begin_save(state.active, &dir.path().join("sent/monday/plan.lcad")));
    assert!(!state.docs[state.active].is_modified());
    let session = &mut state.docs[state.active].session;
    session.undo();
    session.undo();
    assert_eq!(paths(&state), from_sent());
}

#[test]
fn a_missing_file_found_from_the_new_folder_keeps_its_path() {
    let (dir, plan) = project("lcad");
    // The project was copied, and the source is only in the copy.
    std::fs::create_dir_all(dir.path().join("sent/parts")).unwrap();
    std::fs::rename(
        dir.path().join("parts/base.dxf"),
        dir.path().join("sent/parts/base.dxf"),
    )
    .unwrap();
    std::fs::remove_file(dir.path().join("sheets/scan.png")).unwrap();
    let mut state = open(&plan);
    assert!(state.begin_save(state.active, &dir.path().join("sent/monday/plan.lcad")));
    let now = paths(&state);
    assert_eq!(now[0], "../parts/base.dxf", "repaired by the move");
    assert_eq!(now[1], from_sent()[1], "still names the same missing file");
}
