//! Which parameter or action of a schema a click lands on.
//!
//! The default camera shows (150, 100) at the middle of a 600 x 400 screen,
//! two screen points to a unit. The parameter runs 140 to 160 along y = 100
//! (screen 280 to 320 at y = 200); the stretch's frame is 170 to 190 by 90
//! to 110 (screen 340 to 380 by 220 to 180).

use egui::{pos2, Pos2, Rect};
use loricad_core::block::{
    ActionId, BlockObjectId, DynamicAction, DynamicActionKind, DynamicBlock, DynamicItem,
    DynamicParameter, DynamicParameterKind, DynamicValueSet, ParameterId,
};
use loricad_core::{Bounds, Document, Point};

use super::{Targets, View};

const PARAMETER: DynamicItem = DynamicItem::Parameter(ParameterId(1));
const ACTION: DynamicItem = DynamicItem::Action(ActionId(1));

fn screen() -> Rect {
    Rect::from_min_size(pos2(0.0, 0.0), egui::vec2(600.0, 400.0))
}

fn editor() -> Document {
    let mut schema = DynamicBlock::new();
    schema.parameters.push(DynamicParameter {
        id: ParameterId(1),
        name: "Distance1".into(),
        label: "Distance".into(),
        description: String::new(),
        show: true,
        grips: 1,
        kind: DynamicParameterKind::Linear {
            start: Point::new(140.0, 100.0),
            end: Point::new(160.0, 100.0),
            value_set: DynamicValueSet::Any,
        },
    });
    schema.actions.push(DynamicAction {
        id: ActionId(1),
        name: "Stretch1".into(),
        parameter: ParameterId(1),
        kind: DynamicActionKind::Stretch {
            objects: vec![BlockObjectId(0)],
            frame: Bounds::from_points(Point::new(170.0, 90.0), Point::new(190.0, 110.0)),
            multiplier: 1.0,
            angle_offset: 0.0,
        },
    });
    let mut document = Document::default();
    document.set_block_editor_dynamic(Some(schema));
    document
}

fn hit(at: Pos2, targets: Targets) -> Option<DynamicItem> {
    let view = View::default();
    let world = view.camera.screen_to_world(at, screen());
    view.schema_hit(&editor(), screen(), world, targets)
}

#[test]
fn the_line_of_a_parameter_and_the_edge_of_a_frame_are_hit_by_their_lines() {
    assert_eq!(hit(pos2(300.0, 200.0), Targets::Lines), Some(PARAMETER));
    assert_eq!(hit(pos2(340.0, 200.0), Targets::Lines), Some(ACTION));
    // Inside the frame, away from its edge, and far from everything.
    assert_eq!(hit(pos2(360.0, 200.0), Targets::Lines), None);
    assert_eq!(hit(pos2(300.0, 300.0), Targets::Lines), None);
}

#[test]
fn a_name_or_a_grip_square_is_hit_by_the_marks_and_not_the_line() {
    // Over the parameter's name, above the middle of its line.
    assert_eq!(hit(pos2(300.0, 191.0), Targets::Marks), Some(PARAMETER));
    assert_eq!(hit(pos2(300.0, 191.0), Targets::Lines), None);
    // The grip square at its end.
    assert_eq!(hit(pos2(320.0, 200.0), Targets::Marks), Some(PARAMETER));
    // The action's name, above the frame's top left corner.
    assert_eq!(hit(pos2(350.0, 173.0), Targets::Marks), Some(ACTION));
    assert_eq!(hit(pos2(300.0, 300.0), Targets::Marks), None);
}

#[test]
fn nothing_is_hit_outside_the_block_editor() {
    let view = View::default();
    let at = view.camera.screen_to_world(pos2(300.0, 200.0), screen());
    for targets in [Targets::Marks, Targets::Lines] {
        assert_eq!(
            view.schema_hit(&Document::default(), screen(), at, targets),
            None
        );
    }
}

#[test]
fn a_press_takes_a_handle_of_the_picked_item_only() {
    use loricad_core::block::Handle;
    let mut view = View::default();
    let document = editor();
    let at = |view: &View, p: Pos2| {
        let world = view.camera.screen_to_world(p, screen());
        view.schema_handle_at(&document, screen(), world)
    };
    // Nothing is picked: no handles.
    assert_eq!(at(&view, pos2(320.0, 200.0)), None);
    view.set_schema_pick(Some(PARAMETER));
    assert_eq!(
        at(&view, pos2(320.0, 200.0)),
        Some((PARAMETER, Handle::End))
    );
    assert_eq!(
        at(&view, pos2(280.0, 200.0)),
        Some((PARAMETER, Handle::Start))
    );
    assert_eq!(at(&view, pos2(300.0, 200.0)), None);
    // The frame's corners belong to the action, which is not picked.
    assert_eq!(at(&view, pos2(340.0, 220.0)), None);
    view.set_schema_pick(Some(ACTION));
    assert_eq!(
        at(&view, pos2(340.0, 220.0)),
        Some((ACTION, Handle::Corner(0)))
    );
}
