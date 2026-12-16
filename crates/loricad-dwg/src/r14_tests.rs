//! Tests of the R14 (AC1014) layout where it differs from R2000: the bit
//! count that moved among the common fields, the single "ByLayer linetype"
//! bit and the handles in another order, the header's variables that R2000
//! moved to the registry and its older dimension variables, the layer flags
//! as separate bits, the block record without its R2000 fields, the
//! dictionary without cloning flags, and the entities that R14 gives as
//! classes. Two AutoCAD drawings saved in R14 and in R2000 were the check
//! that the reader agrees with AutoCAD; these keep the differences in place
//! without them.

use crate::bit::BitReader;
use crate::checksum::{crc16, CRC16_SEED};
use crate::common::{read_common_data, read_common_handles};
use crate::error::DwgStage;
use crate::framed::{CLASSES_END, CLASSES_START, HEADER_END, HEADER_START};
use crate::handles::DwgHandle;
use crate::limits::DwgLimits;
use crate::lineweight::{BY_LAYER, DEFAULT};
use crate::object::{read_object, Format};
use crate::testkit::{BitWriter, Buffers};
use crate::types::{classify, FixedType, ObjectKind};
use crate::version::DwgVersion;

const R14: DwgVersion = DwgVersion::R14;
const FORMAT: Format = Format {
    version: R14,
    codepage: 30,
};

fn limits() -> DwgLimits {
    DwgLimits::default()
}

fn handles(list: &[(u8, u64)]) -> BitWriter {
    let mut w = BitWriter::new();
    for &(code, value) in list {
        w.handle(code, value);
    }
    w
}

/// An object in its envelope: the size, the body and the CRC; R14 has no
/// handle stream size.
fn envelope(body: &[u8]) -> Vec<u8> {
    let mut out = (body.len() as u16).to_le_bytes().to_vec();
    out.extend(body);
    out.extend(crc16(CRC16_SEED, &out).to_le_bytes());
    out
}

#[test]
fn the_bit_count_of_an_object_comes_after_its_extended_data() {
    // A LAYER_CONTROL of handle 2 (type 0x32): the type, the handle, no
    // extended data, then the count of bits before the handle stream; then
    // no reactors and the control's own field.
    let mut body = BitWriter::new();
    let mut prefix = BitWriter::new();
    prefix.bs(0x32).handle(0, 2).bs(0);
    let start = prefix.bit_len() + 32 + 2 + 2 + 8;
    body.bs(0x32)
        .handle(0, 2)
        .bs(0)
        .rl(start as u32)
        .bl(0)
        .bl(7);
    assert_eq!(body.bit_len(), start);
    body.handle(4, 0).handle(3, 0x55); // owner, extension dictionary
    let bytes = envelope(&body.finish());
    let mut raw = read_object(&bytes, 0, &limits(), FORMAT).unwrap();
    assert_eq!(raw.type_code, 0x32);
    assert_eq!(raw.streams.handles.remaining(), 0, "not split yet");
    let common = read_common_data(&mut raw.streams.data, false, R14, &limits()).unwrap();
    assert_eq!(common.handles_start, Some(start));
    raw.streams.split_handles_at(start).unwrap();
    let refs = read_common_handles(&mut raw.streams.handles, &common, &limits()).unwrap();
    assert_eq!(refs.xdictionary, Some(DwgHandle(0x55)));
    assert_eq!(raw.streams.data.bl(), Ok(7));
    assert_eq!(raw.streams.data.remaining(), 0);
}

/// The common data of an entity of handle 0x40 in model space, coloured 5.
fn entity_common(by_layer_linetype: bool) -> Vec<u8> {
    let mut d = BitWriter::new();
    d.handle(0, 0x40).bs(0).bit(false); // no extended data, no graphic
    d.rl(0x1234); // the bit count, after the graphic
    d.bits(2, 2).bl(0); // entity mode: model space; no reactors
    d.bit(by_layer_linetype).bit(false); // linetype ByLayer; links stored
    d.bs(5).bd(1.0).bs(0); // colour, linetype scale, visible
    d.finish()
}

#[test]
fn an_entity_names_its_layer_and_linetype_before_its_neighbours() {
    let bytes = entity_common(false);
    let mut data = BitReader::new(&bytes, DwgStage::Object);
    let common = read_common_data(&mut data, true, R14, &limits()).unwrap();
    assert!(
        data.remaining() < 8,
        "no linetype flags, plot style or lineweight"
    );
    assert_eq!(common.handles_start, Some(0x1234));
    let entity = common.entity.unwrap();
    assert_eq!((entity.color.index, entity.linetype_flags), (5, 3));
    assert_eq!(entity.lineweight, BY_LAYER);
    // The extension dictionary, the layer, the linetype, then the links.
    let h = handles(&[(3, 0), (5, 0x10), (5, 0x14), (4, 0x3A), (4, 0x47)]).finish();
    let mut h = BitReader::new(&h, DwgStage::Object);
    let refs = read_common_handles(&mut h, &common, &limits()).unwrap();
    assert_eq!(refs.layer, Some(DwgHandle(0x10)));
    assert_eq!(refs.linetype, Some(DwgHandle(0x14)));
    assert_eq!(refs.next, Some(DwgHandle(0x47)));
}

#[test]
fn a_bylayer_linetype_stores_no_handle() {
    let bytes = entity_common(true);
    let mut data = BitReader::new(&bytes, DwgStage::Object);
    let common = read_common_data(&mut data, true, R14, &limits()).unwrap();
    assert_eq!(common.entity.unwrap().linetype_flags, 0);
    let h = handles(&[(3, 0), (5, 0x10), (4, 0x3A), (4, 0x47)]).finish();
    let mut h = BitReader::new(&h, DwgStage::Object);
    let refs = read_common_handles(&mut h, &common, &limits()).unwrap();
    assert_eq!((refs.linetype, refs.next), (None, Some(DwgHandle(0x47))));
}

/// The R14 header, every variable zero, null or empty except the handles
/// the importer reads, in the order of chapter 9.
fn r14_header() -> Vec<u8> {
    let mut d = BitWriter::new();
    let (bds, texts, bools, shorts) = (
        |d: &mut BitWriter, n| {
            (0..n).for_each(|_| {
                d.bd(0.0);
            })
        },
        |d: &mut BitWriter, n| {
            (0..n).for_each(|_| {
                d.code_page_text(b"");
            })
        },
        |d: &mut BitWriter, n| {
            (0..n).for_each(|_| {
                d.bit(false);
            })
        },
        |d: &mut BitWriter, n| {
            (0..n).for_each(|_| {
                d.bs(0);
            })
        },
    );
    bds(&mut d, 4);
    texts(&mut d, 4);
    d.bl(24).bl(0).bs(0).handle(5, 0); // the unknown short, the viewport
    bools(&mut d, 9 + 2 + 2 + 1 + 6 + 1 + 5);
    shorts(&mut d, 3);
    d.bs(2).bs(4).bs(0).bs(0); // LUNITS, LUPREC, AUNITS, AUPREC
    shorts(&mut d, 5 + 5 + 14);
    bds(&mut d, 1 + 5 + 1 + 14);
    texts(&mut d, 1);
    (0..8).for_each(|_| {
        d.bl(0);
    });
    d.bs(256).handle(0, 0x99).handle(5, 0x10); // CECOLOR, HANDSEED, CLAYER
    (0..4).for_each(|_| {
        d.handle(5, 0);
    });
    for limits in [[420.0, 297.0], [12.0, 9.0]] {
        // The space settings, without R2000's orthographic UCS.
        bds(&mut d, 9);
        d.rd2([0.0; 2]).rd2(limits);
        bds(&mut d, 1 + 9);
        d.handle(5, 0);
    }
    // The dimension variables as R14 has them.
    bools(&mut d, 11);
    (0..2).for_each(|_| {
        d.rc(0);
    });
    bools(&mut d, 2);
    (0..3).for_each(|_| {
        d.rc(0);
    });
    bools(&mut d, 1);
    (0..4).for_each(|_| {
        d.rc(0);
    });
    shorts(&mut d, 6);
    d.handle(5, 0);
    bds(&mut d, 17);
    texts(&mut d, 5);
    shorts(&mut d, 3);
    // Ten control objects, then the group, multiline style and named
    // objects dictionaries; nothing of R2000's variables after them.
    (0..10).for_each(|_| {
        d.handle(3, 1);
    });
    d.handle(5, 0x0D).handle(5, 0x0E).handle(5, 0x0C);
    d.handle(5, 0x1B).handle(5, 0x1F); // paper space and model space
    (0..3).for_each(|_| {
        d.handle(5, 0x14);
    });
    shorts(&mut d, 4);
    let region = d.finish();
    let mut section = HEADER_START.to_vec();
    section.extend((region.len() as u32).to_le_bytes());
    section.extend(&region);
    let crc = crc16(CRC16_SEED, &section[16..]);
    section.extend(crc.to_le_bytes());
    section.extend(HEADER_END);
    section
}

#[test]
fn the_header_keeps_r14_variables_and_lacks_r2000_ones() {
    let header = crate::header::parse_header(&r14_header(), FORMAT, &limits()).unwrap();
    assert_eq!((header.linear_units, header.linear_precision), (2, 4));
    assert_eq!(header.current_layer, Some(DwgHandle(0x10)));
    assert_eq!(header.group_dictionary, Some(DwgHandle(0x0D)));
    assert_eq!(header.named_objects, Some(DwgHandle(0x0C)));
    assert_eq!(header.model_space, Some(DwgHandle(0x1F)));
    assert_eq!(header.paper_space, Some(DwgHandle(0x1B)));
    assert_eq!(header.paper_limits, [[0.0; 2], [420.0, 297.0]]);
    assert_eq!(header.insert_units, 0, "R14 has no INSUNITS");
    // Read as R2000, the same bytes do not end where the variables do.
    let r2000 = Format {
        version: DwgVersion::R2000,
        codepage: 30,
    };
    assert!(crate::header::parse_header(&r14_header(), r2000, &limits()).is_err());
}

#[test]
fn a_layer_has_four_flag_bits_and_no_lineweight() {
    let mut data = BitWriter::new();
    data.code_page_text(b"MURS");
    data.bit(false).bs(0).bit(false); // the record flags
    data.bit(false).bit(true).bit(false).bit(true); // off and locked
    data.bs(3);
    let h = handles(&[(4, 0), (5, 0x14)]); // xref block, linetype
    let b = Buffers::new(&data, &BitWriter::new(), &h);
    let mut s = b.streams_of(R14);
    let layer = crate::tables::read_layer(&mut s, DwgHandle(0x10), &limits()).unwrap();
    assert!(!layer.on && layer.locked && !layer.frozen);
    assert!(layer.plot, "R14 has no plot bit: the layer plots");
    assert_eq!(layer.lineweight, DEFAULT);
    assert_eq!(layer.linetype, Some(DwgHandle(0x14)));
    assert!(s.data.remaining() < 8);
}

#[test]
fn a_block_record_ends_at_its_path() {
    let mut data = BitWriter::new();
    data.code_page_text(b"PORTE_90").bit(false).bs(0).bit(false);
    // Anonymous, has attributes, xref, overlaid; no "loaded" bit.
    data.bit(false).bit(true).bit(false).bit(false);
    data.bd3([1.0, 2.0, 0.0]).code_page_text(b"");
    // Null, BLOCK, first and last entity, ENDBLK; no inserts or layout.
    let h = handles(&[(4, 0), (3, 0x21), (4, 0x22), (4, 0x25), (3, 0x26)]);
    let b = Buffers::new(&data, &BitWriter::new(), &h);
    let mut s = b.streams_of(R14);
    let block = crate::tables::read_block_header(&mut s, DwgHandle(0x20), &limits()).unwrap();
    assert_eq!(block.name, "PORTE_90");
    assert_eq!(block.base, [1.0, 2.0, 0.0]);
    assert_eq!(block.entities, [DwgHandle(0x22), DwgHandle(0x25)]);
    assert_eq!((block.description.as_str(), block.layout), ("", None));
    assert!(s.data.remaining() < 8 && s.handles.remaining() < 8);
}

#[test]
fn a_dictionary_has_no_cloning_flags() {
    let mut data = BitWriter::new();
    data.bl(1).rc(0).code_page_text(b"PLAN");
    let b = Buffers::new(&data, &BitWriter::new(), &handles(&[(2, 0x70)]));
    let mut s = b.streams_of(R14);
    let names = crate::groups::dictionary(&mut s, DwgHandle(0x0D), &limits()).unwrap();
    assert_eq!(
        names.get(&DwgHandle(0x70)).map(String::as_str),
        Some("PLAN")
    );
    assert!(s.data.remaining() < 8);
}

#[test]
fn lightweight_polylines_and_hatches_are_classes() {
    let mut data = BitWriter::new();
    for (number, name) in [
        (500, &b"LWPOLYLINE"[..]),
        (501, b"HATCH"),
        (502, b"XRECORD"),
    ] {
        data.bs(number).bs(0);
        data.code_page_text(b"AutoCAD 2000")
            .code_page_text(b"AcDbSomething")
            .code_page_text(name);
        data.bit(false)
            .bs(if number == 502 { 0x1F3 } else { 0x1F2 });
    }
    let region = data.finish();
    let mut section = CLASSES_START.to_vec();
    section.extend((region.len() as u32).to_le_bytes());
    section.extend(&region);
    let crc = crc16(CRC16_SEED, &section[16..]);
    section.extend(crc.to_le_bytes());
    section.extend(CLASSES_END);
    let registry = crate::classes::parse_classes(&section, FORMAT, &limits()).unwrap();
    let fixed = |code| classify(code, &registry).unwrap();
    assert_eq!(fixed(500), (ObjectKind::Fixed(FixedType::Lwpolyline), true));
    assert_eq!(fixed(501), (ObjectKind::Fixed(FixedType::Hatch), true));
    assert!(matches!(fixed(502).0, ObjectKind::Class { .. }));
}
