//! Tests of the R2007 (AC1021) layout where it differs from its neighbours:
//! a container of its own (a Reed-Solomon coded file header, system pages,
//! 64-bit CRCs) and objects with a string stream but no handle stream size.
//! Three AutoCAD drawings saved in 2007 format and in 2004 and 2010 format
//! were the check that the reader agrees with AutoCAD; these keep the
//! differences in place without them.

use std::sync::atomic::AtomicBool;

use crate::checksum::{crc16, CRC16_SEED};
use crate::checksum21::{mirrored, normal, page_checksum, update_seed1, update_seed2};
use crate::container::{section_names, Container};
use crate::error::DwgErrorKind;
use crate::limits::DwgLimits;
use crate::object::{read_object, Format};
use crate::testkit::BitWriter;
use crate::version::DwgVersion;

/// `data` in interleaved Reed-Solomon blocks of `k` data bytes, the parity
/// left zero (the reader ignores it).
fn interleave(data: &[u8], k: usize) -> Vec<u8> {
    // The reader rounds the length up to 8 first; no length here is just
    // short of a multiple of `k`, so that changes nothing.
    let blocks = data.len().div_ceil(k).max(1);
    let mut out = vec![0u8; blocks * 255];
    for (n, &byte) in data.iter().enumerate() {
        out[n / k + (n % k) * blocks] = byte;
    }
    out
}

fn u64s(values: &[(usize, u64)], size: usize) -> Vec<u8> {
    let mut out = vec![0u8; size];
    for &(at, v) in values {
        out[at..at + 8].copy_from_slice(&v.to_le_bytes());
    }
    out
}

fn crc(data: &[u8]) -> u64 {
    mirrored(update_seed1(0, data.len()), data)
}

/// A whole R2007 file holding one section, `AcDb:Header`, of `content`:
/// uncompressed pages, the page map at page 1, the section map at page 2
/// and the data at page 3, each page 0x400 bytes.
fn file_2007(content: &[u8]) -> Vec<u8> {
    let name: Vec<u8> = "AcDb:Header\0"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    let mut section_map = u64s(
        &[
            (0, content.len() as u64),
            (8, 0x400),
            (0x20, name.len() as u64),
            (0x30, 4),
            (0x38, 1),
        ],
        0x40,
    );
    section_map.extend(&name);
    section_map.extend(u64s(
        &[
            (8, 0x400),
            (16, 3),
            (24, content.len() as u64),
            (32, content.len() as u64),
            (40, u64::from(page_checksum(0, content))),
            (48, crc(content)),
        ],
        56,
    ));
    let page_map = u64s(
        &[
            (0, 0x400),
            (8, 1),
            (16, 0x400),
            (24, 2),
            (32, 0x400),
            (40, 3),
        ],
        48,
    );

    let mut header = u64s(
        &[
            (0x00, 0x70),
            (0x10, crc(&page_map)),
            (0x18, 1),
            (0x50, page_map.len() as u64),
            (0x58, page_map.len() as u64),
            (0x80, crc(&page_map)),
            (0xA8, crc(&section_map)),
            (0xB0, section_map.len() as u64),
            (0xC0, 2),
            (0xC8, section_map.len() as u64),
            (0xD0, crc(&section_map)),
            (0xD8, 1),
        ],
        0x110,
    );
    let header_crc = normal(update_seed2(0, header.len()), &header);
    header[0x108..].copy_from_slice(&header_crc.to_le_bytes());
    let mut block = u64s(&[(16, normal(update_seed2(0, header.len()), &header))], 24);
    block.extend((-(header.len() as i32)).to_le_bytes());
    block.extend([0; 4]);
    block.extend(&header);
    // Three blocks, as the specification fixes; AutoCAD repeats the data.
    block.resize(3 * 239, 0);

    let mut file = b"AC1021".to_vec();
    file.resize(0x80, 0);
    file.extend(interleave(&block, 239));
    let pages = [
        interleave(&page_map, 239),
        interleave(&section_map, 239),
        interleave(content, 251),
    ];
    for (n, page) in pages.iter().enumerate() {
        file.resize(0x480 + n * 0x400, 0);
        file.extend(page);
    }
    file.resize(0x480 + 3 * 0x400, 0);
    file
}

fn read(file: &[u8]) -> Result<Vec<u8>, crate::DwgError> {
    let cancelled = AtomicBool::new(false);
    let mut container = Container::open(file, &DwgLimits::default(), &cancelled)?;
    assert_eq!(container.version(), DwgVersion::R2007);
    container.read_section(section_names::HEADER, &cancelled)
}

#[test]
fn a_section_is_read_through_both_maps() {
    let content: Vec<u8> = (0..600u32).map(|n| (n * 7 % 251) as u8).collect();
    assert_eq!(read(&file_2007(&content)).as_deref(), Ok(&content[..]));
}

#[test]
fn a_damaged_page_fails_its_crc() {
    let content = vec![0x5A; 300];
    let mut file = file_2007(&content);
    // The first data byte of the data page.
    file[0x480 + 2 * 0x400] ^= 1;
    assert_eq!(
        read(&file).unwrap_err().kind,
        DwgErrorKind::ChecksumMismatch
    );
}

#[test]
fn a_damaged_file_header_fails_its_crc() {
    let mut file = file_2007(&[1, 2, 3]);
    // A byte of the decompressed header, in the first interleaved block.
    file[0x80 + 3 * 40] ^= 1;
    assert!(read(&file).is_err());
}

const R2007: Format = Format {
    version: DwgVersion::R2007,
    codepage: 30,
};

#[test]
fn an_object_has_its_type_then_its_bit_count_and_a_string_stream() {
    let mut strings = BitWriter::new();
    strings.text("Café");
    let string_bits = strings.bit_len();
    let mut body = BitWriter::new();
    body.bs(0x13);
    // The type takes 10 bits; then the count, a byte of data, the strings,
    // their 16-bit length and the flag.
    body.rl((10 + 32 + 8 + string_bits + 16 + 1) as u32);
    body.rc(0xAB).text("Café").rs(string_bits as u16).bit(true);
    body.handle(5, 0x42);
    let body = body.finish();
    let mut bytes = (body.len() as u16).to_le_bytes().to_vec();
    bytes.extend(&body);
    bytes.extend(crc16(CRC16_SEED, &bytes).to_le_bytes());

    let mut obj = read_object(&bytes, 0, &DwgLimits::default(), R2007).unwrap();
    assert_eq!(obj.type_code, 0x13);
    assert_eq!(obj.extent, bytes.len() as u64);
    let s = &mut obj.streams;
    assert_eq!(s.data.rc(), Ok(0xAB));
    assert_eq!(s.data.remaining(), 0, "the data ends at the strings");
    assert_eq!(s.text(100).as_deref(), Ok("Café"));
    assert_eq!(s.handles.handle(8).map(|h| h.value), Ok(0x42));
}
