//! ROTATE and a grip's Rotate mode turn a layout viewport with its view:
//! plain, slanted (it then gets an outline), clipped, locked and copied
//! (`viewport_frames::record_turn`).

use loricad_core::{EntityId, LayoutId, Point, Viewport, ViewportId};

use crate::scale_rotate::rotate_objects;
use crate::state::AppState;
use crate::viewport_follow_tests::{
    clipped_by, close, entity, p, replace_first, round, seen, square, viewports,
};

// SCALE's, here as `main.rs` is at its size limit.
#[path = "viewport_scaled_tests.rs"]
mod scaled;

fn turn(state: &mut AppState, picked: EntityId, answers: &[&str]) {
    state.click_select(Some(picked), false);
    state.start_command("Rotate", rotate_objects);
    state.settle_command();
    for answer in answers {
        state.cmd_submit(answer);
        state.settle_command();
    }
}

/// Where `before` showed the mark, turned by `degrees` about the sheet's
/// (20, 30).
fn turned(before: &Viewport, degrees: f64) -> Point {
    seen(before).rotated(p(20.0, 30.0), degrees.to_radians())
}

/// A layout entered, with its one plain viewport.
pub(crate) fn plain() -> (AppState, LayoutId, ViewportId) {
    let (mut state, layout, id, outline) = clipped_by(square);
    let clipped = viewports(&state, layout)[0].clone();
    replace_first(
        &mut state,
        layout,
        Viewport {
            clip: None,
            ..clipped
        },
    );
    state.perform(loricad_commands::RemoveEntities::new(vec![outline]));
    (state, layout, id)
}

#[test]
fn a_quarter_turn_keeps_a_plain_window_plain() {
    let (mut state, layout, id) = plain();
    let before = viewports(&state, layout)[0].clone();
    turn(&mut state, id, &["20,30", "90"]);
    let after = viewports(&state, layout)[0].clone();
    assert_eq!(after.clip, None);
    assert!((after.width - before.height).abs() < 1e-9);
    assert!((after.height - before.width).abs() < 1e-9);
    assert_eq!(after.scale, before.scale);
    assert!(close(seen(&after), turned(&before, 90.0)));
    let objects = state.session().document().objects_of_layout(layout);
    assert_eq!(objects.len(), 1, "no outline is added");
    state.undo();
    assert_eq!(viewports(&state, layout)[0], before);
}

#[test]
fn a_slanted_window_gets_an_outline_and_loses_it_when_level_again() {
    let (mut state, layout, id) = plain();
    let layer = state.new_layer();
    state.click_select(Some(id), false);
    state.set_attrs(&crate::layers::AttrEdit::Layer(layer), None);
    let before = viewports(&state, layout)[0].clone();
    turn(&mut state, id, &["20,30", "30"]);
    let after = viewports(&state, layout)[0].clone();
    let outline = after.clip.expect("an outline");
    let border = before.border().unwrap();
    let angle = 30.0_f64.to_radians();
    assert_eq!(
        entity(&state, outline),
        border.rotated(p(20.0, 30.0), angle)
    );
    let document = state.session().document();
    assert_eq!(document.object(outline).unwrap().attrs.layer, layer);
    assert!(close(seen(&after), turned(&before, 30.0)));
    // One undo step takes the outline away too.
    state.undo();
    assert_eq!(viewports(&state, layout)[0], before);
    assert!(state.session().document().get(outline).is_none());
    state.redo();
    turn(&mut state, outline, &["20,30", "-30"]);
    let level = viewports(&state, layout)[0].clone();
    assert_eq!((level.clip, level.twist), (None, 0.0));
    assert!((level.width - before.width).abs() < 1e-6);
    assert!((level.height - before.height).abs() < 1e-6);
    assert!(close(seen(&level), seen(&before)));
    assert!(state.session().document().get(outline).is_none());
}

#[test]
fn a_clipped_locked_window_turns_with_its_view_and_outline() {
    let (mut state, layout, _, outline) = clipped_by(round);
    let locked = Viewport {
        locked: true,
        ..viewports(&state, layout)[0].clone()
    };
    replace_first(&mut state, layout, locked.clone());
    let circle = entity(&state, outline);
    turn(&mut state, outline, &["20,30", "40"]);
    let after = viewports(&state, layout)[0].clone();
    assert_eq!((after.clip, after.locked), (Some(outline), true));
    assert!(close(seen(&after), turned(&locked, 40.0)));
    let about = p(20.0, 30.0);
    assert_eq!(
        entity(&state, outline),
        circle.rotated(about, 40.0_f64.to_radians())
    );
    state.undo();
    assert_eq!(viewports(&state, layout)[0], locked);
}

#[test]
fn a_turned_copy_has_its_own_outline_and_leaves_the_original() {
    for clipped in [true, false] {
        let (mut state, layout, picked) = if clipped {
            let (state, layout, _, outline) = clipped_by(round);
            (state, layout, outline)
        } else {
            plain()
        };
        let before = viewports(&state, layout)[0].clone();
        turn(&mut state, picked, &["20,30", "c", "30"]);
        let both = viewports(&state, layout);
        assert_eq!(both.len(), 2);
        assert_eq!(both[0], before);
        assert!(both[1].clip.is_some() && both[1].clip != before.clip);
        assert!(close(seen(&both[1]), turned(&before, 30.0)));
        state.undo();
        assert_eq!(viewports(&state, layout), [before]);
    }
}

#[test]
fn a_grip_s_rotate_mode_turns_the_view_and_leaves_the_window_picked() {
    let (mut state, layout, id) = plain();
    let before = viewports(&state, layout)[0].clone();
    state.click_select(Some(id), false);
    state.start_grip_edit(vec![loricad_canvas::GripHit { id, index: 0 }]);
    state.settle_command();
    // Enter twice: from Stretch to Move to Rotate, about the grip.
    for answer in ["", "", "30"] {
        state.cmd_submit(answer);
        state.settle_command();
    }
    let after = viewports(&state, layout)[0].clone();
    let corner = before.corners()[0];
    let expected = seen(&before).rotated(corner, 30.0_f64.to_radians());
    assert!(close(seen(&after), expected));
    let outline = after.clip.expect("an outline");
    let selected: Vec<EntityId> = state.selection().iter().copied().collect();
    assert_eq!(selected, [outline], "it is picked by its outline now");
}

#[test]
fn a_slanted_window_survives_a_dxf_round_trip() {
    let (mut state, layout, id) = plain();
    turn(&mut state, id, &["20,30", "30"]);
    let before = viewports(&state, layout)[0].clone();
    let name = format!("loricad-vpturn-{}.dxf", std::process::id());
    let path = std::env::temp_dir().join(name);
    loricad_files::save(&path, state.session().document()).unwrap();
    let loaded = loricad_files::load(&path);
    let _ = std::fs::remove_file(&path);
    let loaded = loaded.unwrap().document;
    let (sheet, _, back) = loaded.all_viewports().next().unwrap();
    assert!(loaded.viewport_outline(sheet, back).is_some());
    assert!((back.twist - before.twist).abs() < 1e-9);
    assert!(close(seen(back), seen(&before)));
}
