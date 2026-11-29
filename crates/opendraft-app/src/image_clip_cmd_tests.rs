use std::path::PathBuf;

use opendraft_core::{Entity, ImageClip, ImageClipBoundary, ImageEntity, Point};
use tempfile::TempDir;

use super::*;
use crate::state::AppState;

/// A 10 x 8 picture attached at the origin with this rotation (degrees).
fn drawing(rotation: &str) -> (AppState, TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let path: PathBuf = dir.path().join("plan.png");
    image::RgbaImage::from_pixel(10, 8, image::Rgba([10, 20, 30, 255]))
        .save(&path)
        .unwrap();
    let typed = path.to_string_lossy().replace('\\', "/");
    let mut state = AppState::new();
    state.start_command("IMAGEATTACH", crate::image_cmd::image_attach);
    state.settle_command();
    for answer in [typed.as_str(), "0,0", "1", rotation] {
        state.cmd_submit(answer);
        state.settle_command();
    }
    (state, dir)
}

fn picture(state: &AppState) -> ImageEntity {
    state
        .session()
        .document()
        .objects()
        .iter()
        .find_map(|o| match &o.entity {
            Entity::Image(i) => Some((**i).clone()),
            _ => None,
        })
        .expect("a picture")
}

/// Starts IMAGECLIP with the whole drawing selected, which skips its first stage.
fn start(state: &mut AppState) {
    state.select_all();
    state.start_command("IMAGECLIP", image_clip);
    state.settle_command();
}

fn answer(state: &mut AppState, keyword: &str) {
    state.answer_keyword(keyword);
    state.settle_command();
}

fn point(state: &mut AppState, x: f64, y: f64) {
    state.answer_point(Point::new(x, y));
    state.settle_command();
}

fn rectangle(state: &mut AppState, a: (f64, f64), b: (f64, f64)) {
    start(state);
    answer(state, "New boundary");
    answer(state, "Rectangular");
    point(state, a.0, a.1);
    point(state, b.0, b.1);
}

#[test]
fn a_rectangle_is_kept_in_the_pictures_pixels_in_one_undo_step() {
    let (mut state, _dir) = drawing("0");
    rectangle(&mut state, (2.0, 1.0), (6.0, 5.0));
    let image = picture(&state);
    assert!(image.clipping);
    let clip = image.clip.expect("a clip");
    assert!(!clip.inside, "outside mode is the default");
    assert_eq!(
        clip.boundary,
        ImageClipBoundary::Rectangle {
            first: Point::new(2.0, 1.0),
            second: Point::new(6.0, 5.0),
        }
    );
    assert_eq!(state.session().document().validate(), Ok(()));
    state.undo();
    assert!(picture(&state).clip.is_none(), "the clip is one step");
    state.redo();
    assert!(picture(&state).clipping);
}

#[test]
fn a_rectangle_over_a_picture_turned_a_quarter_is_still_a_rectangle() {
    let (mut state, _dir) = drawing("90");
    // Turned 90 degrees the picture covers x from -8 to 0 and y from 0 to 10.
    rectangle(&mut state, (-6.0, 2.0), (-2.0, 8.0));
    let clip = picture(&state).clip.expect("a clip");
    assert!(matches!(clip.boundary, ImageClipBoundary::Rectangle { .. }));
}

#[test]
fn a_rectangle_over_a_picture_turned_askew_becomes_a_polygon() {
    let (mut state, _dir) = drawing("30");
    rectangle(&mut state, (1.0, 1.0), (5.0, 5.0));
    let image = picture(&state);
    let ImageClipBoundary::Polygon(points) = image.clip.clone().expect("a clip").boundary else {
        panic!("a polygon was expected")
    };
    assert_eq!(points.len(), 4);
    // The picked corner lands on the picked world point.
    let back = image.world_from_pixel(points[0]);
    assert!((back.x - 1.0).abs() < 1e-9 && (back.y - 1.0).abs() < 1e-9);
}

#[test]
fn a_polygon_closes_on_enter() {
    let (mut state, _dir) = drawing("0");
    start(&mut state);
    answer(&mut state, "New boundary");
    answer(&mut state, "Polygonal");
    for (x, y) in [(1.0, 1.0), (9.0, 1.0), (5.0, 7.0)] {
        point(&mut state, x, y);
    }
    state.answer_enter();
    state.settle_command();
    let clip = picture(&state).clip.expect("a clip");
    assert_eq!(
        clip.boundary,
        ImageClipBoundary::Polygon(vec![
            Point::new(1.0, 1.0),
            Point::new(9.0, 1.0),
            Point::new(5.0, 7.0),
        ])
    );
}

#[test]
fn a_boundary_that_crosses_itself_is_refused() {
    let (mut state, _dir) = drawing("0");
    start(&mut state);
    answer(&mut state, "New boundary");
    answer(&mut state, "Polygonal");
    for (x, y) in [(1.0, 1.0), (9.0, 7.0), (9.0, 1.0), (1.0, 7.0)] {
        point(&mut state, x, y);
    }
    state.answer_enter();
    state.settle_command();
    assert!(picture(&state).clip.is_none());
}

#[test]
fn invert_clip_hides_the_inside_instead() {
    let (mut state, _dir) = drawing("0");
    start(&mut state);
    answer(&mut state, "New boundary");
    answer(&mut state, "Invert clip");
    answer(&mut state, "Rectangular");
    point(&mut state, 2.0, 1.0);
    point(&mut state, 6.0, 5.0);
    let image = picture(&state);
    assert!(image.clip.as_ref().expect("a clip").inside);
    assert!(!image.contains(Point::new(4.0, 3.0)));
    assert!(image.contains(Point::new(8.0, 6.0)));
}

#[test]
fn off_and_on_keep_the_boundary_and_delete_removes_it() {
    let (mut state, _dir) = drawing("0");
    start(&mut state);
    answer(&mut state, "OFF");
    assert!(picture(&state).clip.is_none(), "nothing to turn off yet");

    rectangle(&mut state, (2.0, 1.0), (6.0, 5.0));
    start(&mut state);
    answer(&mut state, "OFF");
    let image = picture(&state);
    assert!(!image.clipping && image.clip.is_some());
    assert!(
        image.contains(Point::new(9.0, 7.0)),
        "the whole picture shows"
    );

    start(&mut state);
    answer(&mut state, "ON");
    assert!(picture(&state).clipping);

    start(&mut state);
    answer(&mut state, "Delete");
    let image = picture(&state);
    assert!(!image.clipping && image.clip.is_none());
    assert_eq!(state.session().document().validate(), Ok(()));
}

#[test]
fn answering_no_to_deleting_the_old_boundary_keeps_it() {
    let (mut state, _dir) = drawing("0");
    rectangle(&mut state, (2.0, 1.0), (6.0, 5.0));
    let before = picture(&state);
    start(&mut state);
    answer(&mut state, "New boundary");
    answer(&mut state, "No");
    assert_eq!(picture(&state), before);
    assert!(!state.is_running("IMAGECLIP"));
}

#[test]
fn a_new_boundary_replaces_the_old_one_and_its_mode() {
    let (mut state, _dir) = drawing("0");
    start(&mut state);
    answer(&mut state, "New boundary");
    answer(&mut state, "Invert clip");
    answer(&mut state, "Rectangular");
    point(&mut state, 2.0, 1.0);
    point(&mut state, 6.0, 5.0);
    start(&mut state);
    answer(&mut state, "New boundary");
    answer(&mut state, "Yes");
    answer(&mut state, "Rectangular");
    point(&mut state, 0.0, 0.0);
    point(&mut state, 3.0, 3.0);
    let ImageClip { boundary, inside } = picture(&state).clip.expect("a clip");
    assert!(!inside, "a new boundary starts in outside mode");
    assert_eq!(
        boundary,
        ImageClipBoundary::Rectangle {
            first: Point::new(0.0, 0.0),
            second: Point::new(3.0, 3.0),
        }
    );
}
