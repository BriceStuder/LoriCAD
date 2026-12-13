//! Tests of the R2000 (AC1015) layout where it differs from R2004: the flat
//! container, the common fields (the links between entities, the plain
//! colour index, the extension dictionary that is always there), the colour
//! of the tables, the owners that give the first and last of what they own,
//! the classes, and the MTEXT and HATCH fields that R2004 added. Three
//! AutoCAD drawings saved in both formats were the check that the reader
//! agrees with AutoCAD; these keep the differences in place without them.

use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;

use crate::bit::BitReader;
use crate::checksum::{crc16, CRC16_SEED};
use crate::common::{read_common_data, read_common_handles};
use crate::container::{section_names, Container};
use crate::error::{DwgErrorKind, DwgStage};
use crate::flat::FILE_HEADER_END;
use crate::handles::DwgHandle;
use crate::limits::DwgLimits;
use crate::object::Format;
use crate::pass::{Look, Pass, Record, Stored};
use crate::testkit::{BitWriter, Buffers};
use crate::version::DwgVersion;

const R2000: DwgVersion = DwgVersion::R2000;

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

/// The common data of an entity of handle 0x40 in model space, coloured 5,
/// with a graphic of `graphic` bytes when there is one.
fn entity_common(no_links: bool, graphic: Option<u32>) -> Vec<u8> {
    let mut d = BitWriter::new();
    d.handle(0, 0x40).bs(0); // own handle, no extended data
    d.bit(graphic.is_some());
    if let Some(size) = graphic {
        d.rl(size); // a 32-bit size before R2010
        for _ in 0..size {
            d.rc(0xEE);
        }
    }
    d.bits(2, 2).bl(0); // entity mode: model space; no reactors
    d.bit(no_links).bs(5).bd(1.0); // colour index 5, linetype scale
    d.bits(0, 2).bits(0, 2).bs(0).rc(29); // ByLayer linetype and plot style
    d.finish()
}

#[test]
fn an_entity_with_links_names_the_next_one_before_its_layer() {
    let bytes = entity_common(false, Some(3));
    let mut data = BitReader::new(&bytes, DwgStage::Object);
    let common = read_common_data(&mut data, true, R2000, &limits()).unwrap();
    assert!(data.remaining() < 8, "no extension dictionary bit");
    assert_eq!(common.graphic_bytes, 3);
    let entity = common.entity.unwrap();
    assert_eq!((entity.color.index, entity.color.rgb), (5, None));
    // The extension dictionary (null), the previous and next entities, the layer.
    let h = handles(&[(3, 0), (4, 0x3A), (4, 0x47), (5, 0x10)]).finish();
    let mut h = BitReader::new(&h, DwgStage::Object);
    let refs = read_common_handles(&mut h, &common, &limits()).unwrap();
    assert_eq!(refs.next, Some(DwgHandle(0x47)));
    assert_eq!(refs.layer, Some(DwgHandle(0x10)));
}

#[test]
fn an_entity_without_links_is_followed_by_the_next_handle() {
    let bytes = entity_common(true, None);
    let mut data = BitReader::new(&bytes, DwgStage::Object);
    let common = read_common_data(&mut data, true, R2000, &limits()).unwrap();
    let h = handles(&[(3, 0), (5, 0x10)]).finish();
    let mut h = BitReader::new(&h, DwgStage::Object);
    let refs = read_common_handles(&mut h, &common, &limits()).unwrap();
    assert_eq!(refs.next, Some(DwgHandle(0x41)), "links assumed +1");
    assert_eq!(refs.layer, Some(DwgHandle(0x10)));
}

#[test]
fn an_object_always_has_an_extension_dictionary_handle() {
    let mut d = BitWriter::new();
    d.handle(0, 0x60).bs(0).bl(0);
    let bytes = d.finish();
    let mut data = BitReader::new(&bytes, DwgStage::Object);
    let common = read_common_data(&mut data, false, R2000, &limits()).unwrap();
    assert!(!common.xdictionary_missing);
    let h = handles(&[(4, 0x0C), (3, 0x55)]).finish();
    let mut h = BitReader::new(&h, DwgStage::Object);
    let refs = read_common_handles(&mut h, &common, &limits()).unwrap();
    assert_eq!(refs.owner, Some(DwgHandle(0x0C)));
    assert_eq!(refs.xdictionary, Some(DwgHandle(0x55)));
}

#[test]
fn a_layer_colour_is_only_an_index() {
    let mut data = BitWriter::new();
    data.code_page_text(b"Murs");
    data.bit(false).bs(0).bit(false); // the record flags
    data.bs(8).bs(3); // locked; colour 3, without the packed value and names
    let h = handles(&[(4, 0), (4, 0), (5, 0x14)]);
    let b = Buffers::new(&data, &BitWriter::new(), &h);
    let mut s = b.streams_of(R2000);
    let layer = crate::tables::read_layer(&mut s, DwgHandle(0x10), &limits()).unwrap();
    assert_eq!(layer.name, "Murs");
    assert!(layer.locked && layer.on);
    assert_eq!(layer.color.aci(), Some(3));
    assert_eq!(layer.linetype, Some(DwgHandle(0x14)));
    assert!(s.data.remaining() < 8);
}

#[test]
fn a_block_gives_its_first_and_last_entity_instead_of_a_count() {
    let mut data = BitWriter::new();
    data.code_page_text(b"PORTE").bit(false).bs(0).bit(false);
    // Anonymous, has attributes, xref, overlaid, loaded; no count follows.
    data.bit(false).bit(false).bit(false).bit(false).bit(false);
    data.bd3([1.0, 2.0, 0.0]).code_page_text(b"").rc(0);
    data.code_page_text(b"Porte simple").bl(0);
    // Null, BLOCK, first and last entity, ENDBLK, layout.
    let h = handles(&[(4, 0), (3, 0x21), (4, 0x22), (4, 0x25), (3, 0x26), (5, 0)]);
    let b = Buffers::new(&data, &BitWriter::new(), &h);
    let mut s = b.streams_of(R2000);
    let block = crate::tables::read_block_header(&mut s, DwgHandle(0x20), &limits()).unwrap();
    assert_eq!(
        (block.name.as_str(), block.base),
        ("PORTE", [1.0, 2.0, 0.0])
    );
    assert_eq!(block.entities, [DwgHandle(0x22), DwgHandle(0x25)]);
    assert!(s.data.remaining() < 8 && s.handles.remaining() < 8);
}

#[test]
fn a_reference_gives_its_first_and_last_attribute_instead_of_a_count() {
    let mut data = BitWriter::new();
    data.bd3([5.0, 6.0, 0.0])
        .bits(3, 2)
        .bd(0.0)
        .bd3([0.0, 0.0, 1.0]);
    data.bit(true); // has attributes, and no count follows
    let h = handles(&[(5, 0x30), (4, 0x41), (4, 0x42), (3, 0x43)]);
    let b = Buffers::new(&data, &BitWriter::new(), &h);
    let mut s = b.streams_of(R2000);
    let insert = crate::entities::read_insert(&mut s, DwgHandle(0x40), &limits()).unwrap();
    assert_eq!(insert.block, Some(DwgHandle(0x30)));
    assert_eq!(insert.attribute_handles, [DwgHandle(0x41), DwgHandle(0x42)]);
    assert!(s.data.remaining() < 8);
}

#[test]
fn a_polyline_gives_its_first_and_last_vertex_instead_of_a_count() {
    let mut data = BitWriter::new();
    data.bs(1).bs(0).bd(0.0).bd(0.0).thickness(0.0).bd(0.0);
    data.extrusion([0.0, 0.0, 1.0]);
    let h = handles(&[(4, 0x51), (4, 0x53), (3, 0x54)]);
    let b = Buffers::new(&data, &BitWriter::new(), &h);
    let mut s = b.streams_of(R2000);
    let p = crate::entities::read_polyline2d(&mut s, &limits()).unwrap();
    assert_eq!(p.vertices, [DwgHandle(0x51), DwgHandle(0x53)]);
    assert!(s.data.remaining() < 8);
}

fn record(stored: Stored) -> Record {
    let look = Look {
        layer: None,
        color_index: 256,
        true_color: None,
        linetype_flags: 0,
        linetype: None,
        linetype_scale: 1.0,
        lineweight: 0,
        invisible: false,
    };
    Record { look, stored }
}

#[test]
fn the_chains_are_walked_from_the_first_to_the_last() {
    let h = DwgHandle;
    let mut data = BitWriter::new();
    data.bs(0).bs(0).bd(0.0).bd(0.0).thickness(0.0).bd(0.0);
    data.extrusion([0.0, 0.0, 1.0]);
    let b = Buffers::new(&data, &BitWriter::new(), &handles(&[(4, 0x51), (4, 0x53)]));
    let polyline = crate::entities::read_polyline2d(&mut b.streams_of(R2000), &limits()).unwrap();
    let mut pass = Pass::default();
    pass.records
        .insert(h(0x50), record(Stored::Polyline(polyline)));
    pass.next = BTreeMap::from([
        (h(0x50), Some(h(0x60))),
        (h(0x51), Some(h(0x52))),
        (h(0x52), Some(h(0x53))),
        (h(0x53), None),
        (h(0x60), None),
    ]);
    crate::chain::resolve(&mut pass).unwrap();
    let Some(Stored::Polyline(p)) = pass.records.get(&h(0x50)).map(|r| &r.stored) else {
        panic!("the polyline is kept");
    };
    assert_eq!(p.vertices, [h(0x51), h(0x52), h(0x53)]);
}

#[test]
fn a_chain_that_breaks_off_or_loops_is_refused() {
    let h = DwgHandle;
    let block = |first, last| {
        let mut data = BitWriter::new();
        data.code_page_text(b"B").bit(false).bs(0).bit(false);
        data.bit(false).bit(false).bit(false).bit(false).bit(false);
        data.bd3([0.0; 3])
            .code_page_text(b"")
            .rc(0)
            .code_page_text(b"")
            .bl(0);
        let list = [(4, 0), (3, 1), (4, first), (4, last), (3, 2), (5, 0)];
        let b = Buffers::new(&data, &BitWriter::new(), &handles(&list));
        crate::tables::read_block_header(&mut b.streams_of(R2000), h(0x20), &limits()).unwrap()
    };
    let run = |next: BTreeMap<DwgHandle, Option<DwgHandle>>| {
        let mut pass = Pass::default();
        pass.blocks.insert(h(0x20), block(0x22, 0x24));
        pass.next = next;
        crate::chain::resolve(&mut pass).map(|_| pass.blocks[&h(0x20)].entities.clone())
    };
    let whole = BTreeMap::from([(h(0x22), Some(h(0x23))), (h(0x23), Some(h(0x24)))]);
    assert_eq!(run(whole), Ok(vec![h(0x22), h(0x23), h(0x24)]));
    let broken = BTreeMap::from([(h(0x22), Some(h(0x23))), (h(0x23), None)]);
    let err = run(broken).unwrap_err();
    assert_eq!(err.kind, DwgErrorKind::InvalidHandle);
    let looping = BTreeMap::from([(h(0x22), Some(h(0x23))), (h(0x23), Some(h(0x22)))]);
    assert!(run(looping).is_err());
}

#[test]
fn an_mtext_has_no_background_before_r2004() {
    let mut data = BitWriter::new();
    data.bd3([1.0, 2.0, 0.0])
        .bd3([0.0, 0.0, 1.0])
        .bd3([1.0, 0.0, 0.0])
        .bd(40.0)
        .bd(2.5)
        .bs(1)
        .bs(1)
        .bd(2.5)
        .bd(30.0);
    data.code_page_text(b"Fa\xE7ade").bs(1).bd(1.0).bit(false);
    let b = Buffers::new(&data, &BitWriter::new(), &handles(&[(5, 0x11)]));
    let mut s = b.streams_of(R2000);
    let m = crate::text::read_mtext(&mut s, DwgHandle(0x40), &limits()).unwrap();
    assert_eq!(m.text, "Façade");
    assert_eq!((m.spacing_style, m.background), (1, None));
}

#[test]
fn a_hatch_has_no_gradient_fields_before_r2004() {
    let mut data = BitWriter::new();
    data.bd(0.0).bd3([0.0, 0.0, 1.0]).code_page_text(b"SOLID");
    data.bit(true).bit(false); // solid, not associative
    data.bl(1).bl(2).bit(false).bit(true).bl(3); // a closed polyline of 3 points
    for point in [[0.0, 0.0], [4.0, 0.0], [4.0, 4.0]] {
        data.rd2(point);
    }
    data.bl(0).bs(0).bs(1).bl(0); // no source, normal style, predefined, no seeds
    let b = Buffers::new(&data, &BitWriter::new(), &BitWriter::new());
    let mut s = b.streams_of(R2000);
    let hatch = crate::hatch::read(&mut s, &limits()).unwrap();
    assert_eq!(
        (hatch.name.as_str(), hatch.pattern.is_none()),
        ("SOLID", true)
    );
    assert_eq!(hatch.loops.len(), 1);
    assert!(s.data.remaining() < 8);
}

#[test]
fn classes_follow_one_another_and_end_at_their_kind() {
    use crate::framed::{CLASSES_END, CLASSES_START};
    let mut data = BitWriter::new();
    for (number, name) in [(500, &b"ACDBDICTIONARYWDFLT"[..]), (501, b"LAYOUT")] {
        data.bs(number).bs(0);
        data.code_page_text(b"ObjectDBX Classes")
            .code_page_text(b"AcDbSomething")
            .code_page_text(name);
        data.bit(false).bs(0x1F3);
    }
    let region = data.finish();
    let mut section = CLASSES_START.to_vec();
    section.extend((region.len() as u32).to_le_bytes());
    section.extend(&region);
    let crc = crc16(CRC16_SEED, &section[16..]);
    section.extend(crc.to_le_bytes());
    section.extend(CLASSES_END);
    let format = Format {
        version: R2000,
        codepage: 30,
    };
    let registry = crate::classes::parse_classes(&section, format, &limits()).unwrap();
    assert_eq!(registry.classes().len(), 2);
    let layout = registry.get(501).unwrap();
    assert_eq!(
        (layout.dxf_name.as_str(), layout.instance_count),
        ("LAYOUT", 0)
    );
}

#[test]
fn a_flat_file_hands_out_its_sections_in_place() {
    let mut file = b"AC1015".to_vec();
    file.resize(0x0B, 0);
    file.push(6); // the maintenance release
    file.resize(0x13, 0);
    file.extend(30u16.to_le_bytes()); // the code page
    file.extend(3u32.to_le_bytes());
    for (number, address, size) in [(0u8, 0x80u32, 4u32), (1, 0x84, 4), (2, 0x88, 6)] {
        file.push(number);
        file.extend(address.to_le_bytes());
        file.extend(size.to_le_bytes());
    }
    let crc = crc16(0, &file) ^ 0xA598; // three locators
    file.extend(crc.to_le_bytes());
    file.extend(FILE_HEADER_END);
    file.resize(0x80, 0);
    file.extend(b"headclasmap!!!");
    let cancelled = AtomicBool::new(false);
    let mut c = Container::open(&file, &limits(), &cancelled).unwrap();
    assert_eq!(
        (c.version(), c.maintenance_version(), c.codepage()),
        (R2000, 6, 30)
    );
    let map = c.read_section(section_names::HANDLES, &cancelled).unwrap();
    assert_eq!(map, b"map!!!");
    let objects = c.read_section(section_names::OBJECTS, &cancelled).unwrap();
    assert_eq!(
        objects, file,
        "the map's addresses are positions in the file"
    );
    let err = c
        .read_section(section_names::AUX_HEADER, &cancelled)
        .unwrap_err();
    assert_eq!(
        err.kind,
        DwgErrorKind::MissingSection(section_names::AUX_HEADER)
    );
}
