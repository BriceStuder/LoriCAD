use loricad_core::mleader::{MLeader, MLeaderStyle};
use loricad_core::{InsertUnits, Point, SingleLineText, TextStyleId, Units};

use super::super::{format, parse};
use super::*;
use crate::state::AppState;

fn text(height: f64) -> Entity {
    Entity::Text(Box::new(SingleLineText::new(
        Point::new(0.0, 0.0),
        height,
        "Note",
        TextStyleId::STANDARD,
    )))
}

fn leader() -> Entity {
    let style = MLeaderStyle::standard().at_scale(Some(50.0));
    let points = vec![Point::new(0.0, 0.0), Point::new(900.0, 900.0)];
    Entity::MLeader(Box::new(MLeader::build(&style, points, "Note").unwrap()))
}

/// A drawing holding `entities`, each with the scale its zone gave it, all
/// selected.
fn drawing(entities: Vec<(Entity, Option<f64>)>) -> AppState {
    let mut state = AppState::new();
    let mut document = state.session().document().clone();
    for (entity, scale) in entities {
        let mut attrs = loricad_core::Attributes::on_layer(document.current_layer());
        attrs.annotation_scale = scale;
        let id = document.allocate_id();
        document.push(Object::new(id, entity, attrs, None));
    }
    let active = state.active;
    state.docs[active].session = loricad_commands::Session::with_document(document);
    state.select_all();
    state
}

fn objects(state: &AppState) -> Vec<&Object> {
    state.session().document().objects().iter().collect()
}

fn labels(objects: &[&Object]) -> Vec<&'static str> {
    object_rows(objects).iter().map(|r| r.label).collect()
}

fn shown(state: &AppState, field: Field) -> Vec<f64> {
    let document = state.session().document();
    objects(state)
        .iter()
        .map(|o| object_value(document, o, field))
        .collect()
}

#[test]
fn only_what_a_zone_sized_shows_the_paper() {
    let state = drawing(vec![
        (text(125.0), Some(50.0)),
        (leader(), Some(50.0)),
        (text(125.0), None),
    ]);
    let all = objects(&state);
    let of_text = labels(&all[..1]);
    let at = of_text.iter().position(|l| *l == "Text height").unwrap();
    assert_eq!(of_text[at + 1], "Paper height");
    assert!(!of_text.contains(&"Annotation scale"));
    assert!(labels(&all[1..2]).contains(&"Paper height"));
    assert_eq!(labels(&all[1..2]).last(), Some(&"Annotation scale"));
    assert_eq!(labels(&all[..2]), ["Text height", "Paper height"]);
    assert!(!labels(&all[2..]).contains(&"Paper height"));
    assert_eq!(labels(&all), ["Text height"], "one is plain");
    // On a sheet the size is the real one.
    let mut moved = all[0].clone();
    moved.layout = Some(loricad_core::LayoutId(1));
    assert!(!labels(&[&moved]).contains(&"Paper height"));
}

#[test]
fn a_height_on_paper_sets_each_text_at_its_own_scale() {
    let mut state = drawing(vec![
        (text(125.0), Some(50.0)),
        (text(40.0), Some(20.0)),
        (text(7.0), None),
    ]);
    assert_eq!(shown(&state, Field::PaperHeight)[..2], [2.5, 2.0]);
    state.set_property(Field::PaperHeight, "Paper height", 3.5, None);
    assert_eq!(shown(&state, Field::Height), [175.0, 70.0, 7.0]);
    assert!(state.message.contains("3.5"), "{}", state.message);
    state.set_property(Field::PaperHeight, "Paper height", 0.0, None);
    assert_eq!(shown(&state, Field::Height), [175.0, 70.0, 7.0]);
    // The other way round, the height on paper follows.
    state.set_property(Field::Height, "Text height", 100.0, None);
    assert_eq!(shown(&state, Field::PaperHeight)[..2], [2.0, 5.0]);
    state.undo();
    state.undo();
    assert_eq!(shown(&state, Field::Height), [125.0, 40.0, 7.0]);
}

#[test]
fn the_scale_reads_as_on_paper_whatever_the_drawings_unit() {
    let state = drawing(vec![(leader(), Some(50.0))]);
    let mut document = state.session().document().clone();
    let mut units = *document.units();
    for (code, unit, scale) in [(4, 50.0, "1:50"), (6, 0.05, "1:50"), (6, 0.002, "1:2")] {
        units.insert = InsertUnits::from_code(code).unwrap();
        document.set_units(units);
        let mut object = objects(&state)[0].clone();
        object.attrs.annotation_scale = Some(unit);
        let value = object_value(&document, &object, Field::AnnotationScale);
        assert_eq!(format(&units, Unit::PaperScale, value), scale);
    }
    assert!(!can_edit(objects(&state)[0], Field::AnnotationScale));
}

#[test]
fn a_height_on_paper_is_a_plain_number_whatever_the_precision() {
    let units = Units {
        length_precision: 0,
        ..Units::default()
    };
    assert_eq!(format(&units, Unit::PaperLength, 2.5), "2.5");
    assert_eq!(format(&units, Unit::PaperLength, 3.0), "3");
    assert_eq!(parse(&units, Unit::PaperLength, " 3.5 mm"), Some(3.5));
    assert_eq!(parse(&units, Unit::PaperLength, "tall"), None);
}
