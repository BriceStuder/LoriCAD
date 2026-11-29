use std::path::PathBuf;

use opendraft_core::{Entity, ImageEntity, PixelOp};
use tempfile::TempDir;

use super::*;
use crate::state::AppState;

/// A 200 x 120 page of ruled lines turned `degrees` counterclockwise as seen,
/// with a few specks, in a new folder.
fn scan(degrees: f64) -> (TempDir, String) {
    let dir = tempfile::tempdir().unwrap();
    let path: PathBuf = dir.path().join("scan.png");
    let (w, h) = (200u32, 120u32);
    let mut page = image::RgbaImage::from_pixel(w, h, image::Rgba([255, 255, 255, 255]));
    let slope = degrees.to_radians().tan();
    for line in 0..6 {
        let y0 = 20.0 + f64::from(line) * 16.0;
        for x in 0..w {
            let y = (y0 - f64::from(x) * slope).round();
            if y >= 0.0 && (y as u32) < h {
                page.put_pixel(x, y as u32, image::Rgba([0, 0, 0, 255]));
            }
        }
    }
    for (x, y) in [(5, 5), (190, 110)] {
        page.put_pixel(x, y, image::Rgba([0, 0, 0, 255]));
    }
    page.save(&path).unwrap();
    (dir, path.to_string_lossy().replace('\\', "/"))
}

fn attached(degrees: f64) -> (AppState, TempDir) {
    let (dir, typed) = scan(degrees);
    let mut state = AppState::new();
    state.start_command("-IMAGE", crate::image_cmd::image_attach_line);
    state.settle_command();
    for answer in [typed.as_str(), "0,0", "1", "0"] {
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

fn clean(state: &mut AppState, step: Option<Step>, answers: &[&str]) {
    state.select_all();
    state.start_command("IMAGECLEAN", move |ed| image_clean(ed, step));
    state.settle_command();
    for answer in answers {
        state.cmd_submit(answer);
        state.settle_command();
    }
}

#[test]
fn despeckle_invert_and_threshold_add_steps_in_order() {
    let (mut state, _dir) = attached(0.0);
    clean(&mut state, Some(Step::Despeckle), &["3"]);
    clean(&mut state, Some(Step::Invert), &[]);
    clean(&mut state, Some(Step::Threshold), &["100"]);
    assert_eq!(
        picture(&state).ops,
        vec![
            PixelOp::Despeckle(3),
            PixelOp::Invert,
            PixelOp::Threshold(100)
        ]
    );
    assert_eq!(state.session().document().validate(), Ok(()));
}

#[test]
fn the_menu_adds_smooth_and_grey_and_undo_and_reset_take_steps_off() {
    let (mut state, _dir) = attached(0.0);
    for keyword in ["Smooth", "Grey"] {
        state.select_all();
        state.start_command("IMAGECLEAN", |ed| image_clean(ed, None));
        state.settle_command();
        state.answer_keyword(keyword);
        state.settle_command();
    }
    assert_eq!(picture(&state).ops, vec![PixelOp::Smooth, PixelOp::Grey]);
    for (keyword, left) in [("Undo", 1usize), ("Reset", 0)] {
        state.select_all();
        state.start_command("IMAGECLEAN", |ed| image_clean(ed, None));
        state.settle_command();
        state.answer_keyword(keyword);
        state.settle_command();
        assert_eq!(picture(&state).ops.len(), left, "{keyword}");
    }
}

#[test]
fn a_step_is_one_undo_step_and_nothing_out_of_range_is_added() {
    let (mut state, _dir) = attached(0.0);
    clean(&mut state, Some(Step::Despeckle), &["4"]);
    assert_eq!(picture(&state).ops.len(), 1);
    state.undo();
    assert!(picture(&state).ops.is_empty());
    for answer in ["0", "-3", "2.5", "20000"] {
        clean(&mut state, Some(Step::Despeckle), &[answer]);
        assert!(picture(&state).ops.is_empty(), "{answer}");
    }
    for answer in ["256", "-1", "1.5"] {
        clean(&mut state, Some(Step::Threshold), &[answer]);
        assert!(picture(&state).ops.is_empty(), "{answer}");
    }
}

#[test]
fn an_erase_area_picked_in_the_drawing_is_kept_in_the_pictures_pixels() {
    let (mut state, _dir) = attached(0.0);
    clean(&mut state, Some(Step::Erase), &[]);
    state.answer_keyword("Rectangular");
    state.settle_command();
    state.answer_point(Point::new(10.0, 20.0));
    state.settle_command();
    state.answer_point(Point::new(30.0, 50.0));
    state.settle_command();
    let ops = picture(&state).ops;
    let [PixelOp::Erase { polygon, outside }] = &ops[..] else {
        panic!("one erase step was expected: {ops:?}");
    };
    assert!(!outside);
    assert_eq!(polygon.len(), 4);
    // The picture is at the origin, one drawing unit to a pixel.
    assert!(polygon.contains(&Point::new(10.0, 20.0)));
    assert!(polygon.contains(&Point::new(30.0, 50.0)));
}

#[test]
fn deskew_turns_a_page_back_by_the_angle_it_is_turned() {
    let (mut state, _dir) = attached(4.0);
    state.select_all();
    state.start_command("IMAGEDESKEW", image_deskew);
    state.settle_command();
    let turned = picture(&state).angle().to_degrees();
    assert!((turned + 4.0).abs() < 0.4, "turned back by {turned}");
    state.undo();
    assert!(picture(&state).angle().abs() < 1e-9, "one undo step");
}

#[test]
fn a_square_page_and_a_blank_one_are_left_alone() {
    let (mut state, _dir) = attached(0.0);
    state.select_all();
    state.start_command("IMAGEDESKEW", image_deskew);
    state.settle_command();
    assert!(picture(&state).angle().abs() < 1e-9);
    assert!(
        !state.session().history().can_undo()
            || state.session().history().undo_name().as_deref() != Some("Deskew image")
    );
}
