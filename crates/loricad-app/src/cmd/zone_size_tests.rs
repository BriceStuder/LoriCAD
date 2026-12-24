//! Annotations begun in a scale zone, driven as the user does.

use loricad_commands::Wants;
use loricad_core::{Dimension, Entity, EntityId, InsertUnits, Object, Point, Viewport};

use crate::mtext_editor::Outcome;
use crate::state::AppState;

#[path = "zone_active_tests.rs"]
mod active;

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

/// A new drawing with a plan at 1:50 round the origin (20000 wide) and a
/// detail at 1:20 round (5000, 0) (1000 wide), its zones shown.
fn plan() -> AppState {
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
    doc.session = loricad_commands::Session::with_document(document);
    state.show_scale_zones(true);
    state
}

fn run(state: &mut AppState, command: &str, answers: &[&str]) {
    let registry = crate::commands::build_registry();
    registry.execute(command, state).unwrap();
    state.settle_command();
    for answer in answers {
        state.cmd_submit(answer);
        state.settle_command();
    }
}

/// Click the object `id` at `at`.
fn click(state: &mut AppState, id: EntityId, at: Point) {
    state.answer_object(at, Some(id), false);
    state.settle_command();
}

/// Type `words` in the open text editor and accept it.
fn type_words(state: &mut AppState, words: &str) {
    assert_eq!(state.waiting().unwrap().wants, Wants::MTextEditor);
    state.sync_mtext_editor();
    let active = state.active;
    state.docs[active]
        .mtext_editor
        .as_mut()
        .unwrap()
        .insert(words, 0.0);
    state.finish_mtext_editor(Outcome::Accept);
    state.settle_command();
}

fn last(state: &AppState) -> &Object {
    state.session().document().objects().last().unwrap()
}

fn height(object: &Object) -> f64 {
    match &object.entity {
        Entity::Text(t) => t.placement.height,
        Entity::MText(t) => t.nominal_height,
        other => panic!("a text, not {other:?}"),
    }
}

fn dimension(object: &Object) -> &Dimension {
    match &object.entity {
        Entity::Dimension(d) => d,
        other => panic!("a dimension, not {other:?}"),
    }
}

/// The overall scale of the last dimension and the zone's scale it keeps.
fn scales(state: &AppState) -> (f64, Option<f64>) {
    let object = last(state);
    (dimension(object).style.scale, object.attrs.annotation_scale)
}

#[test]
fn a_text_takes_a_height_on_paper_in_a_zone_and_a_plain_one_outside() {
    let mut state = plan();
    run(&mut state, "annotate.text_line", &["0,0", "2.5", "0", "A"]);
    assert_eq!(height(last(&state)), 125.0);
    assert_eq!(last(&state).attrs.annotation_scale, Some(50.0));
    assert!(state
        .cmdline
        .log
        .iter()
        .any(|l| l == "Scale zone: Plan - 1:50"));
    run(&mut state, "annotate.text_line", &["5000,0", "", "0", "B"]);
    assert_eq!(height(last(&state)), 50.0, "the detail's, the smaller zone");
    run(
        &mut state,
        "annotate.text_line",
        &["50000,0", "300", "0", "C"],
    );
    assert_eq!(height(last(&state)), 300.0);
    assert_eq!(last(&state).attrs.annotation_scale, None);
    // The heights typed inside and outside are remembered apart.
    run(&mut state, "annotate.text_line", &["0,0", "", "0", "D"]);
    assert_eq!(height(last(&state)), 125.0);
    run(&mut state, "annotate.text_line", &["50000,0", "", "0", "E"]);
    assert_eq!(height(last(&state)), 300.0);
    state.undo();
    assert_eq!(height(last(&state)), 125.0, "one undo step");
}

#[test]
fn a_height_on_paper_is_typed_not_picked() {
    let mut state = plan();
    run(&mut state, "annotate.text_line", &["0,0"]);
    let ask = state.waiting().unwrap();
    assert_eq!((ask.wants, ask.base), (Wants::Number, None));
    assert_eq!(ask.message, "Specify height on paper");
}

#[test]
fn a_style_s_fixed_height_is_one_on_paper_too() {
    let mut state = plan();
    let active = state.active;
    let mut document = state.docs[active].session.document().clone();
    let id = document.allocate_text_style_id();
    let mut style = loricad_core::TextStyle::new(id, "Fixed");
    style.fixed_height = Some(3.5);
    document.push_text_style(style);
    document.set_current_text_style(id);
    state.docs[active].session = loricad_commands::Session::with_document(document);
    run(&mut state, "annotate.text_line", &["0,0", "0", "A"]);
    assert_eq!(height(last(&state)), 175.0);
    run(&mut state, "annotate.text_line", &["50000,0", "0", "B"]);
    assert_eq!(height(last(&state)), 3.5);
}

#[test]
fn texts_typed_in_place_take_the_zones_size_and_show_the_one_on_paper() {
    let mut state = plan();
    run(&mut state, "annotate.text", &["0,0", "0", "2.5"]);
    type_words(&mut state, "In place");
    assert_eq!(height(last(&state)), 125.0);

    run(&mut state, "annotate.mtext", &["0,0"]);
    let asked = state.waiting().unwrap().message.clone();
    assert_eq!(
        asked,
        "(Height on paper: 2.5, 1:50) Specify opposite corner"
    );
    for answer in ["h", "5", "4000,-2000"] {
        state.cmd_submit(answer);
        state.settle_command();
    }
    type_words(&mut state, "Box");
    assert_eq!(height(last(&state)), 250.0);
    assert_eq!(last(&state).attrs.annotation_scale, Some(50.0));
    assert_eq!(state.defaults().text.get().height, 2.5);

    // Opened again, the editor still counts on paper.
    state.select_all();
    let id = last(&state).id;
    state.docs[state.active].selection = [id].into_iter().collect();
    state.start_command("MTEDIT", crate::mtext::edit_mtext_object);
    state.settle_command();
    state.sync_mtext_editor();
    let editor = state.docs[state.active].mtext_editor.as_ref().unwrap();
    assert_eq!(editor.paper, Some(50.0));
}

#[test]
fn hidden_zones_or_the_sizing_off_size_nothing() {
    let mut state = plan();
    let registry = crate::commands::build_registry();
    registry.execute("view.zone_sizing", &mut state).unwrap();
    assert!(!state.zone_sizing());
    run(&mut state, "annotate.text_line", &["0,0", "2.5", "0", "A"]);
    assert_eq!(height(last(&state)), 2.5);
    registry.execute("view.zone_sizing", &mut state).unwrap();
    registry.execute("view.scale_zones", &mut state).unwrap();
    assert!(!registry.is_enabled("view.zone_sizing", &state), "greyed");
    run(&mut state, "annotate.text_line", &["0,0", "2.5", "0", "A"]);
    assert_eq!(height(last(&state)), 2.5);
    run(&mut state, "dim.aligned", &["0,0", "1000,0", "0,500"]);
    assert_eq!(scales(&state), (1.0, None));
}

#[test]
fn new_drawings_have_the_sizing_on_and_others_as_they_say() {
    let mut state = AppState::new();
    state.new_document();
    assert!(state.zone_sizing());
    assert!(!state.docs[state.active].session.is_modified());
    let table = crate::sysvars::table();
    table.set("ZONESIZING", "0", &mut state).unwrap();
    assert!(!state.zone_sizing());
    state.undo();
    assert!(state.zone_sizing(), "an undo step");
}

#[test]
fn a_dimension_takes_the_zones_scale_instead_of_its_styles() {
    for own in [1.0, 100.0] {
        let mut state = plan();
        let mut style = state.dim_style();
        style.scale = own;
        state.set_dim_style(style);
        run(&mut state, "dim.linear", &["0,0", "1000,0", "500,800"]);
        assert_eq!(scales(&state), (50.0, Some(50.0)));
        assert_eq!(dimension(last(&state)).measurement(), Some(1000.0));
        assert_eq!(state.dim_style().scale, own, "the style is untouched");
        run(&mut state, "dim.ordinate", &["5000,0", "5000,300"]);
        assert_eq!(scales(&state), (20.0, Some(20.0)));
        run(
            &mut state,
            "dim.angular",
            &["", "0,0", "900,0", "0,900", "500,500"],
        );
        assert_eq!(scales(&state), (50.0, Some(50.0)));
        run(
            &mut state,
            "dim.linear",
            &["50000,0", "51000,0", "50500,800"],
        );
        assert_eq!(scales(&state), (own, None));
    }
}

#[test]
fn the_click_on_an_object_says_the_zone_of_its_dimension() {
    let mut state = plan();
    state.add_entity(Entity::Circle {
        center: p(5000.0, 0.0),
        radius: 4000.0,
    });
    state.add_entity(Entity::Line {
        start: p(0.0, 0.0),
        end: p(5000.0, 0.0),
    });
    let ids: Vec<_> = state
        .session()
        .document()
        .objects()
        .iter()
        .rev()
        .map(|o| o.id)
        .collect();
    let (line, circle) = (ids[0], ids[1]);
    // The circle's edge is out of the detail its centre is in.
    for command in ["dim.dim", "dim.radius", "dim.diameter"] {
        run(&mut state, command, &[]);
        click(&mut state, circle, p(1000.0, 0.0));
        state.cmd_submit("500,900");
        state.settle_command();
        assert_eq!(scales(&state), (50.0, Some(50.0)), "{command}");
    }
    run(&mut state, "dim.jogged", &[]);
    click(&mut state, circle, p(1000.0, 0.0));
    for answer in ["3000,0", "1500,0", "2000,0"] {
        state.cmd_submit(answer);
        state.settle_command();
    }
    assert_eq!(scales(&state), (50.0, Some(50.0)));
    run(&mut state, "dim.dim", &[]);
    click(&mut state, line, p(4900.0, 0.0));
    state.cmd_submit("2500,900");
    state.settle_command();
    assert_eq!(scales(&state), (20.0, Some(20.0)), "clicked in the detail");
}

#[test]
fn a_chain_keeps_the_scale_it_began_at_wherever_it_ends() {
    for command in ["dim.continue", "dim.baseline"] {
        let mut state = plan();
        run(&mut state, "dim.linear", &["4000,0", "4400,0", "4200,800"]);
        run(&mut state, command, &["5000,0", "50000,0", ""]);
        assert_eq!(scales(&state), (50.0, Some(50.0)), "{command}");
    }
}

#[test]
fn a_changed_style_reaches_the_dimensions_of_a_zone_at_their_own_scale() {
    let mut state = plan();
    run(&mut state, "dim.linear", &["0,0", "1000,0", "500,800"]);
    let mut style = state.dim_style();
    style.text_height = 3.5;
    let name = style.name.clone();
    state.modify_dim_style(&name, style.clone());
    let sizes = |state: &AppState| {
        let style = &dimension(last(state)).style;
        (style.text_height, style.scale)
    };
    assert_eq!(sizes(&state), (3.5, 50.0));
    // -DIMSTYLE's Apply and DIMOVERRIDE's Clear.
    style.text_height = 5.0;
    state.set_dim_style(style);
    state.docs[state.active].selection = [last(&state).id].into_iter().collect();
    run(&mut state, "dim.update", &[]);
    assert_eq!(sizes(&state), (5.0, 50.0));
    state.docs[state.active].selection = [last(&state).id].into_iter().collect();
    run(&mut state, "dim.override", &["dimscale", "7", ""]);
    assert_eq!(sizes(&state), (5.0, 7.0), "what is asked for is done");
    state.docs[state.active].selection = [last(&state).id].into_iter().collect();
    run(&mut state, "dim.override", &["c"]);
    assert_eq!(sizes(&state), (5.0, 50.0));
}

#[test]
fn matched_annotations_take_the_size_on_paper() {
    use crate::match_props::{matched, Matching};
    let mut state = plan();
    let mut made = Vec::new();
    for (at, size) in [("0,0", "5"), ("5000,0", "2.5")] {
        run(&mut state, "annotate.mtext", &[at, "h", size, "@100,-100"]);
        type_words(&mut state, "Note");
        made.push(last(&state).clone());
    }
    let doc = state.session().document();
    let (_, entity) = matched(doc, &made[0], &made[1], &Matching::default()).unwrap();
    let Some(Entity::MText(text)) = entity else {
        panic!("a text")
    };
    assert_eq!(text.nominal_height, 100.0, "5 on paper at 1:20");
}

#[test]
fn leaders_take_the_zones_size_with_their_text() {
    let mut state = plan();
    run(&mut state, "annotate.leader", &["0,0", "900,900", ""]);
    type_words(&mut state, "Old");
    let objects = state.session().document().objects();
    let [text, leader] = &objects[objects.len() - 2..] else {
        panic!("two objects")
    };
    assert_eq!(height(text), 125.0);
    assert_eq!(text.attrs.annotation_scale, Some(50.0));
    assert_eq!(leader.attrs.annotation_scale, Some(50.0));
    let Entity::Leader(l) = &leader.entity else {
        panic!("a leader")
    };
    assert_eq!((l.arrow_size, l.annotation), (125.0, Some(text.id)));

    run(&mut state, "annotate.mleader", &["5000,0", "5200,200"]);
    type_words(&mut state, "New");
    let look = |state: &AppState| match &last(state).entity {
        Entity::MLeader(m) => (m.look.arrow_size, m.text().unwrap().text.nominal_height),
        other => panic!("a multileader, not {other:?}"),
    };
    let on_paper = state.mleader_style().content.text_height;
    assert_eq!(look(&state), (50.0, on_paper * 20.0));
    let mut style = state.mleader_style();
    style.arrow_size = 4.0;
    state.modify_mleader_style(style.id, style);
    assert_eq!(look(&state), (80.0, on_paper * 20.0));
}

#[test]
fn in_a_drawing_in_metres_the_sizes_are_in_metres() {
    let mut state = plan();
    let active = state.active;
    let mut document = state.docs[active].session.document().clone();
    let mut units = *document.units();
    units.insert = InsertUnits::from_code(6).unwrap();
    document.set_units(units);
    let plan = document
        .all_viewports()
        .next()
        .map(|(_, id, _)| id)
        .unwrap();
    let mut vp = document.viewport(plan).unwrap().clone();
    vp.scale = 20.0;
    document.replace(plan, Entity::Viewport(Box::new(vp)));
    state.docs[active].session = loricad_commands::Session::with_document(document);
    run(&mut state, "annotate.text_line", &["0,0", "2.5", "0", "A"]);
    assert_eq!(height(last(&state)), 0.125);
    run(&mut state, "dim.aligned", &["0,0", "3,0", "0,1"]);
    assert_eq!(scales(&state), (0.05, Some(0.05)));
}
