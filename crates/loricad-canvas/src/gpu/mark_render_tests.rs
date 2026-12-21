//! The selection drawn for real, offscreen: a marked line is drawn again in
//! the selection's colour with a glow about it, a text's frame shows only
//! while selected, and the object an editor is open on is left out.

use super::*;
use crate::gpu::marks::MARK_WIDTH;
use crate::gpu::scene::FRAME;

/// A green line along the X axis (no red in it) at place 0 in the drawing
/// order, of `weight`.
fn green(weight: f32) -> Seg {
    Seg {
        rgba: [0, 255, 0, 255],
        weight,
        ..seg([-100.0, 0.0], [100.0, 0.0], 200.0, 0.0)
    }
}

/// The view, with a red selection and a dimmer red glow.
fn red_selection() -> ViewUniform {
    ViewUniform {
        orders: 1,
        glow: 6.0,
        selected: [1.0, 0.0, 0.0, 1.0],
        selected_glow: [0.5, 0.0, 0.0, 0.5],
        ..view(0.0)
    }
}

/// The marks with place 0 selected, or none.
fn marks(selected: bool) -> Vec<u32> {
    let mut bits = vec![0u32; MARK_WIDTH as usize];
    bits[0] = u32::from(selected);
    bits
}

#[test]
fn a_selected_line_is_drawn_bright_over_its_glow() {
    let (Some(plain), Some(chosen)) = (
        render_marked(Input::Plain(&[green(1.5)]), red_selection(), &marks(false)),
        render_marked(Input::Plain(&[green(1.5)]), red_selection(), &marks(true)),
    ) else {
        return;
    };
    assert_eq!(middle(&plain, 10, false), 0, "not selected: no red");
    assert!(middle(&chosen, 10, false) > 170, "the line in red");
    // Two pixels off the line only the glow reaches.
    let glow = at(&chosen, 10, 29).max(at(&chosen, 10, 34));
    assert!(glow > 60 && glow < 170, "the glow beside it: {glow}");
    assert_eq!(at(&chosen, 10, 20), 0, "nothing further out");
}

#[test]
fn a_frame_shows_only_while_its_text_is_selected() {
    let frame = green(FRAME);
    let (Some(plain), Some(chosen)) = (
        render_marked(Input::Plain(&[frame]), red_selection(), &marks(false)),
        render(Input::Plain(&[frame]), red_selection()),
    ) else {
        return;
    };
    assert_eq!(middle(&plain, 10, false), 0, "a frame alone is not drawn");
    assert_eq!(middle(&chosen, 10, false), 0, "nor with no highlight");
    let Some(lit) = render_marked(Input::Plain(&[frame]), red_selection(), &marks(true)) else {
        return;
    };
    assert!(middle(&lit, 10, false) > 100, "selected, it shows");
    assert_eq!(at(&lit, 10, 29), 0, "with no glow");
}

#[test]
fn the_object_an_editor_is_open_on_is_left_out() {
    let line = seg([-100.0, 0.0], [100.0, 0.0], 200.0, 0.0);
    let hidden = ViewUniform {
        orders: 1,
        hidden: [0, 1],
        ..view(0.0)
    };
    let Some(red) = render(Input::Plain(&[line]), hidden) else {
        return;
    };
    assert_eq!(middle(&red, 10, false), 0);
}
