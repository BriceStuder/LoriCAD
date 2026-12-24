//! An external reference is a kind of object of its own: never taken for a
//! block reference by Power Select, Properties or Select Similar.

use std::collections::BTreeSet;
use std::sync::atomic::AtomicBool;

use loricad_core::{
    Attr, Color, Document, Entity, EntityId, EntityKind, Point, XrefKind, XrefLoadRequest,
    XrefPathType,
};
use loricad_files::{plan_xref, XrefLimits};
use serde_json::json;

use crate::attribute_test_util::attributed_insert;
use crate::automation::{document_id, handle_read};
use crate::layers::AttrEdit;
use crate::object_group::Group;
use crate::plugins::menu_decl::{shows, When};
use crate::plugins::Catalogue;
use crate::power_select::{Draft, Operator, Scope, Search};
use crate::properties_ui::counts;
use crate::state::AppState;

/// A drawing with a block reference, an external reference and another
/// reference of the same block, all on layer 0 and all selected.
fn drawing() -> (AppState, [EntityId; 3]) {
    let (mut state, block) = attributed_insert();
    let source = Document::from_entities([Entity::Line {
        start: Point::new(0.0, 0.0),
        end: Point::new(2.0, 0.0),
    }]);
    let request = XrefLoadRequest {
        block: None,
        name: "base".to_owned(),
        source_path: "/work/base.dwg".to_owned(),
        path_type: XrefPathType::Relative,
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
        crate::xref_apply::attach(ed, plan, Point::new(10.0, 5.0), (1.0, 1.0), 0.0)
    });
    state.settle_command();
    let again = state.session().document().get(block).unwrap().clone();
    state.add_entity(again);
    state.select_all();
    let objects = state.session().document().objects();
    let ids = [objects[0].id, objects[1].id, objects[2].id];
    (state, ids)
}

fn found(document: &Document, kind: EntityKind) -> Vec<EntityId> {
    let draft = Draft {
        kind: Some(kind.into()),
        operator: Operator::All,
        ..Draft::default()
    };
    let search = Search {
        document,
        catalogue: &Catalogue::default(),
        selection: &BTreeSet::new(),
    };
    search.run(document.units(), &draft)
}

#[test]
fn power_select_lists_the_two_types_and_each_selects_only_its_own() {
    let (state, [door, plan, other]) = drawing();
    let document = state.session().document();
    let search = Search {
        document,
        catalogue: &Catalogue::default(),
        selection: &BTreeSet::new(),
    };
    assert_eq!(
        search.kinds_in(Scope::Drawing),
        [
            Group::Kind(EntityKind::Insert),
            Group::Kind(EntityKind::Xref)
        ]
    );
    assert_eq!(found(document, EntityKind::Insert), [door, other]);
    assert_eq!(found(document, EntityKind::Xref), [plan]);
}

#[test]
fn properties_counts_them_apart() {
    let (state, _) = drawing();
    let selected: Vec<_> = state.session().document().objects().iter().collect();
    let counts: Vec<_> = counts(selected.iter().map(|o| o.entity.kind()))
        .into_iter()
        .map(|(kind, count)| (kind.title(), count))
        .collect();
    assert_eq!(counts, [("Block reference", 2), ("External reference", 1)]);
}

#[test]
fn an_edit_under_one_type_leaves_the_other_alone() {
    let red = Attr::Set(Color::Rgb(255, 0, 0));
    for (kind, reddened) in [
        (EntityKind::Insert, [true, false, true]),
        (EntityKind::Xref, [false, true, false]),
    ] {
        let (mut state, _) = drawing();
        state.set_attrs(
            &AttrEdit::Color(red.clone()),
            Some(crate::object_group::Group::Kind(kind)),
        );
        let objects = state.session().document().objects();
        let got: Vec<_> = objects.iter().map(|o| o.attrs.color == red).collect();
        assert_eq!(got, reddened, "{kind:?}");
    }
}

#[test]
fn select_similar_keeps_to_the_type() {
    let (mut state, [door, plan, other]) = drawing();
    for (picked, similar) in [(door, vec![door, other]), (plan, vec![plan])] {
        state.docs[state.active].selection = [picked].into();
        state.select_similar();
        let selection = &state.docs[state.active].selection;
        assert!(selection.iter().eq(&similar), "{selection:?}");
    }
}

/// Callers outside keep getting what they always did: an external reference
/// is sent, and asked for, as a `block_reference`.
#[test]
fn a_query_for_block_references_still_gives_the_external_ones() {
    let (state, _) = drawing();
    let id = document_id("inst1", state.docs[state.active].uid);
    let args = json!({"document_id": id, "kinds": ["block_reference"]});
    let result = handle_read(&state, "inst1", "entities.query", args).unwrap();
    let entities = result["entities"].as_array().unwrap();
    assert_eq!(entities.len(), 3);
    assert!(entities.iter().all(|e| e["kind"] == "block_reference"));
}

/// The automation wire and `plugin.toml` have no word of their own for an
/// external reference: `block_reference` still covers it.
#[test]
fn a_plugin_item_for_block_references_still_shows_on_an_external_one() {
    let kinds = ["block_reference".to_owned()];
    for selected in [EntityKind::Insert, EntityKind::Xref] {
        assert!(shows(When::Always, &kinds, &[selected.into()]));
    }
    assert!(!shows(When::Always, &kinds, &[EntityKind::Line.into()]));
}
