//! Enter with no command running repeats the last command, whatever it was
//! (U, ZOOM, LAYOFF...), but not a switch such as F7 or a zoom run inside
//! another command.
use std::sync::Arc;

use super::*;
use crate::plugins::Port;

fn circle(app: &mut LoriCADApp, x: f64) {
    app.run("draw.circle");
    app.state.settle_command();
    for input in [format!("{x},0"), "5".to_string()] {
        app.state.cmd_submit(&input);
        app.state.settle_command();
    }
    assert!(!app.state.command_running());
}

fn circles(app: &LoriCADApp) -> usize {
    app.state.session().document().objects().len()
}

/// Enter, as the app routes it: the command it gives back is run.
fn enter(app: &mut LoriCADApp) {
    if let Some(id) = app.state.cmd_submit("") {
        app.run(id);
        app.state.settle_command();
    }
}

#[test]
fn enter_after_u_undoes_again_instead_of_drawing_a_circle() {
    let mut app = app();
    for x in [0.0, 20.0, 40.0] {
        circle(&mut app, x);
    }
    app.run("edit.undo");
    assert_eq!(circles(&app), 2);
    enter(&mut app);
    assert_eq!(circles(&app), 1, "Enter repeats U");
    assert!(!app.state.command_running(), "no CIRCLE was started");
}

#[test]
fn every_kind_of_command_is_the_one_enter_repeats() {
    let mut app = app();
    for id in [
        "edit.redo",
        "edit.copy_clip",
        "layer.hide",
        "view.zoom_extents",
        "file.plot",
        "manage.settings",
    ] {
        app.state.cmdline.note_last(id);
        assert_eq!(app.state.cmdline.last_command, Some(id));
    }
}

#[test]
fn switches_leave_the_command_to_repeat_alone() {
    let mut app = app();
    circle(&mut app, 0.0);
    for id in [
        "view.grid",
        "view.ortho",
        "view.snap_endpoint",
        "tool.select",
    ] {
        app.run(id);
    }
    assert_eq!(app.state.cmdline.last_command, Some("draw.circle"));
}

#[test]
fn a_zoom_inside_a_command_is_not_the_one_enter_repeats() {
    let mut app = app();
    circle(&mut app, 0.0);
    app.run("draw.circle");
    app.state.settle_command();
    app.run("view.zoom_extents");
    assert!(app.state.command_running(), "the zoom did not end CIRCLE");
    assert_eq!(app.state.cmdline.last_command, Some("draw.circle"));
}

/// A plugin that runs and registered PLUGCMD. Its program never answers, so
/// the command stays running until it is cancelled.
fn plugin(app: &LoriCADApp) -> Arc<Port> {
    let port = Arc::new(Port::new("plug", "Plug", true));
    let hub = &app.state.automation.plugin_hub;
    hub.register(&port, "PLUGCMD", "Plugin command").unwrap();
    port
}

/// Whether PLUGCMD was started since the last look. It is cancelled.
fn plugin_started(app: &mut LoriCADApp) -> bool {
    let running = app.state.command_running();
    app.state.cancel_command();
    let echoed = std::mem::take(&mut app.state.cmdline.log);
    running && echoed.iter().any(|line| line.contains("PLUGCMD"))
}

#[test]
fn enter_repeats_a_plugins_command_however_it_was_started() {
    let mut app = app();
    let _port = plugin(&app);
    let hub = Arc::clone(&app.state.automation.plugin_hub);
    hub.set_bindings(crate::plugins::Bindings {
        aliases: vec![("PC".into(), "PLUGCMD".into())],
        ..Default::default()
    });
    type Start = fn(&mut LoriCADApp);
    let starts: [(&str, Start); 4] = [
        ("typed", |app| {
            assert!(app.state.cmd_submit("plugcmd").is_none())
        }),
        ("alias", |app| assert!(app.state.cmd_submit("pc").is_none())),
        // The ribbon and a plugin's shortcut both run this id.
        ("ribbon", |app| app.run("plugin:PLUGCMD")),
        ("menu", |app| app.run_plugin_item("PLUGCMD")),
    ];
    for (how, start) in starts {
        circle(&mut app, 0.0);
        start(&mut app);
        assert!(plugin_started(&mut app), "{how}");
        for _ in 0..2 {
            let id = app.state.cmd_submit("").expect("a command to repeat");
            app.run(id);
            assert!(plugin_started(&mut app), "Enter after {how}");
        }
    }
    // A built-in command run next is the one Enter repeats.
    circle(&mut app, 0.0);
    assert_eq!(app.state.cmd_submit(""), Some("draw.circle"));
    assert_eq!(app.state.cmdline.recent, ["draw.circle", "plugin:PLUGCMD"]);
}

#[test]
fn repeating_a_command_whose_plugin_is_gone_says_so() {
    let mut app = app();
    let _port = plugin(&app);
    app.run("plugin:PLUGCMD");
    assert!(plugin_started(&mut app));
    assert!(app.can_run_from_menu("plugin:PLUGCMD"));
    let hub = Arc::clone(&app.state.automation.plugin_hub);
    hub.remove_port("plug");
    enter(&mut app);
    assert!(!app.state.command_running());
    let said = app.state.cmdline.log.last().unwrap();
    assert!(said.contains("PLUGCMD is not available"), "{said}");
    // The menu still names it, greyed, until it can run again.
    let named = app.name_in_menu("plugin:PLUGCMD", "en");
    assert_eq!(named.as_deref(), Some("PLUGCMD"));
    assert!(!app.can_run_from_menu("plugin:PLUGCMD"));
    let _port = plugin(&app);
    let id = app.state.cmd_submit("").unwrap();
    app.run(id);
    assert!(plugin_started(&mut app), "the plugin is back");
}
