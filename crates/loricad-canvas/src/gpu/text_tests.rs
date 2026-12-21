//! Text in the scene: glyph shapes kept once and placed by each glyph, in
//! both kinds of face (no GPU needed).

use loricad_core::text_style::FontDescriptor;
use loricad_core::{Document, Entity, MText, Point, TextStyle, TextStyleId};

use super::scene;

fn paragraph(contents: &str, rotation: f64) -> Entity {
    let mut text = MText::new(Point::new(0.0, 0.0), 2.5, contents, TextStyleId::STANDARD);
    text.direction = Point::new(rotation.cos(), rotation.sin());
    Entity::MText(Box::new(text))
}

fn in_lc_roman(doc: &mut Document) {
    let mut style = TextStyle::standard();
    style.font = FontDescriptor::LcRoman {
        bold: false,
        italic: false,
    };
    let _ = doc.replace_text_style(style);
}

#[test]
fn a_shape_is_kept_once_and_placed_by_each_glyph() {
    let doc = Document::from_entities([paragraph("AAB", 0.0), paragraph("A", 0.0)]);
    let text = scene::build(&doc, &[]).text;
    assert_eq!(text.placements.len(), 4);
    let counts: Vec<u32> = text.runs.iter().map(|r| r.instances.len() as u32).collect();
    assert_eq!(counts, vec![3, 1], "three As, one B");
    assert!(
        text.runs.iter().all(|r| !r.pen),
        "the bundled face is outlines"
    );
    assert!(text.pens.is_empty());
}

#[test]
fn a_stroke_face_is_drawn_with_a_pen() {
    let mut doc = Document::from_entities([paragraph("IO", 0.0)]);
    in_lc_roman(&mut doc);
    let text = scene::build(&doc, &[]).text;
    assert_eq!(text.runs.len(), 2);
    assert!(text.runs.iter().all(|r| r.pen));
    assert!(text.outlines.is_empty());
    assert_eq!(text.pens.len() % 6, 0, "six corners to a piece");
    // The pen is about a tenth of the cap height, so a few tenths of a unit
    // for text 2.5 tall.
    let pen = text.placements[0].pen;
    assert!(pen > 0.05 && pen < 0.6, "{pen}");
    assert!(text.placements[0].most_pen > pen);
}

#[test]
fn single_line_text_and_inline_colours_are_drawn() {
    let single =
        loricad_core::SingleLineText::new(Point::new(0.0, 5.0), 2.5, "Hi", TextStyleId::STANDARD);
    let doc = Document::from_entities([Entity::Text(Box::new(single)), paragraph("{\\C1;R}", 0.0)]);
    let s = scene::build(&doc, &[]);
    assert!(s.live.is_empty());
    assert_eq!(s.text.placements.len(), 3);
    let red = s
        .text
        .placements
        .iter()
        .filter(|g| g.rgba == [255, 0, 0, 255]);
    assert_eq!(red.count(), 1, "the R in colour 1");
}

#[test]
fn a_turned_text_turns_its_glyphs() {
    let quarter = std::f64::consts::FRAC_PI_2;
    let doc = Document::from_entities([paragraph("A", quarter)]);
    let g = scene::build(&doc, &[]).text.placements[0];
    assert!(
        g.across[0].abs() < 1e-9 && g.across[1] > 0.0,
        "{:?}",
        g.across
    );
    assert!(g.up[0] < 0.0 && g.up[1].abs() < 1e-9, "{:?}", g.up);
}
