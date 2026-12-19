use super::*;
use crate::text_style::{TextStyle, TextStyleId};

fn text() -> MText {
    MText::new(Point::new(10.0, 5.0), 2.0, "Hello", TextStyleId::STANDARD)
}

fn style(backward: bool, upside_down: bool) -> TextStyle {
    TextStyle {
        backward,
        upside_down,
        ..TextStyle::standard()
    }
}

/// Where the first glyph's origin lands in the drawing.
fn first_glyph(t: &MText, s: &TextStyle) -> (f64, f64) {
    let layout = t.layout(s);
    let g = &layout.glyphs[0];
    let p = t.world_point(&layout, g.x, g.y);
    (p.x, p.y)
}

#[test]
fn unmirrored_text_starts_right_of_and_below_its_insertion_point() {
    let (x, y) = first_glyph(&text(), &style(false, false));
    assert!(x >= 10.0 && y < 5.0);
}

#[test]
fn backward_text_runs_left_from_the_insertion_point() {
    let t = text();
    let (x, y) = first_glyph(&t, &style(true, false));
    let (x0, y0) = first_glyph(&t, &style(false, false));
    assert!(
        (x - 10.0 + (x0 - 10.0)).abs() < 1e-9,
        "x reflected about 10"
    );
    assert!((y - y0).abs() < 1e-9);
    let layout = t.layout(&style(true, false));
    let last = layout.glyphs.last().unwrap();
    assert!(t.world_point(&layout, last.x, last.y).x < 10.0);
}

#[test]
fn upside_down_text_hangs_above_the_insertion_point() {
    let t = text();
    let (x, y) = first_glyph(&t, &style(false, true));
    let (x0, y0) = first_glyph(&t, &style(false, false));
    assert!((x - x0).abs() < 1e-9);
    assert!((y - 5.0 + (y0 - 5.0)).abs() < 1e-9, "y reflected about 5");
    assert!(y > 5.0);
}

#[test]
fn both_flags_turn_the_text_half_a_turn_about_the_insertion_point() {
    let t = text();
    let (x, y) = first_glyph(&t, &style(true, true));
    let (x0, y0) = first_glyph(&t, &style(false, false));
    assert!((x - 10.0 + (x0 - 10.0)).abs() < 1e-9);
    assert!((y - 5.0 + (y0 - 5.0)).abs() < 1e-9);
}

#[test]
fn the_text_s_own_mirror_counts_like_its_style() {
    let own = MText {
        mirror: TextMirror {
            backward: true,
            upside_down: false,
        },
        ..text()
    };
    assert_eq!(
        first_glyph(&own, &style(false, false)),
        first_glyph(&text(), &style(true, false))
    );
}

#[test]
fn layout_point_undoes_world_point_when_mirrored() {
    let t = text();
    let s = style(true, true);
    let layout = t.layout(&s);
    let world = t.world_point(&layout, 3.0, -1.5);
    let (x, y) = t.layout_point(&layout, world);
    assert!((x - 3.0).abs() < 1e-9 && (y + 1.5).abs() < 1e-9);
}

#[test]
fn a_mirrored_layout_is_not_taken_from_the_memory_of_an_unmirrored_one() {
    let t = text();
    let plain = t.layout(&style(false, false));
    let back = t.layout(&style(true, false));
    assert!(!plain.backward && back.backward);
}
