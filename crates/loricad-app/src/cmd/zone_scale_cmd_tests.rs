//! ZONESCALE driven as the user does.

use loricad_core::{Entity, EntityId, Point, SingleLineText, TextStyleId, Viewport};

use crate::state::AppState;

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

/// A plan at 1:50 round the origin with a detail at 1:20 round (5000, 0), the
/// zones shown, and texts given by their point, height and kept scale.
fn plan(texts: &[(Point, f64, Option<f64>)]) -> (AppState, Vec<EntityId>) {
    let mut state = AppState::new();
    state.new_document();
    let doc = &mut state.docs[state.active];
    let mut document = doc.session.document().clone();
    let (sheet, first) = document.add_new_layout("Plan", 594.0, 420.0);
    document.remove(first);
    for (at, size, scale) in [(p(0.0, 0.0), 400.0, 0.02), (p(5000.0, 0.0), 50.0, 0.05)] {
        let mut vp = Viewport::framing(p(200.0, 200.0), size, size, None);
        (vp.view_center, vp.scale) = (at, scale);
        document.push_viewport(sheet, vp);
    }
    document.set_active_layout(None);
    let ids = (texts.iter())
        .map(|&(at, height, kept)| {
            let text = SingleLineText::new(at, height, "A", TextStyleId::STANDARD);
            let id = document.add(Entity::Text(Box::new(text)));
            let mut attrs = document.object(id).unwrap().attrs.clone();
            attrs.annotation_scale = kept;
            document.replace_attrs(id, attrs);
            id
        })
        .collect();
    doc.session = loricad_commands::Session::with_document(document);
    state.show_scale_zones(true);
    (state, ids)
}

fn start(state: &mut AppState) {
    let registry = crate::commands::build_registry();
    registry.execute("annotate.zone_scale", state).unwrap();
    state.settle_command();
}

/// The height and kept scale of each text.
fn texts(state: &AppState) -> Vec<(f64, Option<f64>)> {
    let objects = state.session().document().objects().iter();
    objects
        .filter_map(|o| match &o.entity {
            Entity::Text(t) => Some((t.placement.height, o.attrs.annotation_scale)),
            _ => None,
        })
        .collect()
}

fn said(state: &AppState, line: &str) -> bool {
    state.cmdline.log.iter().any(|l| l == line)
}

#[test]
fn a_text_moved_into_the_detail_takes_its_scale_in_one_undo_step() {
    let moved = (p(5000.0, 0.0), 125.0, Some(50.0));
    let right = (p(0.0, 0.0), 125.0, Some(50.0));
    let far = (p(50_000.0, 0.0), 125.0, Some(50.0));
    let (mut state, _) = plan(&[moved, right, far]);
    // It was asked for: the drawing's own switch does not matter.
    state.set_zone_sizing(false);
    state.select_all();
    start(&mut state);
    assert!(!state.command_running(), "nothing to ask");
    let (was, now) = ((125.0, Some(50.0)), (50.0, Some(20.0)));
    assert_eq!(texts(&state), [now, was, was]);
    for line in [
        "1 annotation resized for 1:20.",
        "1 annotation already at the scale of its zone.",
        "1 annotation unchanged: it is in no scale zone.",
    ] {
        assert!(said(&state, line), "{line}");
    }
    state.undo();
    assert_eq!(texts(&state), [was, was, was]);
    state.redo();
    assert_eq!(texts(&state), [now, was, was]);
}

#[test]
fn it_asks_for_a_selection_when_there_is_none() {
    let (mut state, _) = plan(&[(p(5000.0, 0.0), 125.0, Some(50.0))]);
    start(&mut state);
    assert!(state.command_running());
    state.select_all();
    state.cmd_submit("");
    state.settle_command();
    assert_eq!(texts(&state), [(50.0, Some(20.0))]);
}

#[test]
fn texts_without_a_scale_are_asked_about_once() {
    let old = [(p(0.0, 0.0), 125.0, None), (p(5000.0, 0.0), 2.5, None)];
    let tied = [(125.0, Some(50.0)), (2.5, Some(20.0))];
    let sized = [(6250.0, Some(50.0)), (50.0, Some(20.0))];
    for (answer, want) in [("", tied), ("D", tied), ("P", sized)] {
        let (mut state, _) = plan(&old);
        state.select_all();
        start(&mut state);
        let asked = state.waiting().unwrap().message.clone();
        assert_eq!(
            asked,
            "2 annotations have no scale. Their present size is that of the"
        );
        state.cmd_submit(answer);
        state.settle_command();
        assert!(!state.command_running());
        assert_eq!(texts(&state), want, "answer {answer:?}");
        state.undo();
        assert_eq!(texts(&state), [(125.0, None), (2.5, None)]);
    }
    let (mut state, _) = plan(&old);
    state.select_all();
    start(&mut state);
    state.cmd_submit("D");
    state.settle_command();
    assert!(said(
        &state,
        "1 annotation now at 1:20, its size unchanged."
    ));
}

#[test]
fn it_says_why_it_does_nothing() {
    let (mut state, _) = plan(&[(p(5000.0, 0.0), 125.0, Some(50.0))]);
    state.show_scale_zones(false);
    state.select_all();
    start(&mut state);
    assert!(said(&state, "Show the scale zones first."));
    assert_eq!(texts(&state), [(125.0, Some(50.0))]);

    state.show_scale_zones(true);
    let sheet = state.session().document().layouts()[0].id;
    state.enter_layout(sheet);
    start(&mut state);
    assert!(!state.command_running());
    let line = "The scale zones are in the Model tab: go there, or work through a viewport.";
    assert!(said(&state, line));
    // Through the plan's viewport, that one's scale: the text has it already.
    let document = state.session().document();
    let plan = document.all_viewports().find(|(_, _, v)| v.scale == 0.02);
    let plan = plan.unwrap().1;
    state.enter_viewport(plan);
    state.select_all();
    start(&mut state);
    let line = "1 annotation already at the scale of its zone.";
    assert!(said(&state, line));
    assert_eq!(texts(&state), [(125.0, Some(50.0))]);
}
