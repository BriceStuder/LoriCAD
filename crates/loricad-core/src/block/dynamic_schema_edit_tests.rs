//! Editing and deleting one parameter or action of a schema.

use super::dynamic_tests::sample_schema;
use super::*;
use crate::Point;

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

const PARAMETER: ParameterId = ParameterId(1);
const ACTION: ActionId = ActionId(1);

/// `sample_schema` with a second parameter, "Distance2".
fn two_parameters() -> DynamicBlock {
    let mut schema = sample_schema();
    let mut second = schema.parameters[0].clone();
    second.id = ParameterId(2);
    second.name = "Distance2".into();
    schema.parameters.push(second);
    schema.next_parameter_id = 3;
    schema
}

#[test]
fn a_parameter_is_renamed_relabelled_hidden_and_given_no_grip() {
    let schema = sample_schema();
    let named = schema
        .with_parameter_edit(PARAMETER, ParameterEdit::Name(" Width ".into()))
        .expect("renamed");
    assert_eq!(named.parameters[0].name, "Width");
    let label = schema
        .with_parameter_edit(PARAMETER, ParameterEdit::Label("Door width".into()))
        .expect("relabelled");
    assert_eq!(label.parameters[0].label, "Door width");
    let hidden = schema
        .with_parameter_edit(PARAMETER, ParameterEdit::Show(false))
        .expect("hidden");
    assert!(!hidden.parameters[0].show);
    let gripless = schema
        .with_parameter_edit(PARAMETER, ParameterEdit::Grips(0))
        .expect("no grip");
    assert_eq!(gripless.parameters[0].grips, 0);
    // The original is untouched.
    assert_eq!(schema, sample_schema());
}

#[test]
fn a_parameter_edit_that_is_refused_or_changes_nothing_gives_none() {
    let schema = two_parameters();
    for edit in [
        ParameterEdit::Name("  ".into()),
        ParameterEdit::Name("Distance2".into()),
        ParameterEdit::Name("Distance1".into()),
        ParameterEdit::Grips(2),
        ParameterEdit::Show(true),
    ] {
        assert!(
            schema
                .with_parameter_edit(PARAMETER, edit.clone())
                .is_none(),
            "{edit:?}"
        );
    }
    assert!(schema
        .with_parameter_edit(ParameterId(9), ParameterEdit::Show(false))
        .is_none());
}

#[test]
fn an_action_changes_its_name_multiplier_and_angle_and_refuses_bad_ones() {
    let schema = sample_schema();
    let named = schema
        .with_action_edit(ACTION, ActionEdit::Name("Widen".into()))
        .expect("renamed");
    assert_eq!(named.actions[0].name, "Widen");
    let scaled = schema
        .with_action_edit(ACTION, ActionEdit::Multiplier(2.0))
        .expect("multiplier");
    assert!(matches!(
        scaled.actions[0].kind,
        DynamicActionKind::Stretch { multiplier, .. } if multiplier == 2.0
    ));
    let turned = schema
        .with_action_edit(ACTION, ActionEdit::AngleOffset(0.5))
        .expect("angle");
    assert!(matches!(
        turned.actions[0].kind,
        DynamicActionKind::Stretch { angle_offset, .. } if angle_offset == 0.5
    ));
    for edit in [
        ActionEdit::Name(String::new()),
        ActionEdit::Multiplier(0.0),
        ActionEdit::Multiplier(-1.0),
        ActionEdit::Multiplier(f64::NAN),
        ActionEdit::AngleOffset(f64::INFINITY),
        ActionEdit::Multiplier(1.0),
    ] {
        assert!(
            schema.with_action_edit(ACTION, edit.clone()).is_none(),
            "{edit:?}"
        );
    }
}

#[test]
fn a_rotate_action_has_no_multiplier() {
    let mut schema = sample_schema();
    schema.actions[0].kind = DynamicActionKind::Rotate {
        objects: vec![BlockObjectId(0)],
    };
    assert!(schema
        .with_action_edit(ACTION, ActionEdit::Multiplier(2.0))
        .is_none());
}

#[test]
fn deleting_a_parameter_takes_its_actions_and_deleting_an_action_leaves_it() {
    let schema = two_parameters();
    let without = schema
        .without(DynamicItem::Parameter(PARAMETER))
        .expect("deleted");
    assert_eq!(without.parameters.len(), 1);
    assert!(without.actions.is_empty());
    assert!(!without.contains(DynamicItem::Action(ACTION)));
    let without = schema
        .without(DynamicItem::Action(ACTION))
        .expect("deleted");
    assert_eq!(without.parameters.len(), 2);
    assert!(without.actions.is_empty());
    assert!(schema.without(DynamicItem::Action(ActionId(7))).is_none());
    // Ids are never reused.
    assert_eq!(without.next_parameter_id, schema.next_parameter_id);
}

#[test]
fn a_value_set_is_replaced_and_a_list_keeps_the_value_as_drawn() {
    let schema = sample_schema();
    // The line is 1 long as drawn.
    let listed = schema
        .with_parameter_edit(
            PARAMETER,
            ParameterEdit::ValueSet(DynamicValueSet::List(vec![2.0, 3.0])),
        )
        .expect("a list");
    assert_eq!(
        listed.parameters[0].value_set(),
        &DynamicValueSet::List(vec![1.0, 2.0, 3.0])
    );
    let range = DynamicValueSet::Range {
        min: 0.5,
        max: 4.0,
        increment: Some(0.5),
    };
    let ranged = schema
        .with_parameter_edit(PARAMETER, ParameterEdit::ValueSet(range.clone()))
        .expect("a range");
    assert_eq!(ranged.parameters[0].value_set(), &range);
    let backwards = DynamicValueSet::Range {
        min: 4.0,
        max: 0.5,
        increment: None,
    };
    assert!(schema
        .with_parameter_edit(PARAMETER, ParameterEdit::ValueSet(backwards))
        .is_none());
}

#[test]
fn the_handles_of_a_parameter_and_of_a_frame_move_and_refuse_a_degenerate_result() {
    let schema = sample_schema();
    let parameter = DynamicItem::Parameter(PARAMETER);
    let at = |h: Handle| {
        schema
            .handles(parameter)
            .into_iter()
            .find(|(k, _)| *k == h)
            .map(|(_, p)| p)
    };
    assert_eq!(at(Handle::Start), Some(p(10.0, 10.0)));
    assert_eq!(at(Handle::End), Some(p(11.0, 10.0)));
    let moved = schema
        .with_handle_moved(parameter, Handle::End, p(14.0, 10.0))
        .expect("moved");
    assert_eq!(moved.handles(parameter)[1].1, p(14.0, 10.0));
    // Onto the start: no length.
    assert!(schema
        .with_handle_moved(parameter, Handle::End, p(10.0, 10.0))
        .is_none());
    assert!(schema
        .with_handle_moved(parameter, Handle::End, p(f64::NAN, 0.0))
        .is_none());
    assert!(schema
        .with_handle_moved(parameter, Handle::Corner(0), p(0.0, 0.0))
        .is_none());

    // The frame is 10.5..12 by 9..12; the upper right corner moves, the
    // lower left stays.
    let frame = DynamicItem::Action(ACTION);
    assert_eq!(schema.handles(frame).len(), 4);
    let wider = schema
        .with_handle_moved(frame, Handle::Corner(2), p(20.0, 15.0))
        .expect("moved");
    let DynamicActionKind::Stretch { frame: moved, .. } = &wider.actions[0].kind else {
        panic!("a stretch");
    };
    assert_eq!((moved.min, moved.max), (p(10.5, 9.0), p(20.0, 15.0)));
    // Dragged across the opposite corner it turns over, not flat.
    assert!(schema
        .with_handle_moved(frame, Handle::Corner(2), p(10.5, 15.0))
        .is_none());
}

#[test]
fn a_rotation_has_a_base_and_a_radius_handle() {
    let mut schema = sample_schema();
    schema.parameters[0].kind = DynamicParameterKind::Rotation {
        base: p(0.0, 0.0),
        radius: 2.0,
        value_set: DynamicValueSet::Any,
    };
    let item = DynamicItem::Parameter(PARAMETER);
    assert_eq!(schema.handles(item)[1], (Handle::End, p(2.0, 0.0)));
    let moved = schema
        .with_handle_moved(item, Handle::End, p(0.0, 5.0))
        .expect("radius");
    assert_eq!(moved.handles(item)[1], (Handle::End, p(5.0, 0.0)));
    assert!(schema
        .with_handle_moved(item, Handle::End, p(0.0, 0.0))
        .is_none());
}
