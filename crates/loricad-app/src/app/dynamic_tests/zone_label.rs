//! A double-click on a scale zone's label makes the zone the active one, and
//! another releases it; an object under the label is opened instead.
use loricad_canvas::{PickMode, SelectionOptions};
use loricad_core::{Entity, SingleLineText, TextStyleId, Viewport};

use super::*;

/// The Model tab with the zones shown: a plan at 1:50 round the origin (4000
/// wide) and a detail at 1:20 in its middle (800 wide), all on the canvas.
fn zones() -> (LoriCADApp, egui::Context, f64) {
    let (mut app, ctx) = (app(), egui::Context::default());
    let doc = &mut app.state.docs[0];
    let mut document = doc.session.document().clone();
    let (sheet, first) = document.add_new_layout("Plan", 594.0, 420.0);
    document.remove(first);
    for (size, scale) in [(80.0, 0.02), (40.0, 0.05)] {
        let mut vp = Viewport::framing(Point::new(200.0, 200.0), size, size, None);
        (vp.view_center, vp.scale) = (Point::new(0.0, 0.0), scale);
        document.push_viewport(sheet, vp);
    }
    document.set_active_layout(None);
    doc.session = loricad_commands::Session::with_document(document);
    let (a, b) = (Point::new(-3000.0, -3000.0), Point::new(3000.0, 3000.0));
    doc.view.request_zoom_window(a, b);
    app.state.show_scale_zones(true);
    let mut time = 0.0;
    for _ in 0..3 {
        frame(&mut app, &ctx, Vec::new(), time);
        time += 0.02;
    }
    (app, ctx, time)
}

/// The model point `(x, y)` on the screen, moved by `by`.
fn on_screen(app: &LoriCADApp, (x, y): (f64, f64), by: Vec2) -> Pos2 {
    let doc = &app.state.docs[0];
    let canvas = doc.dynamic_input.canvas.unwrap();
    let at = Point::new(x, y);
    doc.view.camera.world_to_screen(at, canvas) + by
}

/// In the label over the top left corner of the zone reaching `half` from
/// the origin.
fn label(app: &LoriCADApp, half: f64) -> Pos2 {
    on_screen(app, (-half, half), Vec2::new(12.0, -10.0))
}

/// Double-click at `at`, one event a frame, long after what came before.
fn double_click(app: &mut LoriCADApp, ctx: &egui::Context, at: Pos2, time: &mut f64) {
    *time += 2.0;
    let mut events = click(at);
    events.extend(click(at).into_iter().skip(1));
    for event in events {
        *time += 0.02;
        frame(app, ctx, vec![event], *time);
    }
    *time += 0.02;
    frame(app, ctx, Vec::new(), *time);
}

fn active(app: &LoriCADApp) -> Option<String> {
    app.state.active_zone_label()
}

#[test]
fn a_double_click_on_a_label_makes_its_zone_active_and_another_releases_it() {
    let (mut app, ctx, mut time) = zones();
    let (plan, detail) = (label(&app, 2000.0), label(&app, 400.0));
    assert_eq!(active(&app), None);

    double_click(&mut app, &ctx, plan, &mut time);
    assert_eq!(active(&app).as_deref(), Some("Plan - 1:50"));
    double_click(&mut app, &ctx, detail, &mut time);
    assert_eq!(active(&app).as_deref(), Some("Plan - 1:20"), "it replaces");
    double_click(&mut app, &ctx, detail, &mut time);
    assert_eq!(active(&app), None);
}

#[test]
fn a_double_click_beside_a_label_or_with_the_zones_hidden_chooses_none() {
    let (mut app, ctx, mut time) = zones();
    let plan = label(&app, 2000.0);
    let inside = on_screen(&app, (-1000.0, 1000.0), Vec2::ZERO);
    double_click(&mut app, &ctx, inside, &mut time);
    assert_eq!(active(&app), None);
    app.state.show_scale_zones(false);
    double_click(&mut app, &ctx, plan, &mut time);
    assert_eq!(active(&app), None);
}

#[test]
fn a_click_on_a_label_starts_no_selection_window() {
    let (mut app, ctx, mut time) = zones();
    app.state.settings.selection = SelectionOptions {
        mode: PickMode::TwoClicks,
        lasso: false,
    };
    let plan = label(&app, 2000.0);
    double_click(&mut app, &ctx, plan, &mut time);
    assert!(active(&app).is_some());
    assert!(!app.state.docs[0].view.selection_pending());

    // Elsewhere a click still starts one, and a label can be its other corner.
    let inside = on_screen(&app, (-1000.0, 1000.0), Vec2::ZERO);
    for (at, pending) in [(inside, true), (plan, false)] {
        time += 2.0;
        for event in click(at) {
            time += 0.02;
            frame(&mut app, &ctx, vec![event], time);
        }
        assert_eq!(app.state.docs[0].view.selection_pending(), pending);
    }
    assert!(active(&app).is_some(), "one click changes nothing");
}

/// Whether a label lights up with the pointer at `at`.
fn lit(app: &mut LoriCADApp, ctx: &egui::Context, at: Pos2, time: &mut f64) -> bool {
    *time += 0.02;
    frame(app, ctx, vec![Event::PointerMoved(at)], *time);
    app.state.docs[0].view.hovered_zone_label().is_some()
}

#[test]
fn a_label_lights_up_under_the_pointer_while_a_double_click_acts() {
    let (mut app, ctx, mut time) = zones();
    let plan = label(&app, 2000.0);
    let inside = on_screen(&app, (-1000.0, 1000.0), Vec2::ZERO);
    assert!(lit(&mut app, &ctx, plan, &mut time));
    assert!(!lit(&mut app, &ctx, inside, &mut time));

    // The hint over the label leaves the clicks to the drawing.
    assert!(lit(&mut app, &ctx, plan, &mut time));
    time += 2.0;
    frame(&mut app, &ctx, Vec::new(), time);
    double_click(&mut app, &ctx, plan, &mut time);
    assert!(active(&app).is_some());
    assert!(lit(&mut app, &ctx, plan, &mut time), "to release it");

    app.state.show_scale_zones(false);
    assert!(!lit(&mut app, &ctx, plan, &mut time));
    app.state.show_scale_zones(true);
    frame(&mut app, &ctx, Vec::new(), time);
    assert!(lit(&mut app, &ctx, plan, &mut time));
    app.state.start_command("Line", crate::draw::draw_line);
    app.state.settle_command();
    assert!(!lit(&mut app, &ctx, plan, &mut time), "a command runs");
}

#[test]
fn an_object_under_the_label_is_opened_instead() {
    let (mut app, ctx, mut time) = zones();
    let at = label(&app, 2000.0);
    let doc = &app.state.docs[0];
    let canvas = doc.dynamic_input.canvas.unwrap();
    let start = at + Vec2::new(-20.0, 20.0);
    let start = doc.view.camera.screen_to_world(start, canvas);
    let height = 40.0 / doc.view.camera.zoom;
    let hello = SingleLineText::new(start, height, "HELLO", TextStyleId(0));
    app.state.add_entity(Entity::Text(Box::new(hello)));
    time += 0.02;
    frame(&mut app, &ctx, Vec::new(), time);

    assert!(!lit(&mut app, &ctx, at, &mut time));
    double_click(&mut app, &ctx, at, &mut time);
    assert!(app.state.command_running(), "TEXTEDIT runs");
    assert_eq!(active(&app), None);
}
