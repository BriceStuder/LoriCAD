//! Arc length and jogged radius dimensions, written as `ARC_DIMENSION` and
//! `LARGE_RADIAL_DIMENSION` and read back.

use loricad_core::{DimKind, DimStyle, DimText, Dimension, Document, Entity, Point};

use crate::dxf::{read, write2000};

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn near(a: Point, b: Point) -> bool {
    (a.x - b.x).hypot(a.y - b.y) < 1e-6
}

fn text_of(document: &Document) -> String {
    String::from_utf8(write2000::write(document).unwrap().bytes).unwrap()
}

fn drawing(dimensions: &[Dimension]) -> Document {
    let mut document = Document::default();
    for d in dimensions {
        document.add(Entity::Dimension(Box::new(d.clone())));
    }
    document
}

/// The groups of the first entity called `name`.
fn groups(text: &str, name: &str) -> Vec<(i32, String)> {
    let lines: Vec<&str> = text.lines().collect();
    let pairs = lines
        .chunks(2)
        .map(|c| (c[0].trim().parse().unwrap(), c[1]));
    pairs
        .skip_while(|(code, value)| !(*code == 0 && *value == name))
        .skip(1)
        .take_while(|(code, _)| *code != 0)
        .map(|(code, value)| (code, value.to_owned()))
        .collect()
}

/// An arc from east to south, three quarters of a turn, with a leader.
fn arc(style: &DimStyle) -> Dimension {
    let (centre, at) = (p(100.0, 50.0), p(85.0, 65.0));
    let mut d = Dimension::arc_length(centre, p(110.0, 50.0), p(100.0, 40.0), at, style);
    if let DimKind::ArcLength { leader, .. } = &mut d.kind {
        *leader = true;
    }
    d
}

fn jogged(style: &DimStyle) -> Dimension {
    let (centre, chord) = (p(0.0, 0.0), p(300.0, 400.0));
    Dimension::jogged(centre, chord, p(200.0, 320.0), p(250.0, 360.0), style)
}

#[test]
fn they_come_back_as_they_were() {
    let style = DimStyle::default();
    let mut part = Dimension::arc_length(
        p(0.0, 0.0),
        p(0.0, 10.0),
        p(-10.0, 0.0),
        p(-9.0, 9.0),
        &style,
    );
    part.text = DimText::Custom("{\\L<>} DÉV.".to_owned());
    let mut changed = arc(&style);
    changed.style.text_height = 7.0;
    changed.style.arc_symbol = 1;
    let mut hidden = jogged(&style);
    hidden.text = DimText::Hidden;
    let mut turned = jogged(&style);
    turned.style.precision = 0;
    turned.text_angle = Some(0.25);
    turned.text_pos = Some(p(210.0, 350.0));
    let mut moved = arc(&style);
    moved.text_pos = Some(p(75.0, 45.0));
    let mirrored = [arc(&style), moved.clone(), jogged(&style), turned.clone()]
        .map(|d| d.mirrored(p(0.0, 0.0), p(1.0, 3.0)));
    let mut wanted = vec![part, changed, hidden, turned, moved];
    wanted.extend(mirrored);

    let back = read::read(text_of(&drawing(&wanted)).as_bytes()).unwrap();
    assert!(back.warnings.is_empty(), "{:?}", back.warnings);
    let found = back.document.objects().iter();
    let found = found.filter_map(|o| match &o.entity {
        Entity::Dimension(d) => Some(d),
        _ => None,
    });
    let found: Vec<_> = found.collect();
    assert_eq!(found.len(), wanted.len());
    for (got, want) in found.into_iter().zip(&wanted) {
        let points = got.points().into_iter().zip(want.points());
        assert_eq!(got.points().len(), want.points().len());
        assert!(points.into_iter().all(|(a, b)| near(a, b)), "{want:?}");
        let leader = |d: &Dimension| matches!(d.kind, DimKind::ArcLength { leader: true, .. });
        assert_eq!(leader(got), leader(want));
        let measured = got.measurement().unwrap() - want.measurement().unwrap();
        assert!(measured.abs() < 1e-9, "{want:?}");
        assert_eq!(got.text, want.text);
        assert_eq!(got.text_pos.is_some(), want.text_pos.is_some());
        let moved = got.text_pos.zip(want.text_pos);
        assert!(moved.is_none_or(|(a, b)| near(a, b)), "{want:?}");
        assert_eq!(got.text_angle.is_some(), want.text_angle.is_some());
        assert_eq!(got.style.text_height, want.style.text_height);
        assert_eq!(got.style.precision, want.style.precision);
        assert_eq!(got.style.arc_symbol, want.style.arc_symbol);
        assert_eq!(got.picture().len(), want.picture().len());
    }
}

/// The order and the values of an `ARC_DIMENSION` AutoCAD 2018 saved, but for
/// those it adds of its own (280, 73 to 75).
#[test]
fn an_arc_length_has_the_groups_autocad_writes() {
    let text = text_of(&drawing(&[arc(&DimStyle::default())]));
    let found = groups(&text, "ARC_DIMENSION");
    let from = found.iter().position(|g| g.1 == "AcDbDimension").unwrap();
    let codes: Vec<i32> = found[from..].iter().map(|g| g.0).collect();
    let common = [100, 2, 10, 20, 30, 11, 21, 31, 70, 71, 42, 3];
    let own = [
        100, 13, 23, 33, 14, 24, 34, 15, 25, 35, 70, 40, 41, 71, 16, 26, 36, 17, 27, 37,
    ];
    assert_eq!(codes[..common.len()], common);
    assert_eq!(codes[common.len()..][..own.len()], own);
    let value = |i: usize| found[from + i].1.trim();
    assert_eq!(value(8), "37");
    let measured: f64 = value(10).parse().unwrap();
    assert!((measured - 15.0 * std::f64::consts::PI).abs() < 1e-9);
    assert_eq!(value(common.len()), "AcDbArcDimension");
    assert_eq!(value(common.len() + 13), "1", "it has a leader");
}

#[test]
fn a_jogged_radius_has_the_groups_autocad_writes() {
    let text = text_of(&drawing(&[jogged(&DimStyle::default())]));
    let found = groups(&text, "LARGE_RADIAL_DIMENSION");
    let from = found.iter().position(|g| g.1 == "AcDbDimension").unwrap();
    let codes: Vec<i32> = found[from..].iter().map(|g| g.0).collect();
    let common = [100, 2, 10, 20, 30, 11, 21, 31, 70, 71, 42, 3];
    let own = [100, 13, 23, 33, 14, 24, 34, 15, 25, 35, 40];
    assert_eq!(codes[..common.len()], common);
    assert_eq!(codes[common.len()..][..own.len()], own);
    assert_eq!(found[from + 8].1.trim(), "41");
    assert_eq!(found[from + 10].1.trim(), "500");
}

#[test]
fn their_classes_are_declared_in_a_2007_file_only_when_used() {
    let style = DimStyle::default();
    let plain = text_of(&drawing(&[Dimension::radius(
        p(0.0, 0.0),
        p(5.0, 0.0),
        &style,
    )]));
    assert!(plain.contains("AC1015"));
    assert!(!plain.contains("ARC_DIMENSION") && !plain.contains("LARGE_RADIAL"));

    let both = text_of(&drawing(&[arc(&style), arc(&style), jogged(&style)]));
    assert!(both.contains("AC1021"));
    for (name, class, count) in [
        ("ARC_DIMENSION", "AcDbArcDimension", 2),
        ("LARGE_RADIAL_DIMENSION", "AcDbRadialDimensionLarge", 1),
    ] {
        let wanted = format!(
            "  0\r\nCLASS\r\n  1\r\n{name}\r\n  2\r\n{class}\r\n  3\r\nObjectDBX Classes\r\n \
             90\r\n1025\r\n 91\r\n{count}\r\n280\r\n0\r\n281\r\n1\r\n"
        );
        assert!(both.contains(&wanted), "{name}");
    }
}

/// The measured arc is the one AutoCAD shows the dimension over, wherever the
/// dimension arc was placed from.
#[test]
fn a_dimension_arc_placed_from_the_other_side_keeps_its_place() {
    let style = DimStyle::default();
    let at = p(-20.0, 0.0);
    let d = Dimension::arc_length(p(0.0, 0.0), p(10.0, 0.0), p(0.0, 10.0), at, &style);
    let back = read::read(text_of(&drawing(std::slice::from_ref(&d))).as_bytes()).unwrap();
    let Entity::Dimension(got) = &back.document.objects()[0].entity else {
        panic!("a dimension");
    };
    assert_eq!(got.measurement(), d.measurement());
    assert!(near(got.text_centre().unwrap(), d.text_centre().unwrap()));
}
