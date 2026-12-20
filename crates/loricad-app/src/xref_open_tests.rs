use std::path::{Path, PathBuf};
use std::sync::Arc;

use loricad_core::{
    BlockDef, Document, Entity, Insert, Point, XrefDef, XrefKind, XrefPathType, XrefReport,
};

use super::*;

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("loricad-xref-open-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn write_dxf(document: &Document, path: &Path) {
    let format = loricad_files::format_for(path).unwrap();
    std::fs::write(path, format.write(document).unwrap().bytes).unwrap();
}

/// A source drawing: one line.
fn source(path: &Path) {
    let mut doc = Document::default();
    doc.add(Entity::Line {
        start: Point::new(0.0, 0.0),
        end: Point::new(10.0, 0.0),
    });
    write_dxf(&doc, path);
}

/// A drawing referring to each `(name, file, unloaded)`, as DXF keeps a
/// reference: an empty root and one insert.
fn host(path: &Path, refs: &[(&str, &str, bool)]) {
    let mut doc = Document::default();
    let mut xrefs = Vec::new();
    for (name, file, unloaded) in refs {
        let id = doc.allocate_block_id();
        let root = Arc::new(BlockDef {
            id,
            name: (*name).into(),
            base: Point::default(),
            description: String::new(),
            unit: Default::default(),
            entities: Vec::new(),
            dynamic: None,
        });
        doc.push_block(root.clone());
        xrefs.push(XrefDef {
            block: id,
            path: (*file).into(),
            path_type: XrefPathType::Relative,
            kind: XrefKind::Attach,
            unloaded: *unloaded,
            stamp: None,
            layers: Vec::new(),
            blocks: Vec::new(),
            clip: None,
            report: XrefReport::default(),
        });
        doc.add(Entity::Insert(Box::new(Insert::new_xref(
            root,
            Point::new(0.0, 0.0),
        ))));
    }
    doc.set_xrefs(xrefs);
    write_dxf(&doc, path);
}

/// Open `path` and let every read finish, as frames would.
fn open(path: &Path) -> AppState {
    let mut state = AppState::new();
    assert!(state.open_path(path));
    for _ in 0..10 {
        state.poll_io();
        state.sync_xref_open();
    }
    state.poll_io();
    state
}

fn record<'a>(state: &'a AppState, name: &str) -> (&'a XrefDef, usize) {
    let doc = state.docs[state.active].session.document();
    let xref = doc
        .xrefs()
        .iter()
        .find(|x| doc.block(x.block).is_some_and(|b| b.name == name))
        .unwrap();
    (xref, doc.block(xref.block).unwrap().entities.len())
}

#[test]
fn opening_a_dxf_reads_its_references_but_not_one_the_user_unloaded() {
    let dir = Scratch::new("read");
    source(&dir.path("base.dxf"));
    source(&dir.path("hidden.dxf"));
    host(
        &dir.path("plan.dxf"),
        &[("base", "base.dxf", false), ("hidden", "hidden.dxf", true)],
    );

    let state = open(&dir.path("plan.dxf"));
    let (base, objects) = record(&state, "base");
    assert!(base.is_loaded(), "read as the drawing opened");
    assert_eq!(objects, 1, "its line is shown");
    let (hidden, objects) = record(&state, "hidden");
    assert!(hidden.unloaded && objects == 0, "left unloaded");

    let doc = &state.docs[state.active];
    assert!(
        doc.path.is_some(),
        "a reference loses nothing: the DXF stays its file"
    );
    assert!(!doc.is_modified(), "reading a reference is not an edit");
    assert!(!doc.session.history().can_undo(), "nor an undo step");
}

#[test]
fn a_reference_whose_file_is_missing_is_said_and_left_as_it_was() {
    let dir = Scratch::new("missing");
    host(&dir.path("plan.dxf"), &[("gone", "gone.dxf", false)]);

    let mut state = open(&dir.path("plan.dxf"));
    let (gone, objects) = record(&state, "gone");
    assert!(gone.never_loaded() && objects == 0);
    assert!(
        state
            .cmdline
            .log
            .iter()
            .any(|l| l == "External reference \"gone\" was not found: gone.dxf"),
        "{:?}",
        state.cmdline.log
    );
    assert!(!state.docs[state.active].is_modified());

    let uid = state.docs[state.active].uid;
    let missing = state.missing_xrefs().expect("a window lists it");
    assert_eq!(missing.uid, uid);
    let listed = MissingXref {
        name: "gone".to_owned(),
        path: "gone.dxf".to_owned(),
        unreadable: false,
    };
    assert_eq!(missing.rows, [listed]);
    assert!(!state.modal_open(), "commands need not wait for it");
    state.answer_missing_xrefs(true);
    assert!(state.missing_xrefs().is_none(), "said once");
    assert_eq!(
        state.layout_request,
        Some(crate::dock::LayoutRequest::Show(
            crate::dock::PanelTab::Xrefs
        ))
    );
}

#[test]
fn a_native_drawing_shows_its_source_as_it_is_now_and_nothing_once_it_is_gone() {
    let dir = Scratch::new("native");
    source(&dir.path("base.dxf"));
    host(&dir.path("plan.dxf"), &[("base", "base.dxf", false)]);
    let state = open(&dir.path("plan.dxf"));
    let plan = dir.path("plan.lcad");
    write_dxf(state.docs[state.active].session.document(), &plan);

    // The source gains a line while the drawing is closed.
    let mut doc = Document::default();
    for y in [0.0, 5.0] {
        doc.add(Entity::Line {
            start: Point::new(0.0, y),
            end: Point::new(10.0, y),
        });
    }
    write_dxf(&doc, &dir.path("base.dxf"));
    let mut state = open(&plan);
    let (base, objects) = record(&state, "base");
    assert!(base.is_loaded() && objects == 2, "read again: {objects}");
    assert!(!state.docs[state.active].is_modified());
    assert!(state.missing_xrefs().is_none());

    drop(state); // it holds the drawing open
    std::fs::rename(dir.path("base.dxf"), dir.path("renamed.dxf")).unwrap();
    let mut state = open(&plan);
    let (base, objects) = record(&state, "base");
    assert!(base.never_loaded() && objects == 0, "no old copy is shown");
    assert_eq!(state.missing_xrefs().map(|m| m.rows.len()), Some(1));
}

#[test]
fn a_file_missing_inside_a_source_is_listed_under_it() {
    let dir = Scratch::new("nested");
    host(&dir.path("site.dxf"), &[("floors", "floors.dxf", false)]);
    host(&dir.path("plan.dxf"), &[("site", "site.dxf", false)]);
    let mut state = open(&dir.path("plan.dxf"));
    assert!(record(&state, "site").0.is_loaded());
    let rows = &state.missing_xrefs().expect("listed").rows;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].name, "site|floors");
}

#[test]
fn the_whole_drawing_is_shown_once_read_unless_the_user_moved_the_view() {
    let dir = Scratch::new("view");
    source(&dir.path("base.dxf"));
    host(&dir.path("plan.dxf"), &[("base", "base.dxf", false)]);
    for moved in [false, true] {
        let mut state = open(&dir.path("plan.dxf"));
        let doc = &mut state.docs[state.active];
        // As after a frame, which makes the zoom asked for.
        doc.view = View::default();
        let shown = doc.view.camera;
        if moved {
            doc.view.camera.zoom *= 2.0;
        }
        let uid = doc.uid;
        state.end_xref_open(OpenLoad {
            uid,
            read: true,
            shown: Some(shown),
            ..Default::default()
        });
        let view = &state.docs[state.active].view;
        assert_eq!(view.zoom_requested(), !moved);
    }
}

#[test]
fn a_read_planned_before_an_edit_is_planned_again() {
    let dir = Scratch::new("edit");
    host(&dir.path("plan.dxf"), &[("base", "base.dxf", false)]);
    let mut state = open(&dir.path("plan.dxf"));
    source(&dir.path("base.dxf"));
    let (uid, opened) = {
        let doc = &state.docs[state.active];
        (doc.uid, doc.session.revision())
    };
    let block = record(&state, "base").0.block;
    // A read planned against the drawing as opened, which the user then
    // draws in before the result comes.
    state.opens.xrefs.0.push(OpenLoad {
        uid,
        waiting: Vec::new(),
        job: Some(Job {
            id: u64::MAX,
            block,
        }),
        ..Default::default()
    });
    state.add_entity(Entity::Line {
        start: Point::new(0.0, 5.0),
        end: Point::new(5.0, 5.0),
    });
    state.finish_xref_open(
        uid,
        block,
        opened,
        Reply::XrefFailed("stale".to_owned()),
        Vec::new(),
    );
    assert!(
        !state.cmdline.log.iter().any(|l| l.contains("stale")),
        "a stale result is not used"
    );
    for _ in 0..10 {
        state.sync_xref_open();
        state.poll_io();
    }
    let (base, objects) = record(&state, "base");
    assert!(base.is_loaded() && objects == 1);
    let doc = &state.docs[state.active];
    assert_eq!(
        doc.session.history().undo_name().as_deref(),
        Some("Load external reference"),
        "after the user's edit it is an undo step of its own"
    );
}

#[test]
fn a_drawing_closed_while_its_reference_is_read_is_forgotten() {
    let dir = Scratch::new("closed");
    source(&dir.path("base.dxf"));
    host(&dir.path("plan.dxf"), &[("base", "base.dxf", false)]);
    let mut state = AppState::new();
    assert!(state.open_path(&dir.path("plan.dxf")));
    state.close_document(state.active);
    state.poll_io();
    state.sync_xref_open();
    assert!(state.opens.xrefs.0.is_empty());
}
