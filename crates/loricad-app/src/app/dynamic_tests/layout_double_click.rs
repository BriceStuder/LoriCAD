//! A double-click on an object in a layout edits it, as in the model; only
//! a double-click on no object enters the viewport under the pointer.
use loricad_canvas::Space;
use loricad_core::{Entity, SingleLineText, TextStyleId};

use super::*;

/// One event a frame, a fiftieth of a second apart.
fn play(app: &mut LoriCADApp, ctx: &egui::Context, events: Vec<Event>, time: &mut f64) {
    for event in events {
        *time += 0.02;
        frame(app, ctx, vec![event], *time);
    }
    *time += 0.02;
    frame(app, ctx, Vec::new(), *time);
}

/// A new layout entered, over a model holding one horizontal line, with
/// "HELLO" written on the sheet at its viewport's middle when `text`.
fn layout(text: bool) -> (LoriCADApp, egui::Context, f64, Point) {
    let (mut app, ctx) = (app(), egui::Context::default());
    app.state.add_entity(Entity::Line {
        start: Point::new(0.0, 0.0),
        end: Point::new(10000.0, 0.0),
    });
    app.state.new_layout();
    let Space::Paper(layout) = app.state.space() else {
        panic!("a new layout is entered");
    };
    let document = app.state.session().document();
    let center = document.viewports(layout)[0].1.center;
    if text {
        let style = TextStyleId(0);
        let hello = SingleLineText::new(center, 10.0, "HELLO", style);
        app.state.add_entity(Entity::Text(Box::new(hello)));
    }
    let mut time = 0.0;
    frame(&mut app, &ctx, Vec::new(), time);
    play(&mut app, &ctx, Vec::new(), &mut time);
    (app, ctx, time, center)
}

/// Double-click the left button at sheet point `at`.
fn double_click(app: &mut LoriCADApp, ctx: &egui::Context, at: Point, time: &mut f64) {
    let doc = &app.state.docs[0];
    let canvas = doc.dynamic_input.canvas.unwrap();
    let at = doc.view.camera.world_to_screen(at, canvas);
    let mut events = click(at);
    events.extend(click(at).into_iter().skip(1));
    play(app, ctx, events, time);
}

#[test]
fn double_clicking_a_text_on_the_sheet_edits_it_instead_of_entering_the_viewport() {
    let (mut app, ctx, mut time, center) = layout(true);
    assert!(!app.state.command_running());

    double_click(
        &mut app,
        &ctx,
        Point::new(center.x + 5.0, center.y + 5.0),
        &mut time,
    );

    assert!(matches!(app.state.space(), Space::Paper(_)));
    assert!(app.state.command_running(), "TEXTEDIT runs");
    assert_eq!(app.state.docs[0].selection.len(), 1);
}

#[test]
fn double_clicking_no_object_still_enters_the_viewport() {
    let (mut app, ctx, mut time, center) = layout(false);

    double_click(
        &mut app,
        &ctx,
        Point::new(center.x, center.y + 20.0),
        &mut time,
    );

    assert!(matches!(app.state.space(), Space::Viewport(..)));
    assert!(!app.state.command_running());
}
