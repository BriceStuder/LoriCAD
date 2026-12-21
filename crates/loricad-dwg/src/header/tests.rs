//! The end of an R2007+ header as AutoCAD writes it, and as writers built on
//! ACadSharp write it (acadrust, so Open CAD Studio): the same variables, then
//! four unknown shorts of -1, two zero longs and a bit, 77 bits that AutoCAD
//! accepts. Drawings saved in DWG 2018 by Open CAD Studio were the check.

use super::{read_r2007_tail, Streams};
use crate::bit::BitReader;
use crate::error::DwgStage;
use crate::limits::DwgLimits;
use crate::object::Format;
use crate::testkit::BitWriter;
use crate::version::DwgVersion;

/// The variables `read_r2007_tail` reads, all zero; with `acadsharp`, the
/// fields such writers add after them.
fn tail(acadsharp: bool) -> BitWriter {
    let mut d = BitWriter::new();
    d.bit(false).bl(0).bl(0); // CAMERADISPLAY, two longs
    (0..6).for_each(|_| {
        d.bd(0.0);
    });
    d.rc(0).rc(0); // SOLIDHIST, SHOWHIST
    (0..6).for_each(|_| {
        d.bd(0.0);
    });
    d.bs(0).rc(0); // LOFTPARAM, LOFTNORMALS
    (0..3).for_each(|_| {
        d.bd(0.0);
    });
    d.bl(0); // TIMEZONE
    (0..4).for_each(|_| {
        d.rc(0);
    });
    d.bit(false);
    d.bs(0).bl(0).rc(0); // INTERFERECOLOR, without names
    d.rc(0).bd(0.0); // CSHADOW, then a double
    if acadsharp {
        (0..4).for_each(|_| {
            d.bs(0xFFFF);
        });
        d.bl(0).bl(0).bit(false);
    }
    d
}

/// Reads `data` as the tail of an R2018 header; returns the data bits left.
fn left_after_tail(data: &[u8], bits: u64) -> Result<u64, crate::DwgError> {
    let mut handles = BitWriter::new();
    (0..3).for_each(|_| {
        handles.handle(5, 0);
    });
    let handles = handles.finish();
    let whole = BitReader::new(data, DwgStage::Header);
    let limits = DwgLimits::default();
    let mut s = Streams {
        data: whole.window(0, bits)?,
        strings: whole.window(0, 0)?,
        handles: BitReader::new(&handles, DwgStage::Header),
        format: Format::of(DwgVersion::R2018),
        limits: &limits,
    };
    read_r2007_tail(&mut s)?;
    Ok(s.data.remaining())
}

#[test]
fn autocad_ends_the_header_with_the_r2007_variables() {
    let d = tail(false);
    assert_eq!(left_after_tail(&d.finish(), d.bit_len()).unwrap(), 0);
}

#[test]
fn the_fields_acadsharp_writers_add_at_the_end_are_read() {
    let (plain, d) = (tail(false), tail(true));
    assert_eq!(d.bit_len() - plain.bit_len(), 77);
    assert_eq!(left_after_tail(&d.finish(), d.bit_len()).unwrap(), 0);
}

#[test]
fn a_shorter_end_is_still_refused() {
    let plain = tail(false);
    let d = tail(true);
    // Cut in the middle of the added fields: they cannot be read.
    let bits = plain.bit_len() + 40;
    assert!(left_after_tail(&d.finish(), bits).is_err());
}
