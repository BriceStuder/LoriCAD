//! The container before R2004 (Open Design Specification chapter 3): no
//! pages, no compression and no masked header. The file header lists the
//! sections by number, each with its address and size, and every address in
//! the object map is a position in the file itself.
//!
//! From 0x15: a 32-bit count of section locators, then for each a byte (its
//! number), a 32-bit address and a 32-bit size; then a CRC of everything
//! before it, XORed with a value set by the count, and a sentinel.

use crate::checksum::crc16;
use crate::container::section_names;
use crate::cursor::Cursor;
use crate::error::{DwgError, DwgErrorKind, DwgStage};
use crate::section_map::SectionInfo;

const LOCATORS_AT: usize = 0x15;

/// The most locators a file may list. AutoCAD 2000 writes six, R14 five.
const MAX_LOCATORS: u32 = 16;

pub(crate) const FILE_HEADER_END: [u8; 16] = [
    0x95, 0xA0, 0x4E, 0x28, 0x99, 0x82, 0x1A, 0xE5, 0x5E, 0x41, 0xE0, 0x5F, 0x9D, 0x3A, 0x4D, 0x00,
];

/// What the file header's CRC is XORed with, by number of locators (§3.2.1).
fn crc_mask(count: u32) -> Option<u16> {
    match count {
        3 => Some(0xA598),
        4 => Some(0x8101),
        5 => Some(0x3CC4),
        6 => Some(0x8461),
        _ => None,
    }
}

/// The name of the section a locator number stands for. The objects have no
/// locator: they lie between the classes and the object map.
fn name_of(number: u8) -> Option<&'static str> {
    match number {
        0 => Some(section_names::HEADER),
        1 => Some(section_names::CLASSES),
        2 => Some(section_names::HANDLES),
        3 => Some("AcDb:ObjFreeSpace"),
        4 => Some("AcDb:Template"),
        5 => Some(section_names::AUX_HEADER),
        _ => None,
    }
}

/// One section of a flat file: where it is in the file.
#[derive(Clone, Debug)]
pub(crate) struct FlatSection {
    pub info: SectionInfo,
    pub address: u64,
}

fn section(name: &str, id: u32, address: u64, size: u64) -> FlatSection {
    FlatSection {
        info: SectionInfo {
            name: name.to_owned(),
            id,
            size,
            compressed: false,
            encrypted: 0,
            max_page_size: 0,
            pages: Vec::new(),
        },
        address,
    }
}

/// Reads the section locators and checks the file header's CRC and end
/// sentinel. Every section must lie inside the file; an empty one (the free
/// space of a drawing without any) is left out. The objects are given as a
/// section spanning the whole file, since the map's addresses are absolute.
pub(crate) fn parse_locators(bytes: &[u8]) -> Result<Vec<FlatSection>, DwgError> {
    let stage = DwgStage::FileHeader;
    let invalid = || DwgError::new(DwgErrorKind::InvalidHeader, stage);
    let mut c = Cursor::new(bytes, stage);
    c.skip(LOCATORS_AT)?;
    let count = c.u32()?;
    let mask = crc_mask(count).filter(|_| count <= MAX_LOCATORS);
    let mask = mask.ok_or_else(invalid)?;
    let file_len = bytes.len() as u64;
    let mut sections = Vec::new();
    for _ in 0..count {
        let number = c.u8()?;
        let address = u64::from(c.u32()?);
        let size = u64::from(c.u32()?);
        if address.checked_add(size).is_none_or(|end| end > file_len) {
            return Err(DwgError::new(DwgErrorKind::Truncated, stage).at(address));
        }
        let name = name_of(number).ok_or_else(invalid)?;
        if size != 0 {
            sections.push(section(name, u32::from(number), address, size));
        }
    }
    let covered = c.position();
    let stored = c.u16()?;
    if crc16(0, bytes.get(..covered).unwrap_or(&[])) ^ mask != stored {
        return Err(DwgError::new(DwgErrorKind::ChecksumMismatch, stage));
    }
    if c.take(16)? != FILE_HEADER_END {
        return Err(invalid());
    }
    sections.push(section(section_names::OBJECTS, u32::MAX, 0, file_len));
    Ok(sections)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file header with these locators, its CRC and sentinel, padded with
    /// zeros to `len` bytes.
    fn file(locators: &[(u8, u32, u32)], len: usize) -> Vec<u8> {
        let mut out = b"AC1015".to_vec();
        out.resize(LOCATORS_AT, 0);
        out.extend((locators.len() as u32).to_le_bytes());
        for &(number, address, size) in locators {
            out.push(number);
            out.extend(address.to_le_bytes());
            out.extend(size.to_le_bytes());
        }
        let crc = crc16(0, &out) ^ crc_mask(locators.len() as u32).unwrap();
        out.extend(crc.to_le_bytes());
        out.extend(FILE_HEADER_END);
        out.resize(len, 0);
        out
    }

    const SIX: [(u8, u32, u32); 6] = [
        (0, 0x100, 0x20),
        (1, 0x120, 0x10),
        (2, 0x180, 0x8),
        (3, 0, 0),
        (4, 0x188, 4),
        (5, 0x61, 0x7B),
    ];

    #[test]
    fn locators_become_named_sections_and_the_objects_span_the_file() {
        let found = parse_locators(&file(&SIX, 0x200)).unwrap();
        let names: Vec<_> = found.iter().map(|s| s.info.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "AcDb:Header",
                "AcDb:Classes",
                "AcDb:Handles",
                "AcDb:Template",
                "AcDb:AuxHeader",
                "AcDb:AcDbObjects"
            ],
            "the empty free-space section is left out"
        );
        assert_eq!((found[2].address, found[2].info.size), (0x180, 8));
        let objects = found.last().unwrap();
        assert_eq!((objects.address, objects.info.size), (0, 0x200));
    }

    #[test]
    fn the_crc_is_masked_by_the_locator_count() {
        // AutoCAD R14 lists five sections, with its own mask.
        assert!(parse_locators(&file(&SIX[..5], 0x200)).is_ok());
        let mut damaged = file(&SIX, 0x200);
        damaged[0x1A] ^= 1;
        let err = parse_locators(&damaged).unwrap_err();
        assert_eq!(err.kind, DwgErrorKind::ChecksumMismatch);
    }

    #[test]
    fn a_section_past_the_end_or_a_bad_sentinel_is_refused() {
        let err = parse_locators(&file(&SIX, 0x184)).unwrap_err();
        assert_eq!(err.kind, DwgErrorKind::Truncated);
        let mut damaged = file(&SIX, 0x200);
        damaged[0x19 + 6 * 9 + 2] ^= 1;
        let err = parse_locators(&damaged).unwrap_err();
        assert_eq!(err.kind, DwgErrorKind::InvalidHeader);
        let mut unknown = SIX;
        unknown[3].0 = 9;
        let err = parse_locators(&file(&unknown, 0x200)).unwrap_err();
        assert_eq!(err.kind, DwgErrorKind::InvalidHeader);
    }
}
