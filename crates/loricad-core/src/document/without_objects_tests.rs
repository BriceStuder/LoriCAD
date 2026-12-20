//! `Document::without_objects`: the drawing less what is drawn in it.

use std::sync::Arc;

use super::*;
use crate::block::{BlockDef, BlockEntity, BlockObjectId};
use crate::xref::{XrefDef, XrefKind, XrefPathType};
use crate::{Insert, Layer};

fn line() -> Entity {
    Entity::Line {
        start: Point::new(0.0, 0.0),
        end: Point::new(1.0, 0.0),
    }
}

fn block(doc: &mut Document, name: &str, entity: Entity) -> Arc<BlockDef> {
    let block = Arc::new(BlockDef {
        id: doc.allocate_block_id(),
        name: name.to_owned(),
        base: Point::default(),
        description: String::new(),
        unit: Default::default(),
        entities: vec![BlockEntity::new(
            BlockObjectId(0),
            entity,
            Attributes::on_layer(LayerId::DEFAULT),
        )],
        dynamic: None,
    });
    doc.push_block(Arc::clone(&block));
    block
}

#[test]
fn it_is_the_drawing_with_every_object_removed() {
    let mut doc = Document::default();
    let walls = doc.allocate_layer_id();
    doc.push_layer(Layer::new(walls, "Walls"));
    // A reference, and a block that holds it: both stay whole.
    let plan = block(&mut doc, "plan", line());
    doc.set_xrefs(vec![XrefDef {
        block: plan.id,
        path: "plan.dwg".to_owned(),
        path_type: XrefPathType::Relative,
        kind: XrefKind::Attach,
        unloaded: false,
        stamp: None,
        layers: Vec::new(),
        blocks: Vec::new(),
        clip: None,
        report: Default::default(),
    }]);
    let insert = Insert::new(Arc::clone(&plan), Point::default());
    let holder = block(&mut doc, "Holder", Entity::Insert(Box::new(insert)));
    let (sheet, _) = doc.add_new_layout("Sheet", 297.0, 210.0);
    doc.add(line());
    doc.set_active_layout(Some(sheet));
    doc.add(line());

    let empty = doc.without_objects();

    assert!(empty.is_empty());
    assert!(empty.is_xref_block(plan.id));
    assert!(empty.block(holder.id).is_some());
    let mut emptied = doc.clone();
    let ids: Vec<EntityId> = doc.objects().iter().map(|o| o.id).collect();
    emptied.remove_many(&ids);
    assert!(empty == emptied);
}
