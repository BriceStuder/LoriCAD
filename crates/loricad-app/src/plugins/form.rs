//! A plugin's form: a dialog the app draws for a running command, which waits
//! until the user presses a button or closes it. The command's thread opens it
//! here and waits (see `call.rs`); the UI thread shows what is open and sends
//! the answer back (see `app/plugin_form.rs`).

use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Mutex;

use loricad_api::plugin_ops::{FormArgs, PanelItem, FORM_BUTTONS_MAX, LABEL_MAX, PANEL_TITLE_MAX};
use loricad_api::ApiError;
use serde_json::{json, Map, Value};

use super::hub::{check_items, controls, refuse};

/// What the UI shows of the open form.
#[derive(Clone, Debug, PartialEq)]
pub struct FormView {
    /// Tells one form from the next, so a new one starts from its own items.
    pub serial: u64,
    pub title: String,
    pub items: Vec<PanelItem>,
    pub buttons: Vec<String>,
}

/// What the user did: the button pressed (`None` when the form was closed
/// with Esc or the close button) and the items as they were left.
pub struct FormAnswer {
    pub button: Option<usize>,
    pub items: Vec<PanelItem>,
}

#[derive(Default)]
struct Slot {
    serial: u64,
    open: Option<(FormView, Sender<FormAnswer>)>,
}

/// The form a plugin has open: at most one, as a plugin runs one command at a time.
#[derive(Default)]
pub struct FormSlot(Mutex<Slot>);

impl FormSlot {
    fn lock(&self) -> std::sync::MutexGuard<'_, Slot> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Show `args` (already checked) and give the receiver its answer comes on.
    pub fn open(&self, args: FormArgs) -> Receiver<FormAnswer> {
        let (send, receive) = channel();
        let mut slot = self.lock();
        slot.serial += 1;
        let view = FormView {
            serial: slot.serial,
            title: args.title,
            items: args.items,
            buttons: args.buttons,
        };
        slot.open = Some((view, send));
        receive
    }

    pub fn view(&self) -> Option<FormView> {
        self.lock().open.as_ref().map(|(view, _)| view.clone())
    }

    /// The user's answer to form `serial`; ignored when that form is gone.
    pub fn answer(&self, serial: u64, answer: FormAnswer) {
        let mut slot = self.lock();
        if slot.open.as_ref().is_some_and(|(v, _)| v.serial == serial) {
            if let Some((_, send)) = slot.open.take() {
                let _ = send.send(answer);
            }
        }
    }

    /// Take the form down without an answer (the command ended or was cancelled).
    pub fn close(&self) {
        self.lock().open = None;
    }
}

fn has_button(items: &[PanelItem]) -> bool {
    items.iter().any(|i| match i {
        PanelItem::Button { .. } => true,
        PanelItem::Row { items } => has_button(items),
        _ => false,
    })
}

/// Check a form and fill in its default buttons.
pub fn check(mut args: FormArgs) -> Result<FormArgs, ApiError> {
    args.title = args.title.trim().to_string();
    if args.title.is_empty() || args.title.chars().count() > PANEL_TITLE_MAX {
        return Err(refuse(format!(
            "A title is 1 to {PANEL_TITLE_MAX} characters."
        )));
    }
    if args.items.is_empty() || has_button(&args.items) {
        return Err(refuse(
            "A form needs at least one item, and its buttons are given as `buttons`, not as items.",
        ));
    }
    if args.buttons.is_empty() {
        args.buttons = vec!["OK".into(), "Cancel".into()];
    }
    let label_ok = |l: &String| !l.trim().is_empty() && l.chars().count() <= LABEL_MAX;
    if args.buttons.len() > FORM_BUTTONS_MAX || !args.buttons.iter().all(label_ok) {
        return Err(refuse(format!(
            "A form has 1 to {FORM_BUTTONS_MAX} buttons of 1 to {LABEL_MAX} characters."
        )));
    }
    check_items(&mut args.items)?;
    Ok(args)
}

/// What the plugin is told: the button's label (`null` when the form was
/// closed) and every control's value by id.
pub fn result(buttons: &[String], answer: &FormAnswer) -> Value {
    let values: Map<String, Value> = controls(&answer.items)
        .into_iter()
        .map(|(id, value)| (id.to_string(), value))
        .collect();
    let button = answer.button.and_then(|i| buttons.get(i));
    json!({ "button": button, "values": values })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(items: Vec<PanelItem>) -> FormArgs {
        FormArgs {
            call_id: 1,
            title: "Settings".into(),
            items,
            buttons: Vec::new(),
        }
    }

    fn checkbox() -> PanelItem {
        PanelItem::Checkbox {
            id: "on".into(),
            label: "Switched on".into(),
            value: false,
        }
    }

    #[test]
    fn a_form_gets_ok_and_cancel_unless_it_names_its_buttons() {
        let args = check(form(vec![checkbox()])).unwrap();
        assert_eq!(args.buttons, ["OK", "Cancel"]);
        let mut own = form(vec![checkbox()]);
        own.buttons = vec!["Go".into()];
        assert_eq!(check(own).unwrap().buttons, ["Go"]);
    }

    #[test]
    fn an_empty_form_a_button_item_or_too_many_buttons_are_refused() {
        assert!(check(form(Vec::new())).is_err());
        let button = PanelItem::Button {
            id: "b".into(),
            label: "Go".into(),
        };
        assert!(check(form(vec![button.clone()])).is_err());
        assert!(check(form(vec![PanelItem::Row {
            items: vec![button]
        }]))
        .is_err());
        let mut many = form(vec![checkbox()]);
        many.buttons = (0..5).map(|i| format!("B{i}")).collect();
        assert!(check(many).is_err());
    }

    #[test]
    fn the_answer_names_the_button_and_every_value() {
        let slot = FormSlot::default();
        let args = check(form(vec![checkbox()])).unwrap();
        let buttons = args.buttons.clone();
        let receive = slot.open(args);
        let view = slot.view().unwrap();
        let mut items = view.items.clone();
        if let PanelItem::Checkbox { value, .. } = &mut items[0] {
            *value = true;
        }
        // An answer to another form is ignored.
        slot.answer(
            view.serial + 1,
            FormAnswer {
                button: Some(0),
                items: items.clone(),
            },
        );
        assert!(slot.view().is_some());
        slot.answer(
            view.serial,
            FormAnswer {
                button: Some(0),
                items,
            },
        );
        let answer = receive.recv().unwrap();
        assert_eq!(
            result(&buttons, &answer),
            json!({ "button": "OK", "values": { "on": true } })
        );
        assert!(slot.view().is_none());
    }

    #[test]
    fn closing_the_form_answers_with_no_button() {
        let answer = FormAnswer {
            button: None,
            items: vec![checkbox()],
        };
        let said = result(&["OK".into()], &answer);
        assert_eq!(said["button"], Value::Null);
    }
}
