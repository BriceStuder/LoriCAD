//! Tests of the R14 (AC1014) entities whose values are all stored whole,
//! where R2000 leaves out the defaults or stores differences: the line, the
//! circle's thickness and extrusion, the reference's scales, the text, the
//! lightweight polyline's points, and the MTEXT without line spacing.

use crate::handles::DwgHandle;
use crate::limits::DwgLimits;
use crate::testkit::{BitWriter, Buffers};
use crate::version::DwgVersion;

const R14: DwgVersion = DwgVersion::R14;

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

#[test]
fn a_line_stores_both_points_whole() {
    let mut data = BitWriter::new();
    data.bd3([1.0, 2.0, 0.0]).bd3([4.0, 6.0, 0.0]);
    data.bd(0.0).bd3([0.0, 0.0, 1.0]); // thickness, extrusion: no bit forms
    let b = Buffers::new(&data, &BitWriter::new(), &BitWriter::new());
    let mut s = b.streams_of(R14);
    let line = crate::entities::read_line(&mut s).unwrap();
    assert_eq!((line.start, line.end), ([1.0, 2.0, 0.0], [4.0, 6.0, 0.0]));
    assert!(s.data.remaining() < 8);
}

#[test]
fn a_circle_stores_its_thickness_and_extrusion_whole() {
    let mut data = BitWriter::new();
    data.bd3([1.0, 2.0, 0.0])
        .bd(5.0)
        .bd(0.0)
        .bd3([0.0, 0.0, -1.0]);
    let b = Buffers::new(&data, &BitWriter::new(), &BitWriter::new());
    let mut s = b.streams_of(R14);
    let circle = crate::entities::read_circle(&mut s).unwrap();
    assert_eq!((circle.radius, circle.extrusion), (5.0, [0.0, 0.0, -1.0]));
    assert!(s.data.remaining() < 8);
}

#[test]
fn a_reference_stores_its_three_scales() {
    let mut data = BitWriter::new();
    data.bd3([5.0, 6.0, 0.0]).bd3([2.0, 3.0, 1.0]).bd(0.5);
    data.bd3([0.0, 0.0, 1.0]).bit(false); // no attributes
    let b = Buffers::new(&data, &BitWriter::new(), &handles(&[(5, 0x30)]));
    let mut s = b.streams_of(R14);
    let insert = crate::entities::read_insert(&mut s, DwgHandle(0x40), &limits()).unwrap();
    assert_eq!((insert.scale, insert.rotation), ([2.0, 3.0, 1.0], 0.5));
    assert_eq!(insert.block, Some(DwgHandle(0x30)));
    assert!(s.data.remaining() < 8);
}

fn text(horizontal: u16) -> Buffers {
    let mut data = BitWriter::new();
    data.bd(0.0).rd2([1.0, 2.0]).rd2([7.0, 2.0]); // elevation, the two points
    data.bd3([0.0, 0.0, 1.0]).bd(0.0); // extrusion, thickness
    data.bd(0.0).bd(0.25).bd(2.5).bd(1.0); // oblique, rotation, height, width
    data.code_page_text(b"Fa\xE7ade").bs(0).bs(horizontal).bs(0);
    Buffers::new(&data, &BitWriter::new(), &handles(&[(5, 0x11)]))
}

#[test]
fn a_text_stores_every_value_and_keeps_the_alignment_it_uses() {
    let b = text(1);
    let mut s = b.streams_of(R14);
    let t = crate::text::read_text(&mut s, DwgHandle(0x40), &limits()).unwrap();
    assert_eq!(
        (t.value.as_str(), t.height, t.rotation),
        ("Façade", 2.5, 0.25)
    );
    assert_eq!((t.horizontal, t.alignment), (1, Some([7.0, 2.0])));
    assert_eq!(t.style, Some(DwgHandle(0x11)));
    assert!(s.data.remaining() < 8);
    let b = text(0);
    let t = crate::text::read_text(&mut b.streams_of(R14), DwgHandle(0x40), &limits()).unwrap();
    assert_eq!(
        t.alignment, None,
        "left on the baseline: the point means nothing"
    );
}

#[test]
fn an_mtext_has_no_line_spacing() {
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
    data.code_page_text(b"Plan");
    let b = Buffers::new(&data, &BitWriter::new(), &handles(&[(5, 0x11)]));
    let mut s = b.streams_of(R14);
    let m = crate::text::read_mtext(&mut s, DwgHandle(0x40), &limits()).unwrap();
    assert_eq!(m.text, "Plan");
    assert_eq!((m.spacing_style, m.spacing), (1, 1.0), "AutoCAD's default");
    assert!(s.data.remaining() < 8);
}

#[test]
fn a_lightweight_polyline_stores_every_point_whole() {
    let mut data = BitWriter::new();
    data.bs(512).bl(3); // closed, three points
    for point in [[0.0, 0.0], [4.0, 0.0], [4.0, 3.0]] {
        data.rd2(point);
    }
    let b = Buffers::new(&data, &BitWriter::new(), &BitWriter::new());
    let mut s = b.streams_of(R14);
    let p = crate::entities::read_lwpolyline(&mut s, &limits()).unwrap();
    assert!(p.closed);
    assert_eq!(p.points, [[0.0, 0.0], [4.0, 0.0], [4.0, 3.0]]);
    assert!(s.data.remaining() < 8);
}
