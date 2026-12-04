use super::*;
use loricad_commands::{Cancelled, Editor};
use loricad_core::{Bounds, Entity};

fn start(app: &mut LoriCADApp, draw: fn(&mut Editor) -> Result<(), Cancelled>) {
    app.state.start_command("Draw", draw);
    app.state.settle_command();
}

fn place(app: &mut LoriCADApp, ctx: &egui::Context, at: Pos2, time: &mut f64) {
    for event in click(at) {
        *time += 0.01;
        frame(app, ctx, vec![event], *time);
    }
    app.state.settle_command();
}

fn setup() -> (LoriCADApp, egui::Context) {
    let mut app = app();
    app.state.settings.set_ortho(true);
    app.state.settings.ortho.strict = true;
    app.state.settings.snap.enabled = false;
    app.state.settings.snap.grid = false;
    let ctx = egui::Context::default();
    frame(&mut app, &ctx, Vec::new(), 0.0);
    (app, ctx)
}

#[test]
fn a_rectangle_tracks_both_coordinates_and_the_next_line_uses_ortho() {
    let (mut app, ctx) = setup();
    let canvas = app.state.docs[0].dynamic_input.canvas.unwrap();
    let a = canvas.center();
    let b = a + Vec2::new(120.0, 70.0);
    let camera = app.state.docs[0].view.camera;
    let from = camera.screen_to_world(a, canvas);
    let to = camera.screen_to_world(b, canvas);
    let mut time = 0.0;

    start(&mut app, crate::rectangle::draw_rectangle);
    place(&mut app, &ctx, a, &mut time);
    time += 0.01;
    frame(&mut app, &ctx, vec![Event::PointerMoved(b)], time);
    assert_eq!(app.state.docs[0].dynamic_input.cursor, Some(to));
    place(&mut app, &ctx, b, &mut time);
    assert_eq!(
        app.state.session().document().bounds(),
        Some(Bounds::from_points(from, to))
    );
    assert!(app.state.settings.ortho.enabled);

    start(&mut app, crate::draw::draw_line);
    place(&mut app, &ctx, a, &mut time);
    time += 0.01;
    frame(&mut app, &ctx, vec![Event::PointerMoved(b)], time);
    let constrained = Point::new(to.x, from.y);
    assert_eq!(app.state.docs[0].dynamic_input.cursor, Some(constrained));
    place(&mut app, &ctx, b, &mut time);
    assert!(matches!(
        app.state.session().document().objects()[1].entity,
        Entity::Line { start, end } if start == from && end == constrained
    ));
}

#[test]
fn an_mtext_drag_uses_both_sides_of_its_box_with_ortho_on() {
    let (mut app, ctx) = setup();
    start(&mut app, crate::mtext::draw_mtext);
    let canvas = app.state.docs[0].dynamic_input.canvas.unwrap();
    let a = canvas.center();
    let b = a + Vec2::new(120.0, 70.0);
    let camera = app.state.docs[0].view.camera;
    let from = camera.screen_to_world(a, canvas);
    let to = camera.screen_to_world(b, canvas);

    let mut time = 0.0;
    place(&mut app, &ctx, a, &mut time);
    place(&mut app, &ctx, b, &mut time);
    let draft = app
        .state
        .waiting()
        .and_then(|prompt| prompt.mtext.as_ref())
        .unwrap();
    assert_eq!(draft.reference_width, to.x - from.x);
    assert_eq!(draft.reference_height, from.y - to.y);
    assert!(app.state.settings.ortho.enabled);
}
