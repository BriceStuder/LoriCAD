//! The R2007 container (Open Design Specification chapter 5): a Reed-Solomon
//! coded file header at 0x80, a page map and a section map in system pages,
//! and data pages, all checked by 64-bit CRCs.
//!
//! Reed-Solomon coding adds parity bytes that could repair a damaged page.
//! The code is systematic, so the data bytes are read as they are and the
//! parity is ignored: a damaged page fails its CRC and the file is refused,
//! not repaired.
//!
//! Where the AutoCAD files differ from the specification's text, the files
//! win and the place says so: a section name's length counts bytes, the
//! terminating zero included, not characters.

use std::sync::atomic::AtomicBool;

use crate::checksum21::{mirrored, normal, update_seed1, update_seed2};
use crate::compression21::decompress;
use crate::cursor::Cursor;
use crate::error::{DwgError, DwgErrorKind, DwgStage};
use crate::limits::{check, DwgLimits};
use crate::pages21::{
    corrupt, deinterleave, mismatch, Layout21, Page21, PageMap, Section21, BLOCK, PAGES_START,
};
use crate::section_map::{PageRef, SectionInfo};

const FILE_HEADER_AT: usize = 0x80;
/// The decompressed file header (§5.2).
const FILE_HEADER_SIZE: usize = 0x110;
/// Reed-Solomon data bytes per 255-byte block of a system page.
const SYSTEM_K: usize = 239;

/// A system page as the file header describes it (§5.3).
struct SystemPage {
    offset: u64,
    compressed: u64,
    uncompressed: u64,
    repeats: u64,
    crc_compressed: u64,
    crc_uncompressed: u64,
}

/// What the file header says (§5.2).
struct FileHeader {
    page_map: SystemPage,
    section_map_id: u64,
    section_map: SystemPage,
    crc_seed: u64,
}

fn parse_file_header(bytes: &[u8]) -> Result<FileHeader, DwgError> {
    let stage = DwgStage::FileHeader;
    let raw = bytes
        .get(FILE_HEADER_AT..FILE_HEADER_AT + 3 * BLOCK)
        .ok_or_else(|| DwgError::new(DwgErrorKind::Truncated, stage))?;
    let block = deinterleave(raw, 3, SYSTEM_K);
    let mut c = Cursor::new(&block, stage);
    c.skip(16)?; // the CRC of the checking sequence, and that sequence
    let crc = c.u64()?;
    let length = c.i32()?;
    c.skip(4)?;
    let stored = c.take(length.unsigned_abs() as usize)?;
    if normal(update_seed2(0, stored.len()), stored) != crc {
        return Err(mismatch(stage, FILE_HEADER_AT as u64));
    }
    let mut header = [0u8; FILE_HEADER_SIZE];
    if length > 0 {
        if decompress(stored, &mut header)? != FILE_HEADER_SIZE {
            return Err(DwgError::new(DwgErrorKind::InvalidCompression, stage));
        }
    } else if stored.len() == FILE_HEADER_SIZE {
        header.copy_from_slice(stored);
    } else {
        return Err(DwgError::new(DwgErrorKind::InvalidHeader, stage));
    }
    let stored_crc = header[FILE_HEADER_SIZE - 8..].to_vec();
    header[FILE_HEADER_SIZE - 8..].fill(0);
    let crc = normal(update_seed2(0, FILE_HEADER_SIZE), &header);
    if crc.to_le_bytes()[..] != stored_crc[..] {
        return Err(mismatch(stage, FILE_HEADER_AT as u64));
    }
    let field = |at: usize| Cursor::new(header.get(at..).unwrap_or(&[]), stage).u64();
    Ok(FileHeader {
        page_map: SystemPage {
            offset: field(0x38)?,
            compressed: field(0x50)?,
            uncompressed: field(0x58)?,
            repeats: field(0x18)?,
            crc_compressed: field(0x10)?,
            crc_uncompressed: field(0x80)?,
        },
        section_map_id: field(0xC0)?,
        section_map: SystemPage {
            offset: 0,
            compressed: field(0xB0)?,
            uncompressed: field(0xC8)?,
            repeats: field(0xD8)?,
            crc_compressed: field(0xD0)?,
            crc_uncompressed: field(0xA8)?,
        },
        crc_seed: field(0xF0)?,
    })
}

/// Reads a system page (§5.3): its data, padded to 8 bytes and repeated
/// `repeats` times, Reed-Solomon coded in interleaved blocks.
fn read_system_page(
    bytes: &[u8],
    page: &SystemPage,
    seed: u64,
    stage: DwgStage,
    limits: &DwgLimits,
) -> Result<Vec<u8>, DwgError> {
    let at = PAGES_START.saturating_add(page.offset);
    check(
        stage,
        "section size",
        page.uncompressed,
        limits.max_section_bytes,
    )?;
    if page.compressed > page.uncompressed || page.repeats == 0 {
        return Err(corrupt(stage, at));
    }
    let aligned = page.compressed.div_ceil(8) * 8;
    let blocks = aligned
        .checked_mul(page.repeats)
        .map(|n| n.div_ceil(SYSTEM_K as u64))
        .filter(|&b| b <= limits.max_page_bytes / BLOCK as u64)
        .ok_or_else(|| corrupt(stage, at))? as usize;
    let start = usize::try_from(at).map_err(|_| corrupt(stage, at))?;
    let raw = bytes
        .get(start..)
        .and_then(|rest| rest.get(..blocks * BLOCK))
        .ok_or_else(|| DwgError::new(DwgErrorKind::Truncated, stage).at(at))?;
    let mut data = deinterleave(raw, blocks, SYSTEM_K);
    data.truncate(page.compressed as usize);
    if mirrored(update_seed1(seed, data.len()), &data) != page.crc_compressed {
        return Err(mismatch(stage, at));
    }
    if page.compressed < page.uncompressed {
        let mut out = vec![0u8; page.uncompressed as usize];
        if decompress(&data, &mut out)? != out.len() {
            return Err(DwgError::new(DwgErrorKind::InvalidCompression, stage).at(at));
        }
        data = out;
    }
    if mirrored(update_seed1(seed, data.len()), &data) != page.crc_uncompressed {
        return Err(mismatch(stage, at));
    }
    Ok(data)
}

/// The page map (§5.2): pairs of size and id, each page following the one
/// before. A negative id marks a page that is not in use.
fn parse_page_map(data: &[u8], limits: &DwgLimits) -> Result<PageMap, DwgError> {
    let stage = DwgStage::PageMap;
    let mut c = Cursor::new(data, stage);
    let (mut map, mut offset) = (PageMap::new(), 0u64);
    while !c.is_empty() {
        check(
            stage,
            "page count",
            map.len() as u64 + 1,
            limits.max_section_pages,
        )?;
        let size = c.u64()?;
        let id = c.u64()? as i64;
        if id > 0 && map.insert(id as u64, (offset, size)).is_some() {
            return Err(corrupt(stage, offset));
        }
        offset = offset
            .checked_add(size)
            .ok_or_else(|| corrupt(stage, offset))?;
    }
    Ok(map)
}

fn section_name(raw: &[u8]) -> Result<String, DwgError> {
    let units: Vec<u16> = raw
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&p| u16::from_le_bytes(p))
        .take_while(|&u| u != 0)
        .collect();
    String::from_utf16(&units).map_err(|_| corrupt(DwgStage::SectionMap, 0))
}

/// The section map (§5.2): each section's sizes, name and pages.
fn parse_section_map(
    data: &[u8],
    pages: &PageMap,
    limits: &DwgLimits,
) -> Result<(Vec<SectionInfo>, Vec<Section21>), DwgError> {
    let stage = DwgStage::SectionMap;
    let mut c = Cursor::new(data, stage);
    let (mut infos, mut sections) = (Vec::new(), Vec::new());
    while !c.is_empty() {
        check(
            stage,
            "section count",
            infos.len() as u64 + 1,
            limits.max_collection_items,
        )?;
        let (size, max_size, encrypted) = (c.u64()?, c.u64()?, c.u64()?);
        c.skip(8)?; // hash code
        let name_bytes = c.u64()?;
        c.skip(8)?;
        let (encoding, page_count) = (c.u64()?, c.u64()?);
        // In bytes, the terminating zero included (the text says characters).
        let name = section_name(c.take(name_bytes as usize)?)?;
        check(stage, "section pages", page_count, limits.max_section_pages)?;
        if page_count.saturating_mul(56) > c.remaining() as u64 || ![1, 4].contains(&encoding) {
            return Err(corrupt(stage, 0).in_section(&name));
        }
        let mut list: Vec<Page21> = Vec::with_capacity(page_count as usize);
        for _ in 0..page_count {
            let start = c.u64()?;
            c.skip(8)?; // page size
            let page = Page21 {
                start,
                id: c.u64()?,
                uncompressed: c.u64()?,
                compressed: c.u64()?,
                checksum: c.u64()?,
                crc: c.u64()?,
            };
            let after = list.last().map_or(0, |p| p.start + p.uncompressed);
            let fits = start >= after
                && start
                    .checked_add(page.uncompressed)
                    .is_some_and(|e| e <= size);
            if !pages.contains_key(&page.id) || !fits {
                return Err(corrupt(stage, 0).in_section(&name));
            }
            list.push(page);
        }
        let refs = list.iter().map(|p| PageRef {
            number: p.id as u32,
            data_size: p.compressed as u32,
            start: p.start,
        });
        infos.push(SectionInfo {
            name,
            id: infos.len() as u32,
            size,
            compressed: list.iter().any(|p| p.compressed < p.uncompressed),
            encrypted: encrypted.min(2) as u32,
            max_page_size: u32::try_from(max_size).map_err(|_| corrupt(stage, 0))?,
            pages: refs.collect(),
        });
        sections.push(Section21 {
            encoding,
            pages: list,
        });
    }
    Ok((infos, sections))
}

/// Reads the file header, the page map and the section map, checking their
/// CRCs.
pub(crate) fn open(
    bytes: &[u8],
    limits: &DwgLimits,
    cancelled: &AtomicBool,
) -> Result<(Layout21, Vec<SectionInfo>), DwgError> {
    crate::check_cancelled(cancelled, DwgStage::FileHeader)?;
    let mut header = parse_file_header(bytes)?;
    let seed = header.crc_seed;
    let data = read_system_page(bytes, &header.page_map, seed, DwgStage::PageMap, limits)?;
    let pages = parse_page_map(&data, limits)?;
    crate::check_cancelled(cancelled, DwgStage::SectionMap)?;
    let stage = DwgStage::SectionMap;
    let &(offset, _) = pages
        .get(&header.section_map_id)
        .ok_or_else(|| corrupt(stage, 0))?;
    header.section_map.offset = offset;
    let data = read_system_page(bytes, &header.section_map, seed, stage, limits)?;
    let (infos, sections) = parse_section_map(&data, &pages, limits)?;
    let layout = Layout21 {
        pages,
        sections,
        crc_seed: seed,
    };
    Ok((layout, infos))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_map_lays_pages_end_to_end() {
        let mut data = Vec::new();
        for (size, id) in [(0x400u64, 1i64), (0x100, -2), (0x200, 3)] {
            data.extend(size.to_le_bytes());
            data.extend(id.to_le_bytes());
        }
        let map = parse_page_map(&data, &DwgLimits::default()).unwrap();
        assert_eq!(map.get(&1), Some(&(0, 0x400)));
        assert_eq!(map.get(&2), None, "a negative id is a page not in use");
        assert_eq!(map.get(&3), Some(&(0x500, 0x200)));
    }

    #[test]
    fn a_section_name_counts_bytes_with_its_zero() {
        let raw: Vec<u8> = "AcDb:Header\0"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(raw.len(), 24);
        assert_eq!(section_name(&raw).as_deref(), Ok("AcDb:Header"));
    }
}
