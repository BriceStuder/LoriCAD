use loricad_core::{Color, Entity, Point};

use super::*;
use crate::state::AppState;

fn log(state: &AppState) -> Vec<String> {
    state.cmdline.shown_log().collect()
}

#[test]
fn list_says_what_the_selected_objects_are_and_changes_nothing() {
    let mut state = AppState::new();
    state.add_entity(Entity::Circle {
        center: Point::new(1.0, 2.0),
        radius: 3.0,
    });
    state.select_all();
    let before = state.session().draw_token();
    state.start_command("LIST", list_objects);
    state.settle_command();
    let log = log(&state);
    let from = log.iter().position(|l| l == "Circle, on layer 0");
    let lines = &log[from.expect("the circle")..];
    assert_eq!(lines[1], "  Center X: 1.0000", "{lines:?}");
    assert!(lines.contains(&"  Radius: 3.0000".to_owned()), "{lines:?}");
    assert!(!lines.iter().any(|l| l.contains("Color")), "it is ByLayer");
    assert_eq!(state.session().draw_token(), before);
}

#[test]
fn list_adds_properties_that_are_not_the_layers() {
    let mut document = Document::default();
    let mut attrs = loricad_core::Attributes::on_layer(loricad_core::LayerId(0));
    attrs.color = Attr::Set(Color::Rgb(255, 0, 0));
    let line = Entity::Line {
        start: Point::new(0.0, 0.0),
        end: Point::new(1.0, 0.0),
    };
    let id = document.add_with(line, attrs);
    let object = document.object(id).unwrap();
    let lines = about(&document, &Catalogue::default(), object);
    assert_eq!(lines[1].english(), "  Color: 255,0,0");
}
