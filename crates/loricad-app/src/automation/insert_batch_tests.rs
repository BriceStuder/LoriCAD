//! `entities.apply_batch` adding a block reference by the block's name, with
//! attribute values by tag.

use std::collections::HashMap;
use std::sync::Arc;

use loricad_api::ErrorCode;
use loricad_commands::BringBlocks;
use loricad_core::block::{
    AttributeDefinition, AttributeDefinitionId, AttributeFlags, AttributeText, BlockEntity,
    FieldText,
};
use loricad_core::{
    Attributes, BlockDef, BlockObjectId, Document, Entity, InsertUnits, LayerId, Point, TextStyleId,
};
use serde_json::{json, Value};

use super::{dispatch_test, document_id, Caller};
use crate::state::AppState;

const INSTANCE: &str = "inst1";
const CALLER: Caller = Caller {
    client: "test",
    grant_id: 7,
    history_any: false,
};

/// A drawing with block `TAGGED`: a circle and a `TAG` attribute.
fn state_with_block() -> AppState {
    state_with_block_in(InsertUnits::UNITLESS)
}

fn state_with_block_in(unit: InsertUnits) -> AppState {
    let mut state = AppState::new();
    let mut source = Document::default();
    let tag = AttributeDefinition {
        id: AttributeDefinitionId(1),
        tag: "TAG".into(),
        prompt: "Tag".into(),
        default_value: FieldText::from("?"),
        flags: AttributeFlags(0),
        lock_position: false,
        field_length: 0,
        numbered: false,
        text: AttributeText::new(Point::new(0.0, 2.0), 1.0, TextStyleId::STANDARD),
    };
    let layer = Attributes::on_layer(LayerId::DEFAULT);
    let circle = Entity::Circle {
        center: Point::default(),
        radius: 1.0,
    };
    let entities = vec![
        BlockEntity::new(BlockObjectId(0), circle, layer.clone()),
        BlockEntity::new(
            BlockObjectId(1),
            Entity::AttributeDefinition(Box::new(tag)),
            layer,
        ),
    ];
    let id = source.allocate_block_id();
    source.push_block(Arc::new(BlockDef {
        unit,
        id,
        name: "TAGGED".into(),
        base: Point::default(),
        description: String::new(),
        entities,
        dynamic: None,
    }));
    state.perform(BringBlocks::new(source, vec![id], HashMap::new()));
    state
}

fn batch(state: &mut AppState, ops: Value) -> Result<Value, loricad_api::ApiError> {
    let args = json!({
        "document_id": document_id(INSTANCE, state.docs[state.active].uid),
        "expected_revision": state.session().revision().to_string(),
        "label": "Insert",
        "operations": ops,
    });
    dispatch_test(state, INSTANCE, &CALLER, "entities.apply_batch", args)
}

fn insert(block: &str, values: Value) -> Value {
    json!([{"op": "add", "client_ref": "v", "entity": {"geometry": {
        "type": "insert", "block": block, "insertion": {"x": 3.0, "y": 4.0},
        "scale": 2.0, "rotation": 0.5, "values": values}}}])
}

#[test]
fn a_batch_inserts_a_block_by_name_with_its_attribute_values() {
    let mut state = state_with_block();
    batch(&mut state, insert("tagged", json!({"tag": "P-101"}))).unwrap();
    let doc = state.session().document();
    let Some(Entity::Insert(placed)) = doc.objects().first().map(|o| &o.entity) else {
        panic!("an insert");
    };
    assert_eq!(placed.block.name, "TAGGED");
    assert_eq!(placed.insertion, Point::new(3.0, 4.0));
    assert_eq!(
        (placed.scale_x, placed.scale_y, placed.rotation),
        (2.0, 2.0, 0.5)
    );
    assert_eq!(placed.attributes[0].value.display(), "P-101");
}

#[test]
fn an_unknown_block_or_tag_is_refused_and_nothing_changes() {
    let mut state = state_with_block();
    let missing = batch(&mut state, insert("NOPE", json!({}))).unwrap_err();
    assert_eq!(missing.code, ErrorCode::EntityNotFound);
    let tag = batch(&mut state, insert("TAGGED", json!({"COLOUR": "red"}))).unwrap_err();
    assert_eq!(tag.code, ErrorCode::InvalidArguments);
    assert!(state.session().document().objects().is_empty());
}

/// The X scale of the last object, an insert.
fn last_scale(state: &AppState) -> f64 {
    let Some(Entity::Insert(i)) = state
        .session()
        .document()
        .objects()
        .last()
        .map(|o| &o.entity)
    else {
        panic!("an insert");
    };
    assert_eq!(i.scale_x, i.scale_y);
    i.scale_x
}

#[test]
fn a_block_in_other_units_is_converted_on_top_of_the_scale_as_insert_does() {
    let unit = |code| InsertUnits::from_code(code).unwrap();
    // The block is in millimetres, the drawing in inches.
    let mut state = state_with_block_in(unit(4));
    let mut units = *state.session().document().units();
    units.insert = unit(1);
    state.set_units(units);
    batch(&mut state, insert("TAGGED", json!({}))).unwrap();
    let converted = 2.0 / 25.4;
    assert!((last_scale(&state) - converted).abs() < 1e-12);
    // So does an insert that replaces another kind of object.
    state.add_entity(Entity::Circle {
        center: Point::default(),
        radius: 1.0,
    });
    let id = state.session().document().objects()[1].id.0.to_string();
    let mut op = insert("TAGGED", json!({}))[0].clone();
    op["op"] = json!("replace");
    op["target"] = json!({"entity_id": id});
    op.as_object_mut().unwrap().remove("client_ref");
    batch(&mut state, json!([op])).unwrap();
    assert!((last_scale(&state) - converted).abs() < 1e-12);

    // A layout counts in millimetres while `LAYOUTMM` is 1, even with model
    // space current, and in the drawing's units while it is 0.
    state.new_layout();
    state.enter_model();
    let layout = state.session().document().layouts()[0].id.0.to_string();
    let mut ops = insert("TAGGED", json!({}));
    ops[0]["entity"]["space"] = json!({"kind": "paper", "layout_id": layout});
    state.settings.layouts_in_mm = true;
    batch(&mut state, ops.clone()).unwrap();
    assert_eq!(last_scale(&state), 2.0);
    state.settings.layouts_in_mm = false;
    batch(&mut state, ops).unwrap();
    assert!((last_scale(&state) - converted).abs() < 1e-12);
}
