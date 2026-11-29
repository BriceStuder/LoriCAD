use std::path::PathBuf;

use opendraft_core::{Entity, LayerId, Point};
use tempfile::TempDir;

use super::*;

/// A PNG of `width` by `height` in a new folder, and its path as typed.
fn picture(width: u32, height: u32) -> (TempDir, String) {
    let dir = tempfile::tempdir().unwrap();
    let path: PathBuf = dir.path().join("plan.png");
    image::RgbaImage::from_pixel(width, height, image::Rgba([10, 20, 30, 255]))
        .save(&path)
        .unwrap();
    let typed = path.to_string_lossy().replace('\\', "/");
    (dir, typed)
}

/// Runs IMAGEATTACH with these answers in order.
fn attach(state: &mut AppState, answers: &[&str]) {
    state.start_command("IMAGEATTACH", image_attach);
    state.settle_command();
    for answer in answers {
        state.cmd_submit(answer);
        state.settle_command();
    }
}

fn images(state: &AppState) -> Vec<ImageEntity> {
    state
        .session()
        .document()
        .objects()
        .iter()
        .filter_map(|o| match &o.entity {
            Entity::Image(i) => Some((**i).clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_picture_is_attached_at_the_point_scale_and_rotation_given() {
    let (_dir, path) = picture(4, 3);
    let mut state = AppState::new();
    attach(&mut state, &[&path, "10,5", "2", "0"]);
    let doc = state.session().document();
    let placed = images(&state);
    assert_eq!(placed.len(), 1);
    let image = &placed[0];
    assert_eq!(image.insertion, Point::new(10.0, 5.0));
    assert_eq!(image.size_px, (4, 3));
    // No resolution in the file: a pixel is a unit, so scale 2 is 8 by 6.
    assert!((image.width_units() - 8.0).abs() < 1e-9);
    assert!((image.height_units() - 6.0).abs() < 1e-9);
    assert_eq!(doc.raster_defs().len(), 1);
    let def = &doc.raster_defs()[0];
    assert_eq!(def.name, "plan");
    assert_eq!((def.size_px, def.loaded), ((4, 3), true));
    assert_eq!(doc.objects()[0].attrs.layer, LayerId::DEFAULT);
    assert_eq!(doc.validate(), Ok(()));
}

#[test]
fn the_rotation_turns_the_picture() {
    let (_dir, path) = picture(4, 3);
    let mut state = AppState::new();
    attach(&mut state, &[&path, "0,0", "1", "90"]);
    let image = &images(&state)[0];
    assert!(image.u.x.abs() < 1e-9 && (image.u.y - 1.0).abs() < 1e-9);
    assert!((image.v.x + 1.0).abs() < 1e-9 && image.v.y.abs() < 1e-9);
}

#[test]
fn attaching_is_one_undo_step_that_takes_the_definition_with_it() {
    let (_dir, path) = picture(4, 3);
    let mut state = AppState::new();
    attach(&mut state, &[&path, "0,0", "1", "0"]);
    assert_eq!(images(&state).len(), 1);
    state.undo();
    let doc = state.session().document();
    assert!(doc.objects().is_empty() && doc.raster_defs().is_empty());
    state.redo();
    let doc = state.session().document();
    assert_eq!((doc.objects().len(), doc.raster_defs().len()), (1, 1));
}

#[test]
fn the_same_file_twice_shares_one_definition() {
    let (_dir, path) = picture(4, 3);
    let mut state = AppState::new();
    attach(&mut state, &[&path, "0,0", "1", "0"]);
    attach(&mut state, &[&path, "20,0", "1", "0"]);
    assert_eq!(images(&state).len(), 2);
    assert_eq!(state.session().document().raster_defs().len(), 1);
    assert_eq!(state.session().document().validate(), Ok(()));
}

#[test]
fn a_file_that_is_missing_or_not_a_picture_attaches_nothing() {
    let mut state = AppState::new();
    let folder = tempfile::tempdir().unwrap();
    let missing = folder.path().join("no-such-folder").join("plan.png");
    attach(&mut state, &[&missing.to_string_lossy().replace('\\', "/")]);
    assert!(state.session().document().objects().is_empty());
    let dir = tempfile::tempdir().unwrap();
    let text = dir.path().join("notes.png");
    std::fs::write(&text, "this is not a picture").unwrap();
    attach(&mut state, &[&text.to_string_lossy().replace('\\', "/")]);
    let doc = state.session().document();
    assert!(doc.objects().is_empty() && doc.raster_defs().is_empty());
}

#[test]
fn a_scale_of_zero_or_less_attaches_nothing() {
    let (_dir, path) = picture(4, 3);
    let mut state = AppState::new();
    for scale in ["0", "-2"] {
        attach(&mut state, &[&path, "0,0", scale]);
        let doc = state.session().document();
        assert!(doc.objects().is_empty() && doc.raster_defs().is_empty());
    }
}

#[test]
fn the_vectors_of_a_pixel_follow_the_rotation() {
    let (u, v) = placement((0.5, 2.0), 2.0, std::f64::consts::FRAC_PI_2);
    assert!(u.x.abs() < 1e-12 && (u.y - 1.0).abs() < 1e-12);
    assert!((v.x + 4.0).abs() < 1e-12 && v.y.abs() < 1e-12);
}
