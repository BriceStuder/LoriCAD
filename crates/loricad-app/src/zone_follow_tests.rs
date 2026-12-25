//! A viewport given another scale from each place it can be, and the
//! annotations of its zone.

use loricad_core::{Attributes, Entity, EntityId, Point, Viewport, ViewportId};

use crate::properties::Field;
use crate::state::AppState;
use crate::viewport_scale::ScaleEdit;

/// A sheet with one viewport at 1:50, a text of 2.5 mm in its zone, and the
/// zones shown. The sheet is the space being worked in.
fn sheet() -> (AppState, ViewportId) {
    let mut state = AppState::new();
    state.new_document();
    let doc = &mut state.docs[state.active];
    let mut document = doc.session.document().clone();
    let (layout, first) = document.add_new_layout("Plan", 594.0, 420.0);
    document.remove(first);
    let mut vp = Viewport::framing(Point::new(200.0, 200.0), 200.0, 200.0, None);
    vp.scale = 0.02;
    let id = document.push_viewport(layout, vp);
    document.set_active_layout(None);
    doc.session = loricad_commands::Session::with_document(document);
    state.show_scale_zones(true);
    let registry = crate::commands::build_registry();
    registry.execute("annotate.text_line", &mut state).unwrap();
    state.settle_command();
    for answer in ["0,0", "2.5", "0", "A"] {
        state.cmd_submit(answer);
        state.settle_command();
    }
    assert_eq!(shown(&state, id), (0.02, 125.0, Some(50.0)));
    state.enter_layout(layout);
    (state, id)
}

/// The viewport's scale, and the text's height and kept scale.
fn shown(state: &AppState, id: ViewportId) -> (f64, f64, Option<f64>) {
    let document = state.session().document();
    let text = document.objects().iter().find_map(|o| match &o.entity {
        Entity::Text(t) => Some((t.placement.height, o.attrs.annotation_scale)),
        _ => None,
    });
    let (height, kept) = text.unwrap();
    (document.viewport(id).unwrap().scale, height, kept)
}

fn said(state: &AppState, line: &str) -> bool {
    state.cmdline.log.iter().any(|l| l == line)
}

#[test]
fn the_list_properties_and_vpscale_take_the_text_along_in_one_undo_step() {
    type Give = fn(&mut AppState, ViewportId);
    let ways: [Give; 3] = [
        |state, _| state.apply_scale_edit(ScaleEdit::Apply(0.01)),
        |state, id| {
            state.click_select(Some(id), false);
            state.set_property(Field::ViewScale, "Scale", 0.01, None);
        },
        |state, id| {
            let layout = state.space().layout().unwrap();
            state.start_command("VPSCALE", move |ed| {
                crate::vpscale_cmd::vpscale(ed, layout, id)
            });
            state.settle_command();
            state.cmd_submit("1:100");
            state.settle_command();
        },
    ];
    for (way, give) in ways.into_iter().enumerate() {
        let (mut state, id) = sheet();
        give(&mut state, id);
        assert_eq!(shown(&state, id), (0.01, 250.0, Some(100.0)), "way {way}");
        assert!(said(&state, "1 annotation resized for 1:100."), "way {way}");
        state.undo();
        assert_eq!(shown(&state, id), (0.02, 125.0, Some(50.0)), "way {way}");
        state.redo();
        assert_eq!(shown(&state, id), (0.01, 250.0, Some(100.0)), "way {way}");
    }
}

#[test]
fn nothing_follows_with_the_zones_hidden_or_the_sizing_off() {
    let (mut state, id) = sheet();
    state.show_scale_zones(false);
    state.apply_scale_edit(ScaleEdit::Apply(0.01));
    assert_eq!(shown(&state, id), (0.01, 125.0, Some(50.0)));
    assert!(said(
        &state,
        "1 annotation keeps its size: the scale zones are hidden."
    ));

    let (mut state, id) = sheet();
    state.set_zone_sizing(false);
    let lines = state.cmdline.log.len();
    state.apply_scale_edit(ScaleEdit::Apply(0.01));
    assert_eq!(shown(&state, id), (0.01, 125.0, Some(50.0)));
    assert_eq!(state.cmdline.log.len(), lines, "nothing to say");
}

#[test]
fn zooming_in_a_viewport_resizes_nothing_until_a_scale_is_given() {
    let (mut state, id) = sheet();
    state.mspace();
    let mut zoomed = state.session().document().viewport(id).unwrap().clone();
    for scale in [0.021, 0.0229] {
        zoomed.scale = scale;
        state.apply_viewport_edit(zoomed.clone());
    }
    assert_eq!(shown(&state, id), (0.0229, 125.0, Some(50.0)));
    state.apply_scale_edit(ScaleEdit::Apply(0.05));
    assert_eq!(shown(&state, id), (0.05, 50.0, Some(20.0)));
    state.undo();
    assert_eq!(shown(&state, id), (0.0229, 125.0, Some(50.0)));
    // Undone, the viewport still knows the scale it was given.
    state.apply_scale_edit(ScaleEdit::Apply(0.01));
    assert_eq!(shown(&state, id), (0.01, 250.0, Some(100.0)));
}

/// SCALE the objects `picked` about the sheet's origin.
fn scale(state: &mut AppState, picked: &[EntityId], answers: &[&str]) {
    for id in picked {
        state.click_select(Some(*id), false);
    }
    state.start_command("Scale", crate::scale_rotate::scale_objects);
    state.settle_command();
    for answer in ["0,0"].iter().chain(answers) {
        state.cmd_submit(answer);
        state.settle_command();
    }
    assert!(!state.command_running());
}

/// Clip the viewport by a circle on its sheet.
fn clip(state: &mut AppState, id: ViewportId) -> EntityId {
    let vp = state.session().document().viewport(id).unwrap().clone();
    state.add_entity(Entity::Circle {
        center: vp.center,
        radius: 80.0,
    });
    let document = state.session().document();
    let layout = state.space().layout().unwrap();
    let outline = *document.objects_of_layout(layout).last().unwrap();
    let clipped = (document.clipped_viewport(layout, Some(id), &vp, outline)).unwrap();
    let clipped = vec![(id, Entity::Viewport(Box::new(clipped)))];
    state.perform(loricad_commands::ModifyEntities::new("Clip", clipped));
    outline
}

#[test]
fn scale_takes_the_text_along_with_a_window_plain_or_clipped_in_one_undo_step() {
    let ways = [("2", 0.04, 62.5, "1:25"), ("0.5", 0.01, 250.0, "1:100")];
    for clipped in [false, true] {
        for (factor, scale_now, height, label) in ways {
            let (mut state, id) = sheet();
            let picked = if clipped { clip(&mut state, id) } else { id };
            scale(&mut state, &[picked], &[factor]);
            let (now, tall, kept) = shown(&state, id);
            assert!((now - scale_now).abs() < 1e-9, "{clipped} {factor}");
            assert!((tall - height).abs() < 1e-9, "{clipped} {factor}");
            assert!((kept.unwrap() - 1.0 / scale_now).abs() < 1e-9);
            assert!(said(&state, &format!("1 annotation resized for {label}.")));
            state.undo();
            assert_eq!(shown(&state, id), (0.02, 125.0, Some(50.0)));
        }
    }
}

#[test]
fn windows_scaled_together_each_take_their_text_and_say_its_scale() {
    let (mut state, id) = sheet();
    let layout = state.space().layout().unwrap();
    let mut second = Viewport::framing(Point::new(450.0, 200.0), 100.0, 100.0, None);
    (second.view_center, second.scale) = (Point::new(90000.0, 0.0), 0.01);
    let mut document = state.session().document().clone();
    let other = document.push_viewport(layout, second);
    let text = document.objects().iter().find(|o| o.layout.is_none());
    let text = text.unwrap().clone();
    let far = document.allocate_id();
    let attrs = Attributes {
        annotation_scale: Some(100.0),
        ..text.attrs
    };
    let entity = text
        .entity
        .translated(90000.0, 0.0)
        .scaled(Point::new(90000.0, 0.0), 2.0);
    document.push(loricad_core::Object::new(far, entity, attrs, None));
    state.docs[state.active].session = loricad_commands::Session::with_document(document);

    scale(&mut state, &[id, other], &["2"]);
    assert_eq!(shown(&state, id), (0.04, 62.5, Some(25.0)));
    let document = state.session().document();
    assert_eq!(document.viewport(other).unwrap().scale, 0.02);
    let Some(Entity::Text(t)) = document.get(far) else {
        panic!("a text");
    };
    assert!((t.placement.height - 125.0).abs() < 1e-9);
    assert!(said(&state, "1 annotation resized for 1:25."));
    assert!(said(&state, "1 annotation resized for 1:50."));
}

#[test]
fn scale_leaves_the_text_to_the_original_of_a_copy_and_with_the_zones_hidden() {
    let (mut state, id) = sheet();
    scale(&mut state, &[id], &["c", "2"]);
    assert_eq!(state.session().document().all_viewports().count(), 2);
    assert_eq!(shown(&state, id), (0.02, 125.0, Some(50.0)));

    let (mut state, id) = sheet();
    state.show_scale_zones(false);
    scale(&mut state, &[id], &["2"]);
    assert_eq!(shown(&state, id), (0.04, 125.0, Some(50.0)));
    assert!(said(
        &state,
        "1 annotation keeps its size: the scale zones are hidden."
    ));
}

#[test]
fn a_window_zoomed_then_scaled_takes_the_text_and_scaled_by_one_changes_nothing() {
    let (mut state, id) = sheet();
    state.mspace();
    let mut zoomed = state.session().document().viewport(id).unwrap().clone();
    zoomed.scale = 0.025;
    state.apply_viewport_edit(zoomed);
    state.pspace();
    let before = state.session().document().viewport(id).unwrap().clone();
    assert_eq!(before.given_scale, Some(0.02));
    scale(&mut state, &[id], &["1"]);
    assert_eq!(state.session().document().viewport(id), Some(&before));
    scale(&mut state, &[id], &["2"]);
    assert_eq!(shown(&state, id), (0.05, 50.0, Some(20.0)));
}

#[test]
fn a_grip_s_scale_mode_takes_the_text_along_but_not_with_copy() {
    for (clipped, copy) in [(false, false), (true, false), (false, true)] {
        let (mut state, id) = sheet();
        let picked = if clipped { clip(&mut state, id) } else { id };
        state.click_select(Some(picked), false);
        state.start_grip_edit(vec![loricad_canvas::GripHit {
            id: picked,
            index: 0,
        }]);
        state.settle_command();
        // From Stretch to Move to Rotate to Scale.
        let answers: &[&str] = if copy { &["c", "2", "x"] } else { &["2"] };
        for answer in ["", "", ""].iter().chain(answers) {
            state.cmd_submit(answer);
            state.settle_command();
        }
        assert!(!state.command_running());
        if copy {
            assert_eq!(state.session().document().all_viewports().count(), 2);
            assert_eq!(shown(&state, id), (0.02, 125.0, Some(50.0)));
            continue;
        }
        assert_eq!(shown(&state, id), (0.04, 62.5, Some(25.0)), "{clipped}");
        assert!(said(&state, "1 annotation resized for 1:25."));
        state.undo();
        assert_eq!(shown(&state, id), (0.02, 125.0, Some(50.0)));
    }
}
