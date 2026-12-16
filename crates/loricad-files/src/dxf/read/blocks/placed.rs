//! Which blocks the file places. A dimension's picture (`*D…`) that no INSERT
//! places is not read at all: the dimension is rebuilt from its points, so
//! counting what the picture holds (the SOLID of a closed filled arrowhead) as
//! skipped would make a file that loses nothing look like a lossy import.

use std::collections::HashSet;

use super::super::{decode, Record};

/// The lower-cased names of the blocks any INSERT in the file places.
pub(super) fn inserted_names(records: &[Record]) -> HashSet<String> {
    records
        .iter()
        .filter(|r| r.name == "INSERT")
        .map(|r| decode(r.text(2).unwrap_or("")).to_lowercase())
        .collect()
}

/// Whether the block of this lower-cased name is a dimension's picture that
/// nothing in `inserted` places.
pub(super) fn is_unplaced_picture(key: &str, inserted: &HashSet<String>) -> bool {
    key.starts_with("*d") && !inserted.contains(key)
}

#[cfg(test)]
mod tests {
    use loricad_core::Entity;

    use crate::dxf::read::read;

    const LINE: &str = "0\nLINE\n8\n0\n10\n0\n20\n0\n11\n1\n21\n0\n";
    const SOLID: &str = "0\nSOLID\n8\n0\n10\n0\n20\n0\n11\n1\n21\n0\n12\n0\n22\n1\n13\n1\n23\n1\n";
    const DIMENSION: &str = "0\nDIMENSION\n8\n0\n2\n*D1\n10\n0\n20\n5\n70\n32\n\
                             13\n0\n23\n0\n14\n10\n24\n0\n50\n0\n";

    /// A file whose block `name` holds a line and a SOLID.
    fn file(name: &str, entities: &str) -> Vec<u8> {
        format!(
            "0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n8\n0\n2\n{name}\n70\n1\n10\n0\n20\n0\n\
             {LINE}{SOLID}0\nENDBLK\n0\nENDSEC\n\
             0\nSECTION\n2\nENTITIES\n{entities}0\nENDSEC\n0\nEOF\n"
        )
        .into_bytes()
    }

    #[test]
    fn what_a_dimension_picture_holds_is_not_read_or_reported() {
        let loaded = read(&file("*D1", DIMENSION)).unwrap();
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        assert!(loaded.document.blocks().is_empty());
        assert_eq!(loaded.document.len(), 1);
        let dimension = &loaded.document.objects()[0].entity;
        assert!(matches!(dimension, Entity::Dimension(_)));
    }

    #[test]
    fn a_dimension_picture_an_insert_places_is_read_and_reported() {
        let insert = "0\nINSERT\n8\n0\n2\n*d1\n10\n5\n20\n6\n";
        let loaded = read(&file("*D1", insert)).unwrap();
        assert_eq!(loaded.document.blocks().len(), 1);
        assert_eq!(loaded.document.blocks()[0].entities.len(), 1);
        assert_eq!(loaded.document.len(), 1);
        assert!(
            loaded.warnings.iter().any(|w| w.contains("1 SOLID")),
            "{:?}",
            loaded.warnings
        );
    }

    #[test]
    fn a_solid_in_any_other_block_is_still_reported() {
        let loaded = read(&file("Plate", "")).unwrap();
        assert!(
            loaded.warnings.iter().any(|w| w.contains("1 SOLID")),
            "{:?}",
            loaded.warnings
        );
    }
}
