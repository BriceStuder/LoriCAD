use std::time::Duration;

use opendraft_core::{ops_key, Entity, PixelOp, RasterImageDefId};

use super::*;
use crate::state::AppState;

/// A 200 x 120 picture holding a thick rectangle outline from (40, 30) to
/// (160, 90), rows from the top.
fn rectangle(dir: &Path) -> String {
    let path = dir.join("frame.png");
    let mut page = image::RgbaImage::from_pixel(200, 120, image::Rgba([255, 255, 255, 255]));
    let black = image::Rgba([0, 0, 0, 255]);
    for x in 40..=160u32 {
        for t in 0..3 {
            page.put_pixel(x, 30 + t, black);
            page.put_pixel(x, 88 + t, black);
        }
    }
    for y in 30..=90u32 {
        for t in 0..3 {
            page.put_pixel(40 + t, y, black);
            page.put_pixel(158 + t, y, black);
        }
    }
    page.save(&path).unwrap();
    path.to_string_lossy().replace('\\', "/")
}

#[test]
fn the_corners_of_a_picture_are_found_in_its_own_pixels_up_from_the_bottom() {
    let dir = tempfile::tempdir().unwrap();
    let file = rectangle(dir.path());
    let found = find(Path::new(&file), &[]).unwrap();
    assert_eq!(found.len(), 4, "{found:?}");
    // Stroke centres: x 41 and 159, rows 31 and 89; up from the bottom of 120.
    for (x, y) in [(41.5, 88.5), (159.5, 88.5), (159.5, 30.5), (41.5, 30.5)] {
        assert!(
            found
                .iter()
                .any(|p| (p.x - x).abs() < 2.5 && (p.y - y).abs() < 2.5),
            "({x}, {y}) in {found:?}"
        );
    }
}

#[test]
fn a_picture_is_looked_at_once_for_each_list_of_steps_and_the_drawing_gets_the_points() {
    let dir = tempfile::tempdir().unwrap();
    let file = rectangle(dir.path());
    let mut state = AppState::new();
    state.start_command("-IMAGE", crate::image_cmd::image_attach_line);
    state.settle_command();
    for answer in [file.as_str(), "0,0", "1", "0"] {
        state.cmd_submit(answer);
        state.settle_command();
    }
    let ctx = egui::Context::default();
    let mut finder = FeatureFinder::default();
    let id = RasterImageDefId(1);
    for _ in 0..200 {
        finder.feed(&ctx, &mut state.docs, 0);
        if state.session().document().raster_features().has(id, 0) {
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    let points = state.session().document().raster_features().get(id, 0);
    assert_eq!(points.expect("points were found").len(), 4);
    assert_eq!(finder.asked.len(), 1);
    finder.feed(&ctx, &mut state.docs, 0);
    assert_eq!(finder.asked.len(), 1, "not asked again");

    // Cleaned another way, it is another picture.
    state.select_all();
    state.start_command("IMAGECLEAN", |ed| {
        crate::image_clean_cmd::image_clean(ed, Some(crate::image_clean_cmd::Step::Invert))
    });
    state.settle_command();
    finder.feed(&ctx, &mut state.docs, 0);
    let steps = ops_key(&[PixelOp::Invert]);
    assert!(
        finder.asked.contains(&(state.docs[0].uid, id, steps)),
        "{:?}",
        finder.asked
    );
    let image = state
        .session()
        .document()
        .objects()
        .iter()
        .find_map(|o| matches!(o.entity, Entity::Image(_)).then(|| o.id));
    assert!(image.is_some());
}
