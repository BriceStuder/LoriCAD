//! Multiline attributes from the forms to the drawing: the ATTDEF dialog
//! makes one, the insert form and the Attribute Editor edit its value as
//! plain lines, and formatting a file brought survives a value left alone.

use std::sync::Arc;

use crate::block::attribute_draft::{DefinitionDraft, EditorDraft};
use crate::block::tests::numbered;
use crate::block::values_draft::ValuesDraft;
use crate::block::{
    AttributeDefinition, AttributeDefinitionId, AttributeFlags, AttributeLines, BlockDef,
    BlockEntity, BlockId, FieldRun, FieldText, Insert,
};
use crate::{Attributes, Entity, LayerId, Point, TextStyleId};

fn multiline_definition(default: &str) -> AttributeDefinition {
    DefinitionDraft {
        tag: "note".into(),
        multiline: true,
        boundary_width: 30.0,
        default_value: default.into(),
        ..DefinitionDraft::new(AttributeFlags(0), false, 2.5, TextStyleId::STANDARD)
    }
    .definition(AttributeDefinitionId(1), Point::new(0.0, 0.0))
}

fn block_of(definition: AttributeDefinition) -> Arc<BlockDef> {
    Arc::new(BlockDef {
        unit: Default::default(),
        id: BlockId(1),
        name: "Note".into(),
        base: Point::default(),
        description: String::new(),
        entities: numbered(vec![BlockEntity {
            id: crate::BlockObjectId(0),
            entity: Entity::AttributeDefinition(Box::new(definition)),
            attrs: Attributes::on_layer(LayerId::DEFAULT),
        }]),
        dynamic: None,
    })
}

#[test]
fn the_dialog_makes_a_multiline_definition_with_its_box() {
    let d = multiline_definition("Room\n{12}");
    assert_eq!(d.text.lines, Some(AttributeLines { width: 30.0 }));
    assert_eq!(
        d.default_value,
        FieldText::Literal("Room\\P\\{12\\}".into())
    );
    let view = d.value_view();
    assert_eq!(view.reference_width, 30.0);
    assert_eq!(view.contents, "Room\\P\\{12\\}");
}

#[test]
fn a_multiline_left_attribute_hangs_below_its_point_as_in_autocad() {
    use crate::mtext::MTextAttachment;
    let d = multiline_definition("x");
    assert_eq!(d.value_view().attachment, MTextAttachment::TopLeft);
    let mut single = d.clone();
    single.text.lines = None;
    assert_eq!(single.value_view().attachment, MTextAttachment::BottomLeft);
}

#[test]
fn a_single_line_definition_has_no_box_and_keeps_its_text() {
    let d = DefinitionDraft {
        tag: "t".into(),
        default_value: "a\\Pb".into(),
        ..DefinitionDraft::new(AttributeFlags(0), false, 2.5, TextStyleId::STANDARD)
    }
    .definition(AttributeDefinitionId(1), Point::new(0.0, 0.0));
    assert_eq!(d.text.lines, None);
    assert_eq!(d.value_view().contents, "a\\\\Pb");
}

#[test]
fn the_insert_form_keeps_a_formatted_default_left_alone() {
    let mut d = multiline_definition("");
    d.default_value = FieldText::Literal("{\\fArial|b1;Bold}\\PNext".into());
    let draft = ValuesDraft::new(block_of(d.clone()), (1.0, 1.0), 0.0);
    let row = &draft.rows[0];
    assert!(row.multiline);
    assert_eq!(row.text(), "Bold\nNext");
    assert_eq!(row.value(), d.default_value);
}

#[test]
fn the_insert_form_writes_lines_typed_as_contents() {
    let draft = ValuesDraft::new(block_of(multiline_definition("x")), (1.0, 1.0), 0.0);
    let mut row = draft.rows[0].clone();
    row.set_text("first\nsecond");
    assert_eq!(row.value(), FieldText::Literal("first\\Psecond".into()));
}

#[test]
fn the_attribute_editor_edits_lines_and_keeps_an_untouched_value() {
    let block = block_of(multiline_definition(""));
    let mut insert = Insert::new(block.clone(), Point::new(10.0, 0.0));
    let formatted = FieldText::Literal("{\\fArial|b1;A}\\PB".into());
    insert.attributes = block.new_references(|_| formatted.clone());
    let own = Attributes::on_layer(LayerId::DEFAULT);

    let mut draft = EditorDraft::new(&insert, &own);
    assert_eq!(draft.rows[0].text(), "A\nB");
    assert_eq!(draft.rows[0].text.boundary_width, Some(30.0));
    // A change elsewhere leaves the value's formatting as it was.
    draft.rows[0].text.height = 5.0;
    let edited = draft.apply(&insert, &own).unwrap();
    assert_eq!(edited.attributes[0].value, formatted);

    let mut draft = EditorDraft::new(&insert, &own);
    draft.rows[0].runs = vec![FieldRun::Literal("A\nC".into())];
    let edited = draft.apply(&insert, &own).unwrap();
    assert_eq!(
        edited.attributes[0].value,
        FieldText::Literal("A\\PC".into())
    );
}

#[test]
fn a_scaled_insert_widens_its_box_in_the_drawing() {
    let block = block_of(multiline_definition("x"));
    let mut insert = Insert::new(block.clone(), Point::new(0.0, 0.0));
    (insert.scale_x, insert.scale_y) = (2.0, 2.0);
    let text = &block.attribute_definitions().next().unwrap().1.text;
    let world = insert.attribute_text_in_drawing(text);
    assert_eq!(world.lines, Some(AttributeLines { width: 60.0 }));
    let back = insert.attribute_text_in_block(&world).unwrap();
    assert_eq!(back.lines, text.lines);
}

#[test]
fn a_negative_boundary_width_is_refused_by_the_dialog() {
    let draft = DefinitionDraft {
        tag: "t".into(),
        multiline: true,
        boundary_width: -1.0,
        ..DefinitionDraft::new(AttributeFlags(0), false, 2.5, TextStyleId::STANDARD)
    };
    assert!(draft.problem().is_some());
}
