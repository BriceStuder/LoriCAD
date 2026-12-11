//! Plugin events, panels and extension data, with the same rig.

use std::sync::Arc;

use loricad_core::{Entity, Point};

use super::*;

const LISTENS: &str = r#"
import loricad

@loricad.on("document.opened")
def opened(event):
    with open(loricad.plugin_dir() + "/heard.txt", "w") as out:
        out.write(event.data["title"])

loricad.run()
"#;

#[test]
fn a_plugin_hears_an_event_it_subscribed_to() {
    let Some(mut rig) = rig(
        "events",
        "[permissions]
read = true
",
        LISTENS,
    ) else {
        return;
    };
    let hub = Arc::clone(&rig.state.automation.plugin_hub);
    until("the plugin to subscribe", || {
        rig.runner.poll();
        hub.has_listeners()
    });
    let mut watcher = crate::plugins::events::Watcher::default();
    watcher.update(&rig.state, "inst", &hub);
    rig.state.new_document();
    let heard = rig.root.join("plug/heard.txt");
    until("the plugin to hear it", || {
        watcher.update(&rig.state, "inst", &hub);
        std::fs::read_to_string(&heard).is_ok_and(|t| !t.is_empty())
    });
    assert!(!std::fs::read_to_string(&heard).unwrap().is_empty());
    let _ = &rig.core;
    let _ = &rig.env;
}

const PANELS: &str = r#"
import loricad

loricad.set_panel("tools", "Tools", [
    loricad.heading("Rays"),
    loricad.text("Press the button."),
    loricad.separator(),
    loricad.button("go", "Draw rays"),
])

@loricad.on("panel.clicked")
def clicked(event):
    with open(loricad.plugin_dir() + "/clicked.txt", "w") as out:
        out.write(event.data["panel"] + "/" + event.data["button"])

loricad.run()
"#;

#[test]
fn a_plugin_shows_a_panel_and_hears_its_button() {
    let Some(mut rig) = rig("panels", "", PANELS) else {
        return;
    };
    let hub = Arc::clone(&rig.state.automation.plugin_hub);
    until("the panel and the subscription", || {
        rig.runner.poll();
        !hub.panels().is_empty() && hub.has_listeners()
    });
    assert!(hub.take_new_panel());
    assert!(!hub.take_new_panel(), "told once");
    let panels = hub.panels();
    assert_eq!(
        (panels[0].id.as_str(), panels[0].title.as_str()),
        ("tools", "Tools")
    );
    assert_eq!(panels[0].items.len(), 4);
    // The press, as the dock tab reports it.
    panels[0].port.publish(
        "panel.clicked",
        &serde_json::json!({ "panel": "tools", "button": "go" }),
    );
    let clicked = rig.root.join("plug/clicked.txt");
    // The file may exist a moment before its text is written.
    until("the plugin to hear the press", || {
        std::fs::read_to_string(&clicked).is_ok_and(|t| t == "tools/go")
    });
    // When the plugin stops, its panels go.
    drop(std::mem::take(&mut rig.runner));
    assert!(hub.panels().is_empty());
}

const INPUTS: &str = r#"
import loricad

loricad.set_panel("opts", "Options", [
    loricad.text_input("name", "Display name", "a"),
    loricad.row(loricad.checkbox("on", "Switched on"), loricad.number("n", "How many", 1, min=0, max=5)),
])

@loricad.on("panel.changed")
def changed(event):
    with open(loricad.plugin_dir() + "/changed.txt", "a") as out:
        out.write(event.data["item"] + "=" + repr(event.data["value"]) + ";")

loricad.run()
"#;

#[test]
fn a_plugin_hears_the_controls_in_its_panel() {
    let Some(rig) = rig("inputs", "", INPUTS) else {
        return;
    };
    let hub = Arc::clone(&rig.state.automation.plugin_hub);
    until("the panel and the subscription", || {
        !hub.panels().is_empty() && hub.has_listeners()
    });
    let panel = hub.panels().remove(0);
    hub.panel_edit(&panel.port, "opts", "name", &serde_json::json!("b"));
    hub.panel_edit(&panel.port, "opts", "n", &serde_json::json!(9));
    let changed = rig.root.join("plug/changed.txt");
    until("the plugin to hear both", || {
        std::fs::read_to_string(&changed).is_ok_and(|t| t == "name='b';n=5.0;")
    });
}

const TABBED: &str = r#"
import loricad

loricad.set_panel("wide", "Wide panel", [loricad.text("hello")], tab=True)
loricad.run()
"#;

#[test]
fn a_plugin_can_ask_for_a_tab_of_its_own() {
    let Some(rig) = rig("tabbed", "", TABBED) else {
        return;
    };
    let hub = Arc::clone(&rig.state.automation.plugin_hub);
    until("the panel", || !hub.panels().is_empty());
    assert_eq!(
        hub.take_new_tabs(),
        vec![("plug".to_string(), "wide".to_string())]
    );
    assert!(hub.panel("plug", "wide").unwrap().tab);
}

// The first object of a new drawing has id 0, which the scripts name.
const KEEPS: &str = r#"
import loricad

@loricad.command("TAG", "Tag it")
def tag(cmd):
    line = "0"
    cmd.say("before: " + repr(cmd.get_data(line)))
    cmd.set_data(line, {"part": "A-1", "n": [1, 2]})
    cmd.say("after: " + repr(cmd.get_data(line)))

@loricad.command("UNTAG", "Untag it")
def untag(cmd):
    line = "0"
    cmd.set_data(line, None)

loricad.run()
"#;

#[test]
fn a_plugin_keeps_data_on_an_object_in_one_undo_step() {
    let Some(mut rig) = rig(
        "keeps",
        "[permissions]
write = true
",
        KEEPS,
    ) else {
        return;
    };
    rig.state.add_entity(Entity::Line {
        start: Point::new(0.0, 0.0),
        end: Point::new(5.0, 0.0),
    });
    let id = rig.state.session().document().objects()[0].id;
    assert_eq!(id.0, 0, "the script names the first object by its id");
    rig.type_command("TAG");
    rig.answer_points(&[Point::new(0.0, 0.0)]);
    let owner = "plug";
    let kept = |rig: &Rig| {
        rig.state
            .session()
            .document()
            .ext_get(id, owner)
            .map(str::to_owned)
    };
    assert_eq!(kept(&rig).as_deref(), Some(r#"{"n":[1,2],"part":"A-1"}"#));
    rig.state.undo();
    assert_eq!(kept(&rig), None, "undo takes it away");
    rig.state.redo();
    assert!(kept(&rig).is_some(), "redo puts it back");
    rig.type_command("UNTAG");
    rig.answer_points(&[Point::new(0.0, 0.0)]);
    assert_eq!(kept(&rig), None);
}
