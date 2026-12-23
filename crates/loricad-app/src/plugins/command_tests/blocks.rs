//! Inserts of a plugin's own blocks: which block an insert gets, and what is
//! refused.

use std::collections::HashMap;
use std::sync::Arc;

use loricad_commands::BringBlocks;
use loricad_content::lcblock::BlockFile;
use loricad_core::{
    Attributes, BlockDef, BlockEntity, BlockId, BlockObjectId, Document, Insert, InsertUnits,
    LayerId,
};

use super::*;

const TRY: &str = r#"
import loricad

@loricad.command("TRY", "Try")
def attempt(cmd):
    for name, values in [("PID_VALVE", None), ("PID_VALVE", {"TAG": "x"}), ("NOPE", None), ("GATE", None), ("BROKEN", None)]:
        try:
            cmd.add_block(name, (0, 0), values=values)
            cmd.say("%s %s allowed" % (name, values))
        except loricad.LoriCADError as e:
            cmd.say("%s %s refused: %s" % (name, values, e.code))

loricad.run()
"#;

/// A rig whose plugin has `PID_VALVE` (copied from `pid`), and `GATE`, a
/// file that holds a block of another name, and `BROKEN`, a damaged file.
fn with_blocks(name: &str) -> Option<Rig> {
    let manifest = "[permissions]\nwrite = true\n\n[content]\nblocks = \"blocks\"\n";
    let rig = rig(name, manifest, TRY)?;
    let blocks = rig.root.join("plug/blocks");
    std::fs::create_dir_all(&blocks).unwrap();
    let valve =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/pid/blocks/PID_VALVE.lcblock");
    std::fs::copy(&valve, blocks.join("PID_VALVE.lcblock")).unwrap();
    std::fs::copy(&valve, blocks.join("GATE.lcblock")).unwrap();
    let whole = std::fs::read(&valve).unwrap();
    std::fs::write(blocks.join("BROKEN.lcblock"), &whole[..whole.len() / 2]).unwrap();
    Some(rig)
}

fn said(rig: &Rig) -> Vec<String> {
    rig.state.cmdline.shown_log().collect()
}

fn run(rig: &mut Rig) {
    rig.type_command("TRY");
    rig.answer_points(&[Point::new(0.0, 0.0)]);
}

fn heard(rig: &Rig, line: &str) {
    assert!(
        said(rig).iter().any(|l| l.contains(line)),
        "{line}: {:?}",
        said(rig)
    );
}

#[test]
fn the_plugins_block_comes_in_and_a_missing_misnamed_or_damaged_one_is_refused() {
    let Some(mut rig) = with_blocks("own") else {
        return;
    };
    run(&mut rig);
    heard(&rig, "PID_VALVE None allowed");
    heard(&rig, "PID_VALVE {'TAG': 'x'} allowed");
    heard(&rig, "NOPE None refused: entity_not_found");
    heard(&rig, "GATE None refused: operation_failed");
    heard(&rig, "BROKEN None refused: operation_failed");
    let doc = rig.state.session().document();
    let valve = doc.block_named("PID_VALVE").expect("brought in");
    assert!(valve.has_attributes());
    assert_eq!(doc.objects().len(), 2);
}

#[test]
fn the_drawings_own_block_of_the_name_wins() {
    let Some(mut rig) = with_blocks("theirs") else {
        return;
    };
    // The drawing has its own PID_VALVE: a circle, with no attributes.
    let mut source = Document::default();
    let id = source.allocate_block_id();
    let circle = Entity::Circle {
        center: Point::new(0.0, 0.0),
        radius: 1.0,
    };
    source.push_block(Arc::new(BlockDef {
        unit: Default::default(),
        id,
        name: "PID_VALVE".into(),
        base: Point::new(0.0, 0.0),
        description: String::new(),
        entities: vec![BlockEntity::new(
            BlockObjectId(0),
            circle,
            Attributes::on_layer(LayerId::DEFAULT),
        )],
        dynamic: None,
    }));
    rig.state
        .perform(BringBlocks::new(source, vec![id], HashMap::new()));
    run(&mut rig);
    heard(&rig, "PID_VALVE None allowed");
    // The drawing's block has no TAG, so a value for it is refused.
    heard(&rig, "PID_VALVE {'TAG': 'x'} refused: invalid_arguments");
    let doc = rig.state.session().document();
    assert_eq!(
        doc.blocks()
            .iter()
            .filter(|b| b.name.eq_ignore_ascii_case("PID_VALVE"))
            .count(),
        1
    );
    assert!(!doc.block_named("PID_VALVE").unwrap().has_attributes());
}

#[test]
fn a_plugin_without_a_blocks_folder_inserts_only_the_drawings_blocks() {
    let Some(mut rig) = rig("noblocks", "[permissions]\nwrite = true\n", TRY) else {
        return;
    };
    run(&mut rig);
    heard(&rig, "PID_VALVE None refused: entity_not_found");
    assert!(rig.state.session().document().objects().is_empty());
}

/// Adds to `doc` a block named `name` holding `entity`.
fn block_of(doc: &mut Document, name: &str, entity: Entity) -> BlockId {
    let id = doc.allocate_block_id();
    doc.push_block(Arc::new(BlockDef {
        unit: Default::default(),
        id,
        name: name.into(),
        base: Point::new(0.0, 0.0),
        description: String::new(),
        entities: vec![BlockEntity::new(
            BlockObjectId(0),
            entity,
            Attributes::on_layer(LayerId::DEFAULT),
        )],
        dynamic: None,
    }));
    id
}

fn circle(radius: f64) -> Entity {
    Entity::Circle {
        center: Point::new(0.0, 0.0),
        radius,
    }
}

#[test]
fn a_block_nested_in_the_plugins_block_keeps_the_drawings_definition() {
    const OUTER: &str = r#"
import loricad

@loricad.command("TRY", "Try")
def attempt(cmd):
    cmd.add_block("OUTER", (0, 0))
    cmd.say("placed")

loricad.run()
"#;
    let manifest = "[permissions]\nwrite = true\n\n[content]\nblocks = \"blocks\"\n";
    let Some(mut rig) = rig("nested", manifest, OUTER) else {
        return;
    };
    // The plugin's OUTER nests its own INNER, a circle of radius 1.
    let mut theirs = Document::default();
    let inner = block_of(&mut theirs, "INNER", circle(1.0));
    let nested = Insert::new(
        Arc::clone(theirs.block(inner).unwrap()),
        Point::new(0.0, 0.0),
    );
    let outer = block_of(&mut theirs, "OUTER", Entity::Insert(Box::new(nested)));
    let (file, _) = BlockFile::from_block(&theirs, outer, &[]).unwrap();
    let blocks = rig.root.join("plug/blocks");
    std::fs::create_dir_all(&blocks).unwrap();
    file.save(&blocks.join("OUTER.lcblock")).unwrap();
    // The drawing has an INNER of radius 9.
    let mut ours = Document::default();
    let id = block_of(&mut ours, "Inner", circle(9.0));
    rig.state
        .perform(BringBlocks::new(ours, vec![id], HashMap::new()));
    run(&mut rig);
    heard(&rig, "placed");
    let doc = rig.state.session().document();
    assert_eq!(doc.blocks().len(), 2, "INNER did not come in again");
    let own = doc.block_named("INNER").unwrap();
    assert_eq!(own.entities[0].entity, circle(9.0));
    let Entity::Insert(nested) = &doc.block_named("OUTER").unwrap().entities[0].entity else {
        panic!("OUTER nests an insert");
    };
    assert_eq!(nested.block.id, own.id);
    assert_eq!(nested.block.entities[0].entity, circle(9.0));
}

#[test]
fn the_plugins_block_keeps_its_size_in_a_drawing_in_other_units() {
    let Some(mut rig) = with_blocks("inches") else {
        return;
    };
    let mut units = *rig.state.session().document().units();
    units.insert = InsertUnits::from_code(1).unwrap();
    rig.state.set_units(units);
    run(&mut rig);
    heard(&rig, "PID_VALVE None allowed");
    let Entity::Insert(valve) = &rig.entities()[0] else {
        panic!("an insert");
    };
    // The valve is drawn in millimetres.
    assert!((valve.scale_x - 1.0 / 25.4).abs() < 1e-12);
    assert_eq!(valve.scale_x, valve.scale_y);
}
