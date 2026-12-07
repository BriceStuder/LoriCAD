//! Moving, copying, stretching and erasing viewports picked on a sheet,
//! driven as the app drives them (`viewport_edit.rs`, `viewport_grips.rs`).

use loricad_canvas::{Region, RegionSelect, Space, ViewportGrip};
use loricad_core::{Entity, LayoutId, Point, Viewport, ViewportId};

use crate::modify::{copy_objects, move_objects};
use crate::state::AppState;
use crate::stretch::stretch_objects;

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

/// A drawing with a line in model space and a layout entered, its one
/// viewport framing the line.
fn sheet() -> (AppState, LayoutId, ViewportId) {
    let mut state = AppState::new();
    state.add_entity(Entity::Line {
        start: p(0.0, 0.0),
        end: p(10000.0, 5000.0),
    });
    state.new_layout();
    let Space::Paper(layout) = state.space() else {
        panic!("a new layout is entered");
    };
    let id = viewports(&state, layout)[0].id;
    (state, layout, id)
}

fn viewports(state: &AppState, layout: LayoutId) -> Vec<Viewport> {
    let document = state.session().document();
    document.layout(layout).unwrap().viewports.clone()
}

fn pick(state: &mut AppState, id: ViewportId) {
    state.docs[state.active].view.pick_viewport(id);
}

fn close(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() < 1e-6 && (a.y - b.y).abs() < 1e-6
}

/// Run a command to its first prompt, then answer points in turn.
fn run(
    state: &mut AppState,
    command: fn(&mut loricad_commands::Editor) -> Result<(), loricad_commands::Cancelled>,
    points: &[Point],
) {
    state.start_command("Edit", command);
    state.settle_command();
    for at in points {
        state.answer_point(*at);
        state.settle_command();
    }
}

#[test]
fn move_takes_a_picked_viewport_and_its_view_along_in_one_undo_step() {
    let (mut state, layout, id) = sheet();
    let before = viewports(&state, layout)[0].clone();
    pick(&mut state, id);
    run(&mut state, move_objects, &[p(0.0, 0.0), p(20.0, -5.0)]);
    let after = viewports(&state, layout)[0].clone();
    assert!(close(after.center, before.center.translated(20.0, -5.0)));
    let model = p(2500.0, 1000.0);
    let seen = before.model_to_paper(model).translated(20.0, -5.0);
    assert!(
        close(after.model_to_paper(model), seen),
        "the drawing follows"
    );
    state.undo();
    assert_eq!(viewports(&state, layout)[0], before);
    state.redo();
    assert_eq!(viewports(&state, layout)[0], after);
}

#[test]
fn move_takes_the_selected_objects_on_the_sheet_with_the_viewport() {
    let (mut state, layout, id) = sheet();
    state.add_entity(Entity::Line {
        start: p(1.0, 1.0),
        end: p(2.0, 2.0),
    });
    let frame = state.session().document().objects_of_layout(layout)[0];
    state.docs[state.active].selection.insert(frame);
    pick(&mut state, id);
    let before = viewports(&state, layout)[0].center;
    run(&mut state, move_objects, &[p(0.0, 0.0), p(5.0, 0.0)]);
    assert!(close(
        viewports(&state, layout)[0].center,
        before.translated(5.0, 0.0)
    ));
    let moved = state.session().document().get(frame).cloned();
    assert_eq!(
        moved,
        Some(Entity::Line {
            start: p(6.0, 1.0),
            end: p(7.0, 2.0)
        })
    );
    state.undo();
    assert!(close(viewports(&state, layout)[0].center, before));
}

#[test]
fn a_viewport_picked_at_select_objects_counts_and_enter_with_nothing_asks_again() {
    let (mut state, layout, id) = sheet();
    let before = viewports(&state, layout)[0].center;
    state.start_command("Move", move_objects);
    state.settle_command();
    state.answer_enter();
    state.settle_command();
    assert!(state.command_running(), "nothing picked: still asking");
    pick(&mut state, id);
    state.answer_enter();
    state.settle_command();
    state.answer_point(p(0.0, 0.0));
    state.settle_command();
    state.answer_point(p(0.0, 10.0));
    state.settle_command();
    assert!(close(
        viewports(&state, layout)[0].center,
        before.translated(0.0, 10.0)
    ));
}

#[test]
fn copy_makes_viewports_with_the_same_view_scale_and_lock() {
    let (mut state, layout, id) = sheet();
    pick(&mut state, id);
    state.toggle_viewport_lock();
    run(
        &mut state,
        copy_objects,
        &[p(0.0, 0.0), p(0.0, 100.0), p(0.0, 200.0)],
    );
    state.answer_enter();
    state.settle_command();
    let all = viewports(&state, layout);
    assert_eq!(all.len(), 3);
    let (original, copy) = (&all[0], &all[1]);
    assert_ne!(copy.id, original.id);
    assert_ne!(all[2].id, copy.id);
    assert!(copy.locked);
    assert_eq!(
        Viewport {
            id: original.id,
            ..copy.clone()
        },
        original.moved_by(0.0, 100.0)
    );
    state.undo();
    assert_eq!(viewports(&state, layout).len(), 2, "each copy is a step");
}

#[test]
fn erase_takes_the_picked_viewports_and_the_selected_objects() {
    let (mut state, layout, id) = sheet();
    state.add_entity(Entity::Line {
        start: p(1.0, 1.0),
        end: p(2.0, 2.0),
    });
    let frame = state.session().document().objects_of_layout(layout)[0];
    state.docs[state.active].selection.insert(frame);
    pick(&mut state, id);
    (crate::erase::command().run)(&mut state);
    state.settle_command();
    assert!(viewports(&state, layout).is_empty());
    assert!(state.session().document().get(frame).is_none());
    assert!(state.docs[state.active]
        .view
        .selected_viewports()
        .is_empty());
    state.undo();
    assert_eq!(viewports(&state, layout).len(), 1);
    assert!(state.session().document().get(frame).is_some());
}

#[test]
fn stretch_moves_the_caught_side_and_the_drawing_stays_on_the_sheet() {
    let (mut state, layout, _) = sheet();
    let before = viewports(&state, layout)[0].clone();
    let [_, low_right, high_right, _] = before.corners();
    // A crossing round the right side only.
    let (a, b) = (
        low_right.translated(-1.0, -1.0),
        high_right.translated(1.0, 1.0),
    );
    run(
        &mut state,
        stretch_objects,
        &[a, b, p(0.0, 0.0), p(15.0, 0.0)],
    );
    let after = viewports(&state, layout)[0].clone();
    assert!((after.width - before.width - 15.0).abs() < 1e-6);
    let model = p(2500.0, 1000.0);
    assert!(close(
        after.model_to_paper(model),
        before.model_to_paper(model)
    ));
    state.undo();
    assert_eq!(viewports(&state, layout)[0], before);
}

#[test]
fn stretch_moves_a_viewport_caught_whole_with_its_view() {
    let (mut state, layout, _) = sheet();
    let before = viewports(&state, layout)[0].clone();
    let [low_left, _, high_right, _] = before.corners();
    let (a, b) = (
        low_left.translated(-1.0, -1.0),
        high_right.translated(1.0, 1.0),
    );
    run(
        &mut state,
        stretch_objects,
        &[a, b, p(0.0, 0.0), p(3.0, 4.0)],
    );
    assert_eq!(viewports(&state, layout)[0], before.moved_by(3.0, 4.0));
}

#[test]
fn a_corner_grip_stretches_then_enter_moves_and_copy_repeats() {
    let (mut state, layout, id) = sheet();
    let before = viewports(&state, layout)[0].clone();
    pick(&mut state, id);
    let grip = ViewportGrip {
        layout,
        viewport: id,
        corner: 2,
    };
    // Stretch: the upper right corner goes 10 right and 5 up.
    state.start_viewport_grip(grip);
    state.settle_command();
    let corner = before.corners()[2];
    state.answer_point(corner.translated(10.0, 5.0));
    state.settle_command();
    let stretched = viewports(&state, layout)[0].clone();
    assert!(close(stretched.corners()[0], before.corners()[0]));
    assert!(close(stretched.corners()[2], corner.translated(10.0, 5.0)));
    let model = p(2500.0, 1000.0);
    assert!(close(
        stretched.model_to_paper(model),
        before.model_to_paper(model)
    ));
    // Enter: move from the grip.
    let corner = stretched.corners()[2];
    state.start_viewport_grip(grip);
    state.settle_command();
    state.answer_enter();
    state.settle_command();
    state.answer_point(corner.translated(-7.0, 0.0));
    state.settle_command();
    assert_eq!(viewports(&state, layout)[0], stretched.moved_by(-7.0, 0.0));
    // Enter, Copy, two copies, Enter.
    let moved = viewports(&state, layout)[0].clone();
    let corner = moved.corners()[2];
    state.start_viewport_grip(grip);
    state.settle_command();
    state.answer_enter();
    state.settle_command();
    state.answer_keyword("Copy");
    state.settle_command();
    state.answer_point(corner.translated(0.0, 50.0));
    state.settle_command();
    state.answer_point(corner.translated(0.0, 100.0));
    state.settle_command();
    state.answer_enter();
    state.settle_command();
    assert!(!state.command_running());
    let all = viewports(&state, layout);
    assert_eq!(all.len(), 3);
    assert_eq!(all[0], moved, "the original stays");
    assert!(close(all[2].center, moved.center.translated(0.0, 100.0)));
}

#[test]
fn a_window_picks_viewports_and_esc_drops_them() {
    let (mut state, layout, id) = sheet();
    let vp = viewports(&state, layout)[0].clone();
    let [low_left, _, high_right, _] = vp.corners();
    let corners = Region::rect_corners(
        low_left.translated(-1.0, -1.0),
        high_right.translated(1.0, 1.0),
    );
    state.apply_region(RegionSelect {
        region: Region::Window(corners),
        remove: false,
    });
    assert_eq!(state.docs[state.active].view.selected_viewports(), [id]);
    assert_eq!(state.target_viewport(), Some((layout, id)));
    state.cancel();
    assert!(state.docs[state.active]
        .view
        .selected_viewports()
        .is_empty());
}

#[test]
fn viewports_are_left_alone_outside_the_sheet() {
    let (mut state, layout, id) = sheet();
    let before = viewports(&state, layout)[0].clone();
    pick(&mut state, id);
    state.enter_model();
    run(&mut state, move_objects, &[]);
    state.answer_enter();
    state.settle_command();
    assert!(state.command_running(), "nothing to move in model space");
    state.cancel();
    assert_eq!(viewports(&state, layout)[0], before);
}

/// The sheet's viewport clipped by a circle drawn on the sheet.
fn clipped_sheet() -> (AppState, LayoutId, ViewportId) {
    let (mut state, layout, id) = sheet();
    let center = viewports(&state, layout)[0].center;
    state.add_entity(Entity::Circle {
        center,
        radius: 30.0,
    });
    let circle = state.session().document().objects_of_layout(layout)[0];
    let mut layouts = state.session().document().layouts().to_vec();
    layouts[0].viewports[0].clip = Some(circle);
    state.perform(loricad_commands::SetLayouts::new("Clip", layouts));
    (state, layout, id)
}

#[test]
fn a_clipped_viewport_is_not_moved_or_stretched_alone_but_is_erased() {
    // Its outline would not follow: PR 3 of the plan moves them together.
    let (mut state, layout, id) = clipped_sheet();
    let before = viewports(&state, layout)[0].clone();
    pick(&mut state, id);
    state.start_command("Move", move_objects);
    state.settle_command();
    assert!(state.cmd_prompt().text.starts_with("Select objects"));
    state.cancel_command();
    let [low_left, _, high_right, _] = before.corners();
    let (a, b) = (
        low_left.translated(-1.0, -1.0),
        high_right.translated(1.0, 1.0),
    );
    run(
        &mut state,
        stretch_objects,
        &[a, b, p(0.0, 0.0), p(3.0, 4.0)],
    );
    assert_eq!(viewports(&state, layout)[0], before);
    pick(&mut state, id);
    (crate::erase::command().run)(&mut state);
    state.settle_command();
    assert!(viewports(&state, layout).is_empty());
}
