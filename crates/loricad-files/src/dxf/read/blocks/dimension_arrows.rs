//! Arrowhead blocks a dimension's picture places. The picture (`*D…`) is not
//! read, since a dimension is rebuilt from its points and its style names the
//! arrow, so a block only that picture inserts (`_CLOSEDFILLED` and the like,
//! which hold a SOLID) is left out: reading it would skip the SOLID and say so,
//! and the file would look like a lossy import. The same goes for the
//! arrowheads we write, which only a style or a dimension names: the pictures
//! we write hold their own lines.

use std::collections::HashSet;

use super::super::{decode, Record};

/// The arrowhead blocks we write (`write2000/arrows.rs`), lower-cased. They
/// are AutoCAD's own: a block by one of these names is an arrowhead to it.
const ARROWHEADS: [&str; 3] = ["_none", "_oblique", "_open"];

/// The lower-cased names of the blocks inserted by dimension pictures, and
/// of the arrowheads we write, that nothing else places (no entity and no other
/// block).
pub(super) fn only_for_dimensions(records: &[Record]) -> HashSet<String> {
    let mut container = String::new();
    let mut arrows = HashSet::new();
    let mut elsewhere = HashSet::new();
    for record in records {
        match record.name.as_str() {
            "BLOCK" => {
                container = decode(record.text(2).unwrap_or("")).to_lowercase();
                if ARROWHEADS.contains(&container.as_str()) {
                    arrows.insert(container.clone());
                }
            }
            "ENDBLK" => container.clear(),
            "INSERT" => {
                let name = decode(record.text(2).unwrap_or("")).to_lowercase();
                if container.starts_with("*d") {
                    arrows.insert(name);
                } else {
                    elsewhere.insert(name);
                }
            }
            _ => {}
        }
    }
    arrows.retain(|name| !elsewhere.contains(name));
    arrows
}

#[cfg(test)]
mod tests {
    use crate::dxf::read::read;

    fn file(blocks: &[(i32, &str)], entities: &[(i32, &str)]) -> Vec<u8> {
        let mut pairs: Vec<(i32, &str)> = vec![(0, "SECTION"), (2, "BLOCKS")];
        pairs.extend_from_slice(blocks);
        pairs.extend([(0, "ENDSEC"), (0, "SECTION"), (2, "ENTITIES")]);
        pairs.extend_from_slice(entities);
        pairs.extend([(0, "ENDSEC"), (0, "EOF")]);
        let mut text = String::new();
        for (code, value) in pairs {
            text.push_str(&format!("{code:>3}\r\n{value}\r\n"));
        }
        text.into_bytes()
    }

    fn block<'a>(name: &'a str, body: &[(i32, &'a str)]) -> Vec<(i32, &'a str)> {
        let mut out = vec![(0, "BLOCK"), (8, "0"), (2, name), (70, "0")];
        out.extend_from_slice(body);
        out.push((0, "ENDBLK"));
        out
    }

    const SOLID: [(i32, &str); 10] = [
        (0, "SOLID"),
        (8, "0"),
        (10, "0"),
        (20, "0"),
        (11, "1"),
        (21, "0"),
        (12, "0"),
        (22, "1"),
        (13, "1"),
        (23, "1"),
    ];

    fn insert(name: &str) -> Vec<(i32, &str)> {
        vec![(0, "INSERT"), (8, "0"), (2, name), (10, "0"), (20, "0")]
    }

    #[test]
    fn an_arrow_only_a_dimension_picture_places_is_not_read_or_reported() {
        let mut blocks = block("*D1", &insert("_CLOSEDFILLED"));
        blocks.extend(block("_CLOSEDFILLED", &SOLID));
        let loaded = read(&file(&blocks, &[])).unwrap();
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        assert!(loaded.document.blocks().is_empty());
    }

    #[test]
    fn an_arrowhead_we_write_is_a_block_only_when_the_drawing_places_it() {
        let blocks = [block("_None", &[]), block("_Open", &SOLID)].concat();
        let loaded = read(&file(&blocks, &insert("_OPEN"))).unwrap();
        let names: Vec<_> = loaded.document.blocks().iter().map(|b| &b.name).collect();
        assert_eq!(names, ["_Open"]);
        let loaded = read(&file(&blocks, &[])).unwrap();
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        assert!(loaded.document.blocks().is_empty());
    }

    #[test]
    fn an_arrow_block_the_drawing_also_places_is_still_a_block() {
        let mut blocks = block("*D1", &insert("Arrow"));
        blocks.extend(block("Arrow", &SOLID));
        let loaded = read(&file(&blocks, &insert("Arrow"))).unwrap();
        assert_eq!(loaded.document.blocks().len(), 1);
    }

    #[test]
    fn a_block_another_block_places_is_still_a_block() {
        let mut blocks = block("*D1", &insert("Arrow"));
        blocks.extend(block("Arrow", &SOLID));
        blocks.extend(block("Outer", &insert("Arrow")));
        let loaded = read(&file(&blocks, &insert("Outer"))).unwrap();
        assert_eq!(loaded.document.blocks().len(), 2);
    }
}
