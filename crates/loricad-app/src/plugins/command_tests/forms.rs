//! Forms a plugin command opens, with the same rig: the test plays the part
//! of the dialog by answering the form the command is waiting on.

use super::*;
use crate::plugins::form::FormAnswer;

const FORM: &str = r#"
import json
import loricad

@loricad.command("ASKME", "Ask me")
def ask_me(cmd):
    button, values = cmd.form("Settings", [
        loricad.checkbox("on", "Switched on", False),
        loricad.number("size", "How large it is", 2.0, min=0, max=10),
        loricad.dropdown("kind", "Which kind to use", ["a", "b"], "a"),
    ], buttons=["Go", "Stop"])
    with open(loricad.plugin_dir() + "/said.json", "w") as out:
        json.dump({"button": button, "values": values}, out)

loricad.run()
"#;

/// Wait for the form, change it as a user would and press button `button`.
fn answer(rig: &mut Rig, button: Option<usize>) {
    let hub = Arc::clone(&rig.state.automation.plugin_hub);
    let mut found = None;
    let limit = Instant::now() + Duration::from_secs(5);
    while found.is_none() && Instant::now() < limit {
        rig.state.pump_command();
        found = hub.open_form();
        std::thread::sleep(Duration::from_millis(5));
    }
    let said: Vec<String> = rig.state.cmdline.shown_log().collect();
    assert!(found.is_some(), "{said:?}");
    let (port, view) = found.unwrap();
    assert_eq!(view.title, "Settings");
    assert_eq!(view.buttons, ["Go", "Stop"]);
    let mut items = view.items.clone();
    for item in &mut items {
        match item {
            loricad_api::plugin_ops::PanelItem::Checkbox { value, .. } => *value = true,
            loricad_api::plugin_ops::PanelItem::Number { value, .. } => *value = 7.5,
            loricad_api::plugin_ops::PanelItem::Dropdown { value, .. } => *value = "b".into(),
            _ => {}
        }
    }
    port.form.answer(view.serial, FormAnswer { button, items });
    until("the command to end", || {
        rig.state.pump_command();
        !rig.state.command_running()
    });
}

fn said(rig: &Rig) -> serde_json::Value {
    let text = std::fs::read_to_string(rig.root.join("plug/said.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

#[test]
fn a_form_waits_for_the_user_and_the_plugin_hears_the_button_and_the_values() {
    let Some(mut rig) = rig("form", "", FORM) else {
        return;
    };
    rig.type_command("ASKME");
    answer(&mut rig, Some(0));
    assert_eq!(
        said(&rig),
        serde_json::json!({
            "button": "Go",
            "values": { "on": true, "size": 7.5, "kind": "b" }
        })
    );
}

#[test]
fn closing_a_form_tells_the_plugin_no_button_was_pressed() {
    let Some(mut rig) = rig("formclose", "", FORM) else {
        return;
    };
    rig.type_command("ASKME");
    answer(&mut rig, None);
    assert_eq!(said(&rig)["button"], serde_json::Value::Null);
}

#[test]
fn cancelling_the_command_takes_the_form_down() {
    let Some(mut rig) = rig("formcancel", "", FORM) else {
        return;
    };
    rig.type_command("ASKME");
    let hub = Arc::clone(&rig.state.automation.plugin_hub);
    until("the form to open", || {
        rig.state.pump_command();
        hub.open_form().is_some()
    });
    rig.state.cancel_command();
    until("the form to go", || hub.open_form().is_none());
}
