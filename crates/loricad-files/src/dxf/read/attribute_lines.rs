//! Multiline attributes from DXF (AutoCAD 2008 on). AutoCAD writes the usual
//! single-line text with an empty value, then, after the attribute's own
//! groups, a 71 of 2 (`ATTRIB`) or 4 (`ATTDEF`), and from a group
//! `101 Embedded Object` on, a multiline text body that holds the value
//! (`3` chunks, then `1`) and the boundary width (41).
//!
//! The record is split at that marker, so its own groups (the 11 alignment
//! point and 71 come twice) are read as they always are, and the text's
//! generation flags (71) are read only before the attribute's own part,
//! where the multiline 71 cannot be mistaken for them.

use loricad_core::block::AttributeLines;
use loricad_core::text::percent_codes;

use super::{decode, Record};

/// What the embedded text of a multiline attribute gives it.
pub(super) struct Embedded {
    pub lines: AttributeLines,
    /// The value, as multiline-text contents.
    pub contents: String,
}

/// The record's own groups, and its embedded text when it is multiline.
pub(super) fn split(record: &Record) -> (Record, Option<Embedded>) {
    let Some(at) = record
        .groups
        .iter()
        .position(|g| g.code == 101 && g.value.trim() == "Embedded Object")
    else {
        return (record.clone(), None);
    };
    let own = Record {
        name: record.name.clone(),
        groups: record.groups[..at].to_vec(),
    };
    let body = Record {
        name: "MTEXT".into(),
        groups: record.groups[at + 1..].to_vec(),
    };
    // The chunks (3) come first and the last (1) ends the contents.
    let contents: String = body
        .groups
        .iter()
        .filter(|g| g.code == 3 || g.code == 1)
        .map(|g| g.value.as_str())
        .collect();
    let width = body.number(41).filter(|w| *w >= 0.0).unwrap_or(0.0);
    let embedded = Embedded {
        lines: AttributeLines { width },
        contents: percent_codes(&decode(&contents), true),
    };
    (own, Some(embedded))
}

/// The text's generation flags (71): 2 backward, 4 upside down, read
/// before the attribute's own part.
pub(super) fn generation_flags(record: &Record) -> u8 {
    record
        .groups
        .iter()
        .take_while(|g| !(g.code == 100 && g.value.trim().starts_with("AcDbAttribute")))
        .find(|g| g.code == 71)
        .and_then(|g| g.value.trim().parse::<i64>().ok())
        .map_or(0, |v| (v & 0xFF) as u8)
}

#[cfg(test)]
mod tests {
    use loricad_core::block::{AttributeLines, FieldText, TextHorizontal, TextVertical};
    use loricad_core::Entity;

    use super::super::read;

    /// A block holding AutoCAD 2018's multiline ATTDEF, inserted once with
    /// its ATTRIB holding `value`; `backward` adds the text's own 71.
    fn file(value: &str, backward: bool) -> Vec<u8> {
        let mut pairs: Vec<(i32, &str)> = vec![(0, "SECTION"), (2, "BLOCKS")];
        pairs.extend([
            (0, "BLOCK"),
            (8, "0"),
            (2, "MECA"),
            (70, "2"),
            (10, "0"),
            (20, "0"),
        ]);
        pairs.extend([
            (0, "ATTDEF"),
            (100, "AcDbEntity"),
            (8, "0"),
            (100, "AcDbText"),
            (10, "-100.95"),
            (20, "17.25"),
            (40, "3.5"),
            (1, ""),
            (72, "1"),
            (11, "-95.0"),
            (21, "19.0"),
            (100, "AcDbAttributeDefinition"),
            (280, "0"),
            (3, "Titre"),
            (2, "TITRE"),
            (70, "0"),
            (74, "2"),
            (280, "1"),
            (71, "4"),
            (72, "0"),
            (11, "-95.0"),
            (21, "19.0"),
            (101, "Embedded Object"),
            (10, "-95.0"),
            (20, "19.0"),
            (40, "3.5"),
            (41, "48.0"),
            (46, "0.0"),
            (71, "5"),
            (72, "5"),
            (1, "Sans titre"),
            (73, "1"),
            (44, "1.0"),
        ]);
        pairs.extend([
            (0, "ENDBLK"),
            (0, "ENDSEC"),
            (0, "SECTION"),
            (2, "ENTITIES"),
        ]);
        pairs.extend([
            (0, "INSERT"),
            (8, "0"),
            (66, "1"),
            (2, "MECA"),
            (10, "0"),
            (20, "0"),
        ]);
        pairs.extend([
            (0, "ATTRIB"),
            (100, "AcDbEntity"),
            (8, "0"),
            (100, "AcDbText"),
            (10, "-95.0"),
            (20, "17.25"),
            (40, "3.5"),
            (1, ""),
        ]);
        if backward {
            pairs.push((71, "2"));
        }
        pairs.extend([
            (72, "1"),
            (11, "-95.0"),
            (21, "19.0"),
            (100, "AcDbAttribute"),
            (280, "0"),
            (2, "TITRE"),
            (70, "0"),
            (74, "2"),
            (280, "1"),
            (71, "2"),
            (72, "1"),
            (11, "-95.0"),
            (21, "19.0"),
            (101, "Embedded Object"),
            (10, "-95.0"),
            (20, "19.0"),
            (40, "3.5"),
            (41, "48.0"),
            (46, "0.0"),
            (71, "5"),
            (72, "5"),
            (1, value),
            (73, "1"),
            (44, "1.0"),
        ]);
        pairs.extend([(0, "SEQEND"), (0, "ENDSEC"), (0, "EOF")]);
        let mut text = String::new();
        for (code, value) in pairs {
            text.push_str(&format!("{code:>3}\r\n{value}\r\n"));
        }
        text.into_bytes()
    }

    fn title(bytes: &[u8]) -> loricad_core::block::AttributeReference {
        let loaded = read(bytes).unwrap();
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        loaded.document.validate().unwrap();
        match &loaded.document.objects()[0].entity {
            Entity::Insert(i) => i.attributes[0].clone(),
            _ => panic!("an insert"),
        }
    }

    #[test]
    fn autocad_s_multiline_attribute_comes_in_with_its_value_and_box() {
        let r = title(&file("{\\LUn titre soulign\\U+00e9.\\P}Mais", false));
        assert_eq!(
            r.value,
            FieldText::Literal("{\\LUn titre soulign\u{e9}.\\P}Mais".into())
        );
        assert_eq!(r.text.lines, Some(AttributeLines { width: 48.0 }));
        assert_eq!(
            (r.text.horizontal, r.text.vertical),
            (TextHorizontal::Center, TextVertical::Middle)
        );
        assert!(r.lock_position);
        assert_eq!(
            r.text.generation_flags, 0,
            "the multiline 71 is not a mirror"
        );
    }

    #[test]
    fn the_text_s_own_71_is_still_read() {
        assert_eq!(title(&file("a", true)).text.generation_flags, 2);
    }

    #[test]
    fn the_definition_takes_its_default_from_the_embedded_text() {
        let loaded = read(&file("a", false)).unwrap();
        let Entity::Insert(i) = &loaded.document.objects()[0].entity else {
            panic!("an insert")
        };
        let (_, d) = i.block.attribute_definitions().next().unwrap();
        assert_eq!(d.default_value, FieldText::Literal("Sans titre".into()));
        assert_eq!(d.prompt, "Titre");
        assert_eq!(d.text.lines, Some(AttributeLines { width: 48.0 }));
    }
}
