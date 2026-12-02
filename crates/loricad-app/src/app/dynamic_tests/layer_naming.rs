//! A new layer in the Layers panel opens with its name ready to be typed
//! over, and Enter just after a name creates the next layer instead of
//! repeating the last command (which, after LAYER, closed the panel).
use super::*;
use crate::dock::PanelTab;
use loricad_core::LayerId;

/// A frame as the app runs it: a panel asked for is shown or hidden first.
fn step(app: &mut LoriCADApp, ctx: &egui::Context, events: Vec<Event>, time: f64) {
    app.apply_layout_request(ctx);
    frame(app, ctx, events, time);
}

fn layer_names(app: &LoriCADApp) -> Vec<String> {
    let document = app.state.session().document();
    document.layers().iter().map(|l| l.name.clone()).collect()
}

fn named(app: &LoriCADApp, name: &str) -> Option<LayerId> {
    let document = app.state.session().document();
    document
        .layers()
        .iter()
        .find(|l| l.name == name)
        .map(|l| l.id)
}

/// The panel shown and LAYER the last command, as after typing it twice.
fn panel_after_layer(app: &mut LoriCADApp, ctx: &egui::Context) {
    for _ in 0..2 {
        app.run("layer.properties");
        app.apply_layout_request(ctx);
    }
    for n in 0..3 {
        step(app, ctx, Vec::new(), f64::from(n) * 0.01);
    }
    assert!(dock::is_open(&app.dock, PanelTab::Layers));
}

/// Ask for a new layer as the panel's New button does.
fn new_layer(app: &mut LoriCADApp, ctx: &egui::Context, time: f64) -> LayerId {
    let id = app.state.new_layer();
    let name = layer_names(app).last().cloned().unwrap_or_default();
    crate::layer_naming::start_new(ctx, id, &name);
    for n in 0..3 {
        step(app, ctx, Vec::new(), time + f64::from(n) * 0.01);
    }
    id
}

fn typing_in(ctx: &egui::Context, id: LayerId) -> bool {
    ctx.memory(|m| m.has_focus(crate::layer_naming::field_id(id)))
}

#[test]
fn a_new_layer_is_named_by_typing_and_enter_twice_makes_the_next() {
    let (mut app, ctx) = (app(), egui::Context::default());
    panel_after_layer(&mut app, &ctx);

    let first = new_layer(&mut app, &ctx, 0.1);
    assert!(typing_in(&ctx, first), "the new layer's name is a field");
    // The whole name is selected: typing replaces it.
    step(&mut app, &ctx, vec![Event::Text("Walls".into())], 0.2);
    step(&mut app, &ctx, key(Key::Enter), 0.3);
    assert!(named(&app, "Walls").is_some(), "{:?}", layer_names(&app));
    step(&mut app, &ctx, Vec::new(), 0.4);

    let before = layer_names(&app).len();
    step(&mut app, &ctx, key(Key::Enter), 0.5);
    step(&mut app, &ctx, Vec::new(), 0.6);
    assert!(
        dock::is_open(&app.dock, PanelTab::Layers),
        "LAYER not repeated"
    );
    assert_eq!(layer_names(&app).len(), before + 1, "a second layer");
    let second = layer_names(&app)
        .iter()
        .find_map(|n| named(&app, n).filter(|&id| id != first && id != LayerId::DEFAULT));
    let second = second.unwrap();
    step(&mut app, &ctx, Vec::new(), 0.7);
    assert!(typing_in(&ctx, second), "its name is a field too");
    step(&mut app, &ctx, vec![Event::Text("Doors".into())], 0.8);
    step(&mut app, &ctx, key(Key::Enter), 0.9);
    assert!(named(&app, "Doors").is_some(), "{:?}", layer_names(&app));
}

#[test]
fn escape_keeps_the_offered_name_and_enter_then_repeats_the_last_command() {
    let (mut app, ctx) = (app(), egui::Context::default());
    panel_after_layer(&mut app, &ctx);
    let id = new_layer(&mut app, &ctx, 0.1);
    let offered = layer_names(&app).len();
    step(&mut app, &ctx, vec![Event::Text("Walls".into())], 0.2);
    step(&mut app, &ctx, key(Key::Escape), 0.3);
    assert!(named(&app, "Walls").is_none());
    assert!(!typing_in(&ctx, id));

    step(&mut app, &ctx, key(Key::Enter), 0.4);
    step(&mut app, &ctx, Vec::new(), 0.5);
    assert_eq!(layer_names(&app).len(), offered, "no layer made");
    assert!(
        !dock::is_open(&app.dock, PanelTab::Layers),
        "LAYER repeated"
    );
}

#[test]
fn a_click_after_the_name_gives_enter_back_to_the_command_line() {
    let (mut app, ctx) = (app(), egui::Context::default());
    panel_after_layer(&mut app, &ctx);
    new_layer(&mut app, &ctx, 0.1);
    step(&mut app, &ctx, vec![Event::Text("Walls".into())], 0.2);
    step(&mut app, &ctx, key(Key::Enter), 0.3);
    let count = layer_names(&app).len();
    step(&mut app, &ctx, click(Pos2::new(600.0, 400.0)), 0.4);
    step(&mut app, &ctx, Vec::new(), 0.5);

    step(&mut app, &ctx, key(Key::Enter), 0.6);
    step(&mut app, &ctx, Vec::new(), 0.7);
    assert_eq!(layer_names(&app).len(), count, "no layer made");
    assert!(
        !dock::is_open(&app.dock, PanelTab::Layers),
        "LAYER repeated"
    );
}
