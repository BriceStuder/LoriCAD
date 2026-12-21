//! LoriCAD's "+1" numbering of an attribute definition in DXF. AutoCAD has
//! no such switch, so an `ATTDEF` that has it carries XDATA under LoriCAD's
//! registered application, as a Model-tab freeze does (see
//! [`super::model_freeze`]): `1001 LORICAD`, `1000 AutoIncrement`, `1070 1`.

use loricad_core::{AttributeDefinition, Document, Entity};

use super::model_freeze::APP;
use super::write::Out;

/// The marker naming the switch inside the application's data.
pub(super) const AUTO_INCREMENT: &str = "AutoIncrement";

/// Whether any attribute definition, in a block or loose in the drawing,
/// numbers itself (and so the APPID is needed).
pub(super) fn any(document: &Document) -> bool {
    let numbered = |e: &Entity| matches!(e, Entity::AttributeDefinition(d) if d.numbered);
    document
        .blocks()
        .iter()
        .any(|b| b.entities.iter().any(|e| numbered(&e.entity)))
        || document.objects().iter().any(|o| numbered(&o.entity))
}

/// The definition's XDATA, last in its `ATTDEF` record; nothing when it does
/// not number itself.
pub(super) fn write(out: &mut Out, d: &AttributeDefinition) {
    if d.numbered {
        out.pair(1001, APP);
        out.pair(1000, AUTO_INCREMENT);
        out.pair(1070, 1);
    }
}

/// Whether the LoriCAD section of `groups` (`code`, `value` pairs, the
/// record's XDATA among them) holds `marker` followed by a non-zero `1070`.
pub(super) fn switch_on<'a>(
    groups: impl Iterator<Item = (i32, &'a str)> + Clone,
    marker: &str,
) -> bool {
    let mut section = groups
        .skip_while(|&(code, value)| !(code == 1001 && value.trim() == APP))
        .skip(1)
        .take_while(|&(code, _)| code != 1001);
    section
        .by_ref()
        .any(|(code, value)| code == 1000 && value.trim() == marker)
        && section.next().is_some_and(|(code, value)| {
            code == 1070 && value.trim().parse::<i64>().is_ok_and(|v| v != 0)
        })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use loricad_core::block::{AttributeFlags, AttributeText, FieldText};
    use loricad_core::{
        Attributes, BlockDef, BlockEntity, BlockObjectId, Insert, LayerId, Point, TextStyleId,
    };

    use super::*;
    use crate::dxf::{read::read, write2000::write};

    fn definition(doc: &mut Document, tag: &str, numbered: bool) -> AttributeDefinition {
        AttributeDefinition {
            id: doc.allocate_attribute_definition_id(),
            tag: tag.into(),
            prompt: String::new(),
            default_value: FieldText::from("P"),
            flags: AttributeFlags(0),
            lock_position: false,
            field_length: 0,
            numbered,
            text: AttributeText::new(Point::default(), 2.5, TextStyleId::STANDARD),
        }
    }

    /// A block "Mark" with a numbered definition and a plain one, inserted
    /// once.
    fn drawing(numbered: bool) -> Document {
        let mut doc = Document::default();
        let defs = [
            definition(&mut doc, "NUMBER", numbered),
            definition(&mut doc, "ROOM", false),
        ];
        let block = Arc::new(BlockDef {
            unit: Default::default(),
            id: doc.allocate_block_id(),
            name: "Mark".into(),
            base: Point::default(),
            description: String::new(),
            entities: defs
                .iter()
                .enumerate()
                .map(|(i, d)| BlockEntity {
                    id: BlockObjectId(i as u64),
                    entity: Entity::AttributeDefinition(Box::new(d.clone())),
                    attrs: Attributes::on_layer(LayerId::DEFAULT),
                })
                .collect(),
            dynamic: None,
        });
        doc.push_block(block.clone());
        let mut insert = Insert::new(block.clone(), Point::new(5.0, 5.0));
        insert.attributes = block.new_references(|d| d.default_value.clone());
        doc.add(Entity::Insert(Box::new(insert)));
        doc
    }

    fn numbered_tags(doc: &Document) -> Vec<String> {
        doc.blocks()
            .iter()
            .flat_map(|b| b.attribute_definitions())
            .filter(|(_, d)| d.numbered)
            .map(|(_, d)| d.tag.clone())
            .collect()
    }

    fn text(doc: &Document) -> String {
        String::from_utf8_lossy(&write(doc).unwrap().bytes).replace("\r\n", "\n")
    }

    #[test]
    fn a_numbered_definition_round_trips_through_its_xdata() {
        let doc = drawing(true);
        let text = text(&doc);
        assert!(text.contains("AcDbRegAppTableRecord\n  2\nLORICAD"));
        assert_eq!(text.matches("1000\nAutoIncrement").count(), 1);
        let back = read(text.as_bytes()).unwrap().document;
        assert_eq!(numbered_tags(&back), ["NUMBER"]);
    }

    #[test]
    fn nothing_is_written_when_no_definition_numbers_itself() {
        let text = text(&drawing(false));
        assert!(!text.contains("LORICAD"));
        let back = read(text.as_bytes()).unwrap().document;
        assert!(numbered_tags(&back).is_empty());
    }

    #[test]
    fn only_a_non_zero_switch_in_our_section_counts() {
        let on = |pairs: &[(i32, &str)]| switch_on(pairs.iter().copied(), AUTO_INCREMENT);
        assert!(on(&[(1001, APP), (1000, AUTO_INCREMENT), (1070, "1")]));
        assert!(!on(&[(1001, APP), (1000, AUTO_INCREMENT), (1070, "0")]));
        assert!(!on(&[(1001, "OTHER"), (1000, AUTO_INCREMENT), (1070, "1")]));
        assert!(!on(&[
            (1001, APP),
            (1001, "OTHER"),
            (1000, AUTO_INCREMENT),
            (1070, "1")
        ]));
        assert!(!on(&[(1000, AUTO_INCREMENT), (1070, "1")]));
    }
}
