//! An external reference is not one of the drawing's blocks.

use super::snapshot::Snapshot;
use super::*;
use crate::xref_apply::guard_tests::attached;

#[test]
fn an_attached_xref_is_not_among_the_blocks_of_this_drawing() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (with_library, mut win) = super::tests::setup(dir.path());
    let (state, root, _layer) = attached();
    let mut doc = state.session().document().clone();
    let mut own = (**doc.block(root).expect("attached")).clone();
    own.id = doc.allocate_block_id();
    own.name = "Door".into();
    own.entities.clear();
    doc.push_block(std::sync::Arc::new(own));
    win.open_on(Place::Drawing);
    let env = Env {
        library: &with_library.defaults().library,
        document: &doc,
        revision: state.session().revision(),
    };
    let snap = Snapshot::take(&win, &env);
    assert!(snap.problem.is_none());
    let listed: Vec<_> = snap.drawing.into_iter().map(|b| b.name).collect();
    assert_eq!(listed, ["Door"]);
}
