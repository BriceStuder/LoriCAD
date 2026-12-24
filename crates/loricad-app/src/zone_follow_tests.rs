//! A viewport given another scale from each place it can be, and the
//! annotations of its zone.

use loricad_core::{Entity, Point, Viewport, ViewportId};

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
