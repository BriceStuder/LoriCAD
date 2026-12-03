use loricad_core::Entity;
use tempfile::TempDir;

use super::*;
use crate::state::AppState;

/// A 120 x 80 picture: a 4-pixel-thick rectangle outline from (20, 20) to
/// (100, 60), black on white.
fn drawing() -> (AppState, TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("lines.png");
    let mut page = image::RgbaImage::from_pixel(120, 80, image::Rgba([255, 255, 255, 255]));
    let black = image::Rgba([0, 0, 0, 255]);
    for x in 20..=100u32 {
        for t in 0..4 {
            page.put_pixel(x, 20 + t, black);
            page.put_pixel(x, 57 + t, black);
        }
    }
    for y in 20..=60u32 {
        for t in 0..4 {
            page.put_pixel(20 + t, y, black);
            page.put_pixel(97 + t, y, black);
        }
    }
    page.save(&path).unwrap();
    let typed = path.to_string_lossy().replace('\\', "/");
    let mut state = AppState::new();
    state.start_command("-IMAGE", crate::image_cmd::image_attach_line);
    state.settle_command();
    for answer in [typed.as_str(), "0,0", "1", "0"] {
        state.cmd_submit(answer);
        state.settle_command();
    }
    (state, dir)
}

fn traced(state: &AppState) -> Vec<Entity> {
    state
        .session()
        .document()
        .objects()
        .iter()
        .map(|o| o.entity.clone())
        .filter(|e| !matches!(e, Entity::Image(_)))
        .collect()
}

fn run(state: &mut AppState, then: &[&str]) {
    state.select_all();
    state.start_command("IMAGETRACE", image_trace);
    state.settle_command();
    for answer in then {
        if *answer == "enter" {
            state.answer_enter();
        } else {
            state.cmd_submit(answer);
        }
        state.settle_command();
    }
}

#[test]
fn a_rectangle_of_thick_strokes_traces_to_one_closed_polyline_of_four_corners() {
    let (mut state, _dir) = drawing();
    run(&mut state, &["enter"]);
    let made = traced(&state);
    assert_eq!(made.len(), 1, "{made:?}");
    let Entity::Polyline { points, closed, .. } = &made[0] else {
        panic!("a polyline was expected: {made:?}");
    };
    assert!(*closed);
    assert_eq!(points.len(), 4, "{points:?}");
    let (mut min, mut max) = (Point::new(1e9, 1e9), Point::new(-1e9, -1e9));
    for p in points {
        min = Point::new(min.x.min(p.x), min.y.min(p.y));
        max = Point::new(max.x.max(p.x), max.y.max(p.y));
    }
    // The centre lines of the strokes (rows run down; the picture is 80 high).
    assert!(
        (min.x - 21.5).abs() < 1.6 && (max.x - 98.5).abs() < 1.6,
        "{min:?} {max:?}"
    );
    assert!(
        (min.y - 20.5).abs() < 1.6 && (max.y - 58.5).abs() < 1.6,
        "{min:?} {max:?}"
    );
    assert_eq!(state.session().document().validate(), Ok(()));
    state.undo();
    assert!(traced(&state).is_empty(), "one undo step");
}

#[test]
fn an_area_traces_only_what_is_inside_it() {
    let (mut state, _dir) = drawing();
    // The area holds the left side of the rectangle and the first part of its
    // top and bottom: one open polyline shaped like a C.
    run(&mut state, &["10,10", "35,70"]);
    let made = traced(&state);
    assert_eq!(made.len(), 1, "{made:?}");
    let Entity::Polyline { points, closed, .. } = &made[0] else {
        panic!("a polyline was expected: {made:?}");
    };
    assert!(!closed);
    assert!(
        points.iter().all(|p| p.x < 36.0),
        "nothing outside the area: {points:?}"
    );
    let (low, high) = points
        .iter()
        .fold((1e9f64, -1e9f64), |(l, h), p| (l.min(p.y), h.max(p.y)));
    assert!((high - low - 37.0).abs() < 4.0, "{low} {high}");
}

/// A 160 x 120 picture of a ring of centre (60, 60) and radius 30, and, if
/// `half`, only its upper half, with strokes 4 pixels thick.
fn ring(half: bool) -> (AppState, TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ring.png");
    let mut page = image::RgbaImage::from_pixel(160, 120, image::Rgba([255, 255, 255, 255]));
    for y in 0..120u32 {
        for x in 0..160u32 {
            let d = (f64::from(x) - 60.0).hypot(f64::from(y) - 60.0);
            if (d - 30.0).abs() <= 2.0 && (!half || y <= 60) {
                page.put_pixel(x, y, image::Rgba([0, 0, 0, 255]));
            }
        }
    }
    page.save(&path).unwrap();
    let typed = path.to_string_lossy().replace('\\', "/");
    let mut state = AppState::new();
    state.start_command("-IMAGE", crate::image_cmd::image_attach_line);
    state.settle_command();
    for answer in [typed.as_str(), "0,0", "1", "0"] {
        state.cmd_submit(answer);
        state.settle_command();
    }
    (state, dir)
}

#[test]
fn a_ring_traces_to_a_circle() {
    let (mut state, _dir) = ring(false);
    run(&mut state, &["enter"]);
    let made = traced(&state);
    assert_eq!(made.len(), 1, "{made:?}");
    let Entity::Circle { center, radius } = &made[0] else {
        panic!("a circle was expected: {made:?}");
    };
    // Rows run down from the top of 120.
    assert!(
        (center.x - 60.5).abs() < 1.0 && (center.y - 59.5).abs() < 1.0,
        "{center:?}"
    );
    assert!((radius - 30.0).abs() < 1.0, "{radius}");
}

#[test]
fn half_a_ring_traces_to_an_arc() {
    let (mut state, _dir) = ring(true);
    run(&mut state, &["enter"]);
    let made = traced(&state);
    assert_eq!(made.len(), 1, "{made:?}");
    let Entity::Arc { radius, .. } = &made[0] else {
        panic!("an arc was expected: {made:?}");
    };
    assert!((radius - 30.0).abs() < 1.0, "{radius}");
    assert_eq!(state.session().document().validate(), Ok(()));
}

/// A 100 x 40 picture of one 3-pixel line along y = 20 with a break in it,
/// and a line of the same kind with a break too wide to join below it.
fn broken() -> (AppState, TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("broken.png");
    let mut page = image::RgbaImage::from_pixel(100, 40, image::Rgba([255, 255, 255, 255]));
    let black = image::Rgba([0, 0, 0, 255]);
    for (x0, x1, y) in [
        (10u32, 40u32, 12u32),
        (46, 90, 12),
        (10, 30, 28),
        (60, 90, 28),
    ] {
        for x in x0..=x1 {
            for t in 0..3 {
                page.put_pixel(x, y + t, black);
            }
        }
    }
    page.save(&path).unwrap();
    let typed = path.to_string_lossy().replace('\\', "/");
    let mut state = AppState::new();
    state.start_command("-IMAGE", crate::image_cmd::image_attach_line);
    state.settle_command();
    for answer in [typed.as_str(), "0,0", "1", "0"] {
        state.cmd_submit(answer);
        state.settle_command();
    }
    (state, dir)
}

#[test]
fn a_small_break_in_a_line_is_joined_and_a_wide_one_is_not() {
    let (mut state, _dir) = broken();
    run(&mut state, &["enter"]);
    let made = traced(&state);
    assert_eq!(made.len(), 3, "{made:?}");
    let long = made.iter().filter(|e| match e {
        Entity::Line { start, end } => (end.x - start.x).abs() > 70.0,
        _ => false,
    });
    assert_eq!(long.count(), 1, "the upper line is one: {made:?}");
}

#[test]
fn a_blank_area_says_so_and_changes_nothing() {
    let (mut state, _dir) = drawing();
    run(&mut state, &["50,30", "70,45"]);
    assert!(traced(&state).is_empty());
}
