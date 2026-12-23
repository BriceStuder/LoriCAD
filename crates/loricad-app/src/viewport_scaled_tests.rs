//! SCALE, a grip's Scale mode and the automation's scale step scale a layout
//! viewport's view with its window: plain, clipped, locked and copied
//! (`viewport_frames::record_scale`). MIRROR only reshapes the window.

use loricad_core::{Entity, EntityId, Point, Viewport};

use crate::scale_rotate::scale_objects;
use crate::state::AppState;
use crate::viewport_follow_tests::{
    clipped_by, close, entity, p, replace_first, round, seen, viewports,
};
use crate::viewport_turn_tests::plain;

fn answer(state: &mut AppState, answers: &[&str]) {
    for answer in answers {
        state.cmd_submit(answer);
        state.settle_command();
    }
}

fn scale(state: &mut AppState, picked: EntityId, answers: &[&str]) {
    state.click_select(Some(picked), false);
    state.start_command("Scale", scale_objects);
    state.settle_command();
    answer(state, answers);
}

fn scale_by_grip(state: &mut AppState, picked: EntityId, answers: &[&str]) {
    state.click_select(Some(picked), false);
    let hit = loricad_canvas::GripHit {
        id: picked,
        index: 0,
    };
    state.start_grip_edit(vec![hit]);
    state.settle_command();
    // Enter three times: from Stretch to Move to Rotate to Scale.
    answer(state, &["", "", ""]);
    answer(state, answers);
}

/// `after` is `before` made `factor` times as large about `base`, showing
/// the same thing.
fn check(before: &Viewport, after: &Viewport, base: Point, factor: f64) {
    assert!((after.scale - before.scale * factor).abs() < 1e-9);
    assert!((after.width - before.width * factor).abs() < 1e-6);
    assert!((after.height - before.height * factor).abs() < 1e-6);
    assert!(close(after.center, before.center.scaled(base, factor)));
    assert!(close(seen(after), seen(before).scaled(base, factor)));
}

#[test]
fn scale_makes_a_plain_window_and_its_view_larger_in_one_step() {
    let base = p(20.0, 30.0);
    // A factor, and a reference length with a new one.
    for (answers, factor) in [
        (&["20,30", "1.5"][..], 1.5),
        (&["20,30", "r", "4", "2"][..], 0.5),
    ] {
        let (mut state, layout, id) = plain();
        let before = viewports(&state, layout)[0].clone();
        scale(&mut state, id, answers);
        check(&before, &viewports(&state, layout)[0], base, factor);
        let objects = state.session().document().objects_of_layout(layout);
        assert_eq!(objects.len(), 1);
        state.undo();
        assert_eq!(viewports(&state, layout)[0], before);
    }
}

#[test]
fn a_clipped_locked_window_scales_with_its_view_and_outline() {
    let (mut state, layout, _, outline) = clipped_by(round);
    let locked = Viewport {
        locked: true,
        ..viewports(&state, layout)[0].clone()
    };
    replace_first(&mut state, layout, locked.clone());
    let circle = entity(&state, outline);
    let base = p(20.0, 30.0);
    scale(&mut state, outline, &["20,30", "2"]);
    let after = viewports(&state, layout)[0].clone();
    assert_eq!((after.clip, after.locked), (Some(outline), true));
    check(&locked, &after, base, 2.0);
    assert_eq!(entity(&state, outline), circle.scaled(base, 2.0));
    state.undo();
    assert_eq!(viewports(&state, layout)[0], locked);
    assert_eq!(entity(&state, outline), circle);
}

#[test]
fn a_scaled_copy_has_its_own_outline_and_leaves_the_original() {
    for clipped in [true, false] {
        for by_grip in [true, false] {
            let (mut state, layout, picked) = if clipped {
                let (state, layout, _, outline) = clipped_by(round);
                (state, layout, outline)
            } else {
                plain()
            };
            let before = viewports(&state, layout)[0].clone();
            if by_grip {
                let answers = ["b", "20,30", "c", "2", "x"];
                scale_by_grip(&mut state, picked, &answers);
            } else {
                scale(&mut state, picked, &["20,30", "c", "2"]);
            }
            assert!(!state.command_running());
            let both = viewports(&state, layout);
            assert_eq!(both.len(), 2, "clipped {clipped}, grip {by_grip}");
            assert_eq!(both[0], before);
            assert_eq!(both[1].clip.is_some(), clipped);
            if clipped {
                assert_ne!(both[1].clip, before.clip);
            }
            check(&before, &both[1], p(20.0, 30.0), 2.0);
            state.undo();
            assert_eq!(viewports(&state, layout), [before]);
        }
    }
}

#[test]
fn a_grip_s_scale_mode_scales_the_view() {
    let (mut state, layout, id) = plain();
    let before = viewports(&state, layout)[0].clone();
    scale_by_grip(&mut state, id, &["2"]);
    let corner = before.corners()[0];
    check(&before, &viewports(&state, layout)[0], corner, 2.0);

    let (mut state, layout, _, outline) = clipped_by(round);
    let before = viewports(&state, layout)[0].clone();
    scale_by_grip(&mut state, outline, &["b", "20,30", "0.5"]);
    let after = viewports(&state, layout)[0].clone();
    check(&before, &after, p(20.0, 30.0), 0.5);
}

#[test]
fn mirror_leaves_the_view_s_scale() {
    let (state, layout, id) = plain();
    let before = viewports(&state, layout)[0].clone();
    let mirrored = entity(&state, id).mirrored(p(0.0, 0.0), p(0.0, 1.0));
    let Entity::Viewport(mirrored) = mirrored else {
        panic!("a viewport");
    };
    assert_eq!(mirrored.scale, before.scale);
}

#[test]
fn a_scaled_window_survives_a_dxf_round_trip() {
    let (mut state, layout, _, outline) = clipped_by(round);
    scale(&mut state, outline, &["20,30", "1.5"]);
    let before = viewports(&state, layout)[0].clone();
    let name = format!("loricad-vpscaled-{}.dxf", std::process::id());
    let path = std::env::temp_dir().join(name);
    loricad_files::save(&path, state.session().document()).unwrap();
    let loaded = loricad_files::load(&path);
    let _ = std::fs::remove_file(&path);
    let loaded = loaded.unwrap().document;
    let (sheet, _, back) = loaded.all_viewports().next().unwrap();
    assert!(loaded.viewport_outline(sheet, back).is_some());
    assert!((back.scale - before.scale).abs() < 1e-9);
    assert!(close(seen(back), seen(&before)));
    // The file keeps the box of the circle flattened to 0.01 mm.
    assert!((back.width - before.width).abs() < 0.05);
    assert!((back.height - before.height).abs() < 0.05);
}
