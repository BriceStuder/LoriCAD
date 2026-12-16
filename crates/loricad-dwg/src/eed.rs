//! Extended entity data (Open Design Specification §28): what applications,
//! AutoCAD among them, attach to an object, as blocks of items. An item is
//! its DXF group code less 1000 in one byte, then its value.
//!
//! The layout was checked against two other readers, LibreDWG's
//! `dwg_decode_eed_data` and acadrust's `eed_codec`, which agree.

use crate::error::{DwgError, DwgErrorKind};
use crate::handles::DwgHandle;
use crate::limits::{check, DwgLimits};
use crate::object::ObjectStreams;

/// Where one application's data is in an object's body. The common fields
/// only step over it: it is decoded by the few objects that need it, so data
/// that does not read costs nothing to the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct EedBlock {
    /// The record of the application in the APPID table.
    pub app: DwgHandle,
    /// Its first bit, from the start of the body, and how many there are.
    pub start: u64,
    pub bits: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum EedItem {
    Text(String),
    Open,
    Close,
    Handle(DwgHandle),
    Real(f64),
    Int(i32),
    /// A layer, binary data or a point: stepped over.
    Other,
}

impl EedBlock {
    /// The items of the block, or an error when any of them does not read.
    pub fn items(
        &self,
        s: &ObjectStreams<'_>,
        limits: &DwgLimits,
    ) -> Result<Vec<EedItem>, DwgError> {
        let mut d = s.data.window(self.start, self.start + self.bits)?;
        let mut items = Vec::new();
        while d.remaining() > 0 {
            items.push(match d.rc()? {
                0 => {
                    let wide = s.version().has_string_stream();
                    let count = u64::from(if wide { d.rs()? } else { d.rc()?.into() });
                    let max = limits.max_string_code_units;
                    check(d.stage(), "string length", count, max)?;
                    EedItem::Text(if wide {
                        let mut units = Vec::new();
                        for _ in 0..count {
                            units.push(d.rs()?);
                        }
                        String::from_utf16(&units)
                            .map_err(|_| d.error(DwgErrorKind::InvalidText))?
                    } else {
                        // The string's own code page, high byte first.
                        let codepage = d.rs()?.swap_bytes();
                        let mut bytes = Vec::new();
                        for _ in 0..count {
                            bytes.push(d.rc()?);
                        }
                        crate::codepage::decode(&bytes, codepage)
                    })
                }
                2 if d.rc()? == 0 => EedItem::Open,
                2 => EedItem::Close,
                4 => {
                    let count = u64::from(d.rc()?);
                    d.skip(count * 8)?;
                    EedItem::Other
                }
                // High byte first, unlike everything else.
                5 => EedItem::Handle(DwgHandle(d.bits(64)?)),
                3 => {
                    d.skip(64)?;
                    EedItem::Other
                }
                10..=15 => {
                    d.rd3()?;
                    EedItem::Other
                }
                40..=42 => EedItem::Real(d.rd()?),
                70 => EedItem::Int(i32::from(d.rs()? as i16)),
                71 => EedItem::Int(d.rl()? as i32),
                _ => return Err(d.error(DwgErrorKind::InvalidObject)),
            });
        }
        Ok(items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{BitWriter, Buffers};
    use crate::version::DwgVersion;

    /// The items of `data`, which does not start on a byte boundary.
    fn items(data: &BitWriter, version: DwgVersion) -> Result<Vec<EedItem>, DwgError> {
        let mut w = BitWriter::new();
        w.bits(0, 3);
        let bytes = data.finish();
        for b in &bytes {
            w.rc(*b);
        }
        let none = BitWriter::new();
        let b = Buffers::new(&w, &none, &none);
        let block = EedBlock {
            app: DwgHandle(0x12),
            start: 3,
            bits: bytes.len() as u64 * 8,
        };
        block.items(&b.streams_of(version), &DwgLimits::default())
    }

    #[test]
    fn every_item_reads_and_text_follows_the_version() {
        for version in [DwgVersion::R14, DwgVersion::R2004, DwgVersion::R2007] {
            let mut w = BitWriter::new();
            if version.has_string_stream() {
                w.rc(0).rs(2).rs(0xE9).rs(0x2300);
            } else {
                w.rc(0).rc(8).rc(0).rc(30).rc(0xE9);
                for b in b"\\U+2300" {
                    w.rc(*b);
                }
            }
            w.rc(2).rc(0);
            w.rc(3).bits(0x10, 64);
            w.rc(4).rc(2).rc(7).rc(7);
            w.rc(5).bits(0x6DA, 64);
            w.rc(10).rd(1.0).rd(2.0).rd(3.0);
            w.rc(40).rd(2.5);
            w.rc(70).rs(-42i16 as u16);
            w.rc(71).rl(70_000);
            w.rc(2).rc(1);
            assert_eq!(
                items(&w, version).unwrap(),
                [
                    EedItem::Text("é⌀".to_owned()),
                    EedItem::Open,
                    EedItem::Other,
                    EedItem::Other,
                    EedItem::Handle(DwgHandle(0x6DA)),
                    EedItem::Other,
                    EedItem::Real(2.5),
                    EedItem::Int(-42),
                    EedItem::Int(70_000),
                    EedItem::Close,
                ],
                "{version:?}"
            );
        }
    }

    #[test]
    fn a_cut_or_unknown_item_is_an_error() {
        let kind = |w: &BitWriter| items(w, DwgVersion::R2010).unwrap_err().kind;
        let mut w = BitWriter::new();
        w.rc(40).rs(0);
        assert_eq!(kind(&w), DwgErrorKind::Truncated);
        let mut w = BitWriter::new();
        w.rc(0).rs(0xFFFF).rs(0x41);
        assert_eq!(kind(&w), DwgErrorKind::Truncated);
        let mut w = BitWriter::new();
        w.rc(99);
        assert_eq!(kind(&w), DwgErrorKind::InvalidObject);
    }
}
