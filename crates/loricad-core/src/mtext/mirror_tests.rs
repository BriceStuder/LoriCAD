use super::*;
use crate::text_style::{TextStyle, TextStyleId};

fn text(backward: bool, upside_down: bool) -> MText {
    MText {
        mirror: TextMirror {
            backward,
            upside_down,
        },
        ..MText::new(Point::new(10.0, 5.0), 2.0, "Hello", TextStyleId::STANDARD)
    }
}

/// Where the first glyph's origin lands in the drawing.
fn first_glyph(t: &MText) -> (f64, f64) {
    let layout = t.layout(&TextStyle::standard());
    let g = &layout.glyphs[0];
    let p = t.world_point(&layout, g.x, g.y);
    (p.x, p.y)
}

fn middle(points: &[Point]) -> (f64, f64) {
    let n = points.len() as f64;
    (
        points.iter().map(|p| p.x).sum::<f64>() / n,
        points.iter().map(|p| p.y).sum::<f64>() / n,
    )
}

#[test]
fn unmirrored_text_starts_right_of_and_below_its_insertion_point() {
    let (x, y) = first_glyph(&text(false, false));
    assert!(x >= 10.0 && y < 5.0);
}

#[test]
fn backward_text_runs_left_from_the_insertion_point() {
    let (x, y) = first_glyph(&text(true, false));
    let (x0, y0) = first_glyph(&text(false, false));
    assert!(
        (x - 10.0 + (x0 - 10.0)).abs() < 1e-9,
        "x reflected about 10"
    );
    assert!((y - y0).abs() < 1e-9);
}

#[test]
fn upside_down_text_hangs_above_the_insertion_point() {
    let (x, y) = first_glyph(&text(false, true));
    let (x0, y0) = first_glyph(&text(false, false));
    assert!((x - x0).abs() < 1e-9);
    assert!((y - 5.0 + (y0 - 5.0)).abs() < 1e-9, "y reflected about 5");
    assert!(y > 5.0);
}

#[test]
fn both_flags_turn_the_text_half_a_turn_about_the_insertion_point() {
    let (x, y) = first_glyph(&text(true, true));
    let (x0, y0) = first_glyph(&text(false, false));
    assert!((x - 10.0 + (x0 - 10.0)).abs() < 1e-9);
    assert!((y - 5.0 + (y0 - 5.0)).abs() < 1e-9);
}

#[test]
fn a_style_s_flags_do_not_mirror_multiline_text() {
    let style = TextStyle {
        backward: true,
        upside_down: true,
        ..TextStyle::standard()
    };
    let t = text(false, false);
    assert!(!t.layout(&style).backward && !t.layout(&style).upside_down);
}

#[test]
fn layout_point_undoes_world_point_when_mirrored() {
    let t = text(true, true);
    let layout = t.layout(&TextStyle::standard());
    let world = t.world_point(&layout, 3.0, -1.5);
    let (x, y) = t.layout_point(&layout, world);
    assert!((x - 3.0).abs() < 1e-9 && (y + 1.5).abs() < 1e-9);
}

#[test]
fn a_mirrored_layout_is_not_taken_from_the_memory_of_an_unmirrored_one() {
    let plain = text(false, false).layout(&TextStyle::standard());
    let back = text(true, false).layout(&TextStyle::standard());
    assert!(!plain.backward && back.backward);
}

#[test]
fn the_frame_and_bounds_lie_where_mirrored_text_is_drawn() {
    let plain = text(false, false);
    let (px, py) = middle(&plain.frame());
    for (backward, upside_down) in [(true, false), (false, true), (true, true)] {
        let t = text(backward, upside_down);
        let (x, y) = middle(&t.frame());
        let want = (
            if backward { 20.0 - px } else { px },
            if upside_down { 10.0 - py } else { py },
        );
        assert!((x - want.0).abs() < 1e-9 && (y - want.1).abs() < 1e-9);
        let b = t.bounds();
        assert!(b.min.x <= x && x <= b.max.x && b.min.y <= y && y <= b.max.y);
    }
    assert!(text(true, false).bounds().max.x <= 10.0 + 1e-9);
    assert!(text(false, true).bounds().min.y >= 5.0 - 1e-9);
}

#[test]
fn picking_follows_the_mirror() {
    let t = text(true, true);
    let (x, y) = middle(&t.text_frame());
    let p = Point::new(x, y);
    assert!(t.text_contains(p) && t.contains(p));
    // The same spot on the unmirrored side is empty.
    let across = Point::new(20.0 - x, 10.0 - y);
    assert!(!t.text_contains(across) && !t.contains(across));
    assert!(text(false, false).text_contains(across));
}

#[test]
fn a_wrapped_text_s_grips_sit_on_its_mirrored_frame_and_drag_the_right_way() {
    let wrapped = MText {
        reference_width: 8.0,
        ..text(true, false)
    };
    let grips = wrapped.grips();
    let frame = wrapped.frame();
    // The right-edge middle is the middle of the frame's right side, which
    // for backward text is the one on the left of the insertion point.
    let edge = Point::new(
        (frame[1].x + frame[2].x) / 2.0,
        (frame[1].y + frame[2].y) / 2.0,
    );
    assert!((grips[1].at.x - edge.x).abs() < 1e-9 && (grips[1].at.y - edge.y).abs() < 1e-9);
    let moved = wrapped
        .with_grip_moved(1, Point::new(grips[1].at.x - 2.0, grips[1].at.y))
        .unwrap();
    assert!(
        (moved.reference_width - 10.0).abs() < 1e-9,
        "dragged outwards"
    );
}
