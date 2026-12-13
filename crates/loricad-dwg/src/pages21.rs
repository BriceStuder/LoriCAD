//! The data pages of an R2007 file (Open Design Specification §5.4): where
//! they lie, how their Reed-Solomon blocks are laid out, and how a section is
//! joined from them. `container21.rs` reads the maps that list them.

use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;

use crate::checksum21::{mirrored, page_checksum, update_seed1};
use crate::compression21::decompress;
use crate::error::{DwgError, DwgErrorKind, DwgStage};
use crate::limits::{check, DwgLimits};
use crate::section_map::SectionInfo;

/// Where the pages start; the page map's offsets count from here.
pub(crate) const PAGES_START: u64 = 0x480;
/// Reed-Solomon data bytes per 255-byte block of a data page.
const DATA_K: usize = 251;
pub(crate) const BLOCK: usize = 255;

pub(crate) fn corrupt(stage: DwgStage, at: u64) -> DwgError {
    DwgError::new(DwgErrorKind::InvalidSectionMap, stage).at(at)
}

pub(crate) fn mismatch(stage: DwgStage, at: u64) -> DwgError {
    DwgError::new(DwgErrorKind::ChecksumMismatch, stage).at(at)
}

/// The data bytes of `blocks` interleaved Reed-Solomon blocks (§5.13.2):
/// byte `i` of block `b` is at `b + i * blocks`.
pub(crate) fn deinterleave(raw: &[u8], blocks: usize, k: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(blocks * k);
    for b in 0..blocks {
        out.extend((0..k).filter_map(|i| raw.get(b + i * blocks)));
    }
    out
}

/// Where a page lies: its offset from [`PAGES_START`] and its size.
pub(crate) type PageMap = BTreeMap<u64, (u64, u64)>;

/// One page of a section, as the section map lists it.
#[derive(Clone, Debug)]
pub(crate) struct Page21 {
    pub(crate) start: u64,
    pub(crate) id: u64,
    pub(crate) uncompressed: u64,
    pub(crate) compressed: u64,
    pub(crate) checksum: u64,
    pub(crate) crc: u64,
}

/// What the section map says about a section beyond [`SectionInfo`].
#[derive(Clone, Debug)]
pub(crate) struct Section21 {
    /// 4: the Reed-Solomon blocks are interleaved; 1: they are not.
    pub(crate) encoding: u64,
    pub(crate) pages: Vec<Page21>,
}

/// An opened R2007 container: where the pages are, and each section's pages.
pub(crate) struct Layout21 {
    pub(crate) pages: PageMap,
    pub(crate) sections: Vec<Section21>,
    pub(crate) crc_seed: u64,
}

impl Layout21 {
    /// Decodes one data page (§5.4) into `dest`, its place in the section.
    fn read_page(
        &self,
        bytes: &[u8],
        section: &Section21,
        page: &Page21,
        dest: &mut [u8],
    ) -> Result<(), DwgError> {
        let stage = DwgStage::SectionPage;
        let &(offset, size) = self.pages.get(&page.id).ok_or_else(|| corrupt(stage, 0))?;
        let at = PAGES_START.saturating_add(offset);
        let truncated = || DwgError::new(DwgErrorKind::Truncated, stage).at(at);
        let start = usize::try_from(at).map_err(|_| truncated())?;
        let raw = bytes
            .get(start..)
            .and_then(|rest| rest.get(..usize::try_from(size).ok()?))
            .ok_or_else(truncated)?;
        if page.compressed > page.uncompressed {
            return Err(corrupt(stage, at));
        }
        let blocks = (page.compressed.div_ceil(8) * 8).div_ceil(DATA_K as u64) as usize;
        if blocks * BLOCK > raw.len() {
            return Err(corrupt(stage, at));
        }
        let data = if section.encoding == 4 {
            let mut data = deinterleave(&raw[..blocks * BLOCK], blocks, DATA_K);
            data.truncate(page.compressed as usize);
            data
        } else {
            raw[..page.compressed as usize].to_vec()
        };
        if mirrored(update_seed1(self.crc_seed, data.len()), &data) != page.crc {
            return Err(mismatch(stage, at));
        }
        if page.compressed < page.uncompressed {
            if decompress(&data, dest)? != dest.len() {
                return Err(DwgError::new(DwgErrorKind::InvalidCompression, stage).at(at));
            }
        } else {
            dest.copy_from_slice(&data);
        }
        if u64::from(page_checksum(0, dest)) != page.checksum {
            return Err(mismatch(stage, at));
        }
        Ok(())
    }

    /// Joins the pages of the section at `index` of the section map. Pages
    /// left out of the file (all zero) stay zero.
    pub(crate) fn assemble(
        &self,
        bytes: &[u8],
        index: usize,
        info: &SectionInfo,
        limits: &DwgLimits,
        cancelled: &AtomicBool,
    ) -> Result<Vec<u8>, DwgError> {
        let stage = DwgStage::SectionPage;
        check(stage, "section size", info.size, limits.max_section_bytes)?;
        let section = self.sections.get(index).ok_or_else(|| corrupt(stage, 0))?;
        let mut out = vec![0u8; info.size as usize];
        for page in &section.pages {
            crate::check_cancelled(cancelled, stage)?;
            check(stage, "page size", page.uncompressed, limits.max_page_bytes)?;
            // `parse_section_map` checked that each page lies in the section.
            let (begin, end) = (
                page.start as usize,
                (page.start + page.uncompressed) as usize,
            );
            let dest = out
                .get_mut(begin..end)
                .ok_or_else(|| corrupt(stage, page.start))?;
            self.read_page(bytes, section, page, dest)
                .map_err(|e| e.in_section(&info.name))?;
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interleaved_blocks_take_every_nth_byte() {
        // Two blocks of three data bytes: a0 b0 a1 b1 a2 b2.
        let raw = [1, 4, 2, 5, 3, 6];
        assert_eq!(deinterleave(&raw, 2, 3), [1, 2, 3, 4, 5, 6]);
    }
}
