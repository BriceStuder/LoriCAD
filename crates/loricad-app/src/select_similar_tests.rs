//! Select Similar tells block references apart by their block.

use std::sync::Arc;

use loricad_commands::SetBlocks;
use loricad_core::{BlockId, Entity, EntityId, Point};

use crate::attribute_test_util::attributed_insert;
use crate::state::AppState;

/// Two references of "Label" (the second scaled and turned) and one of
/// "Door", in that order, all on layer 0.
fn drawing() -> (AppState, [EntityId; 3]) {
    let (mut state, first) = attributed_insert();
    let Some(Entity::Insert(label)) = state.session().document().get(first).cloned() else {
        panic!("not an insert");
    };
    let mut door = (*label.block).clone();
    door.id = BlockId(2);
    door.name = "Door".into();
    let door = Arc::new(door);
    state.perform(SetBlocks::new(
        "Block",
        vec![label.block.clone(), door.clone()],
    ));
    let mut again = label.clone();
    again.insertion = Point::new(50.0, 0.0);
    again.scale_x = 2.0;
    again.rotation = 1.0;
    state.add_entity(Entity::Insert(again));
    let mut other = label;
    other.block = door;
    state.add_entity(Entity::Insert(other));
    let objects = state.session().document().objects();
    let ids = [objects[0].id, objects[1].id, objects[2].id];
    (state, ids)
}

fn similar_to(state: &mut AppState, picked: &[EntityId]) -> Vec<EntityId> {
    state.docs[state.active].selection = picked.iter().copied().collect();
    state.select_similar();
    state.selection().iter().copied().collect()
}

#[test]
fn only_references_of_the_same_block_are_similar() {
    let (mut state, [label, again, door]) = drawing();
    assert_eq!(similar_to(&mut state, &[label]), [label, again]);
    assert_eq!(similar_to(&mut state, &[door]), [door]);
}

#[test]
fn picking_two_blocks_takes_the_references_of_both() {
    let (mut state, [label, again, door]) = drawing();
    assert_eq!(similar_to(&mut state, &[label, door]), [label, again, door]);
}
