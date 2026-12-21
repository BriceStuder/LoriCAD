//! Text drawn for real, offscreen: both kinds of glyph land as a stem of
//! the right size, and small stroke text comes out lighter, not bolder.

use super::*;

/// A capital I in the foreground colour (white), `height` units tall, in the middle of the view, in the
/// LC Roman stroke face or the bundled outline face.
fn letter_i(height: f64, stroke: bool) -> Option<Vec<u8>> {
    use loricad_core::text_style::FontDescriptor;
    use loricad_core::{Document, Entity, MText, Point, TextStyle, TextStyleId};
    let mut style = TextStyle::standard();
    if stroke {
        style.font = FontDescriptor::LcRoman {
            bold: false,
            italic: false,
        };
    }
    let text = MText::new(Point::new(0.0, 0.0), height, "I", TextStyleId::STANDARD);
    let mut doc = Document::from_entities([Entity::MText(Box::new(text))]);
    let _ = doc.replace_text_style(style);
    let scene = crate::gpu::scene::build(&doc, &[]);
    render(Input::Text(&scene.text), view(0.0))
}

/// A vertical stem about 40 pixels tall (160 units at 0.25 points a unit)
/// and a few pixels wide, and nothing else.
fn assert_stem(red: &[u8]) {
    let lit = |x: u32, y: u32| at(red, x, y) > 170;
    let rows: Vec<u32> = (0..SIDE)
        .filter(|&y| (0..SIDE).any(|x| lit(x, y)))
        .collect();
    assert!(rows.len() >= 36, "{} rows lit", rows.len());
    for y in rows {
        let cols: Vec<u32> = (0..SIDE).filter(|&x| lit(x, y)).collect();
        let width = cols.last().unwrap_or(&0) - cols.first().unwrap_or(&0) + 1;
        assert!((3..=8).contains(&width), "row {y}: {width} pixels wide");
    }
}

#[test]
fn a_stroke_letter_is_drawn_with_its_pen() {
    let Some(red) = letter_i(160.0, true) else {
        return;
    };
    assert_stem(&red);
}

#[test]
fn an_outline_letter_is_filled() {
    let Some(red) = letter_i(160.0, false) else {
        return;
    };
    assert_stem(&red);
}

#[test]
fn small_stroke_text_comes_out_lighter_not_bolder() {
    // 8 units tall at 0.25 points a unit is 2 points, under the 12 the tiles
    // draw as a picture with the true pen (a tenth of the cap height, 0.2
    // points): a faint stem, not one widened to 1.1 points.
    let Some(red) = letter_i(8.0, true) else {
        return;
    };
    let lit = (0..SIDE).flat_map(|y| (0..SIDE).map(move |x| (x, y)));
    let brightest = lit.map(|(x, y)| at(&red, x, y)).max().unwrap_or(0);
    assert!(
        brightest > 0 && brightest < 150,
        "a faint stem: {brightest}"
    );
}
