//! Delete erases the selection even when the command line, empty, still has
//! the keyboard: after a command typed there, a window dragged on the canvas
//! is no click, so egui leaves the focus where it was.

use loricad_core::{Entity, Point};

use super::*;

fn circle(x: f64) -> Entity {
    Entity::Circle {
        center: Point::new(x, 0.0),
        radius: 5.0,
    }
}

/// Three circles, two of them selected, with the empty command line holding
/// the keyboard and the shortcuts the app registers.
fn two_selected_with_command_line_focused() -> (LoriCADApp, egui::Context) {
    let (mut app, ctx) = (app(), egui::Context::default());
    app.shortcuts = app
        .registry
        .iter()
        .filter_map(|c| Some((loricad_ui::shortcuts::parse_shortcut(c.shortcut?)?, c.id)))
        .collect();
    for x in [0.0, 20.0, 40.0] {
        app.state.add_entity(circle(x));
    }
    frame(&mut app, &ctx, Vec::new(), 0.0);
    let command_line = egui::Id::unique("command_line_input");
    ctx.memory_mut(|m| m.request_focus(command_line));
    frame(&mut app, &ctx, Vec::new(), 0.01);
    assert!(ctx.memory(|m| m.has_focus(command_line)));
    let ids: Vec<_> = app.state.session().document().objects()[..2]
        .iter()
        .map(|o| o.id)
        .collect();
    app.state.select_ids(ids, false);
    (app, ctx)
}

#[test]
fn delete_erases_the_selection_while_the_empty_command_line_has_focus() {
    let (mut app, ctx) = two_selected_with_command_line_focused();
    frame(&mut app, &ctx, key(Key::Delete), 0.02);
    app.state.settle_command();
    assert_eq!(app.state.session().document().objects().len(), 1);
}

/// Only Delete gets through: F8 (Ortho) is left to the focused field as before.
#[test]
fn other_shortcuts_still_wait_while_the_command_line_has_focus() {
    let (mut app, ctx) = two_selected_with_command_line_focused();
    let ortho = app.state.settings.ortho.enabled;
    frame(&mut app, &ctx, key(Key::F8), 0.02);
    assert_eq!(app.state.settings.ortho.enabled, ortho);
}
