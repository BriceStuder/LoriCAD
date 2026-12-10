//! The panels plugins put in the Plugin Panels dock tab: checking what a plugin
//! sends, keeping what the user has typed or chosen, and telling the plugin.

use std::sync::{Arc, MutexGuard};

use loricad_api::plugin_ops::{
    PanelItem, PanelSetArgs, LABEL_MAX, PANELS_MAX, PANEL_ID_MAX, PANEL_ITEMS_MAX,
    PANEL_OPTIONS_MAX, PANEL_ROW_MAX, PANEL_TEXT_MAX, PANEL_TITLE_MAX,
};
use loricad_api::ApiError;
use serde_json::{json, Value};

use super::{refuse, Hub};
use crate::plugins::port::Port;

/// A panel a plugin put in the Plugin Panels dock tab.
#[derive(Clone)]
pub struct PanelState {
    pub port: Arc<Port>,
    /// The plugin's name for it.
    pub id: String,
    pub title: String,
    /// What is shown now: the plugin's items with the user's changes in the
    /// controls' values.
    pub items: Vec<PanelItem>,
    /// Whether it has a dock tab of its own.
    pub tab: bool,
    /// Whether it is a window of its own, and whether that window is open.
    pub window: bool,
    pub open: bool,
    /// What the plugin last said each control's value was, by control id, to
    /// tell a changed value from one it merely sent again.
    declared: Vec<(String, Value)>,
}

/// The id and value of a control (not of a button), or `None` for other items.
fn control(item: &PanelItem) -> Option<(&str, Value)> {
    Some(match item {
        PanelItem::Checkbox { id, value, .. } => (id, json!(value)),
        PanelItem::TextInput { id, value, .. } | PanelItem::Dropdown { id, value, .. } => {
            (id, json!(value))
        }
        PanelItem::Number { id, value, .. } | PanelItem::Slider { id, value, .. } => {
            (id, json!(value))
        }
        _ => return None,
    })
}

/// Every control in `items`, rows included.
pub(in crate::plugins) fn controls(items: &[PanelItem]) -> Vec<(&str, Value)> {
    let mut found = Vec::new();
    for item in items {
        match item {
            PanelItem::Row { items } => found.extend(controls(items)),
            other => found.extend(control(other)),
        }
    }
    found
}

/// The control `id` in `items`, rows included.
fn control_mut<'a>(items: &'a mut [PanelItem], id: &str) -> Option<&'a mut PanelItem> {
    for item in items {
        if let PanelItem::Row { items } = item {
            if let Some(found) = control_mut(items, id) {
                return Some(found);
            }
        } else if control(item).is_some_and(|(own, _)| own == id) {
            return Some(item);
        }
    }
    None
}

/// Put `value` in the control, if it is of the control's kind and allowed.
fn assign(item: &mut PanelItem, value: &Value) -> Result<(), ApiError> {
    let wrong = || refuse("That value does not suit the control.");
    match item {
        PanelItem::Checkbox { value: v, .. } => *v = value.as_bool().ok_or_else(wrong)?,
        PanelItem::TextInput { value: v, .. } => {
            let text = value.as_str().ok_or_else(wrong)?;
            if text.chars().count() > PANEL_TEXT_MAX {
                return Err(wrong());
            }
            *v = text.to_string();
        }
        PanelItem::Dropdown {
            value: v, options, ..
        } => {
            let text = value.as_str().ok_or_else(wrong)?;
            if !options.iter().any(|o| o == text) {
                return Err(wrong());
            }
            *v = text.to_string();
        }
        PanelItem::Number {
            value: v, min, max, ..
        } => {
            let n = value.as_f64().filter(|n| n.is_finite()).ok_or_else(wrong)?;
            *v = n.clamp(min.unwrap_or(f64::MIN), max.unwrap_or(f64::MAX));
        }
        PanelItem::Slider {
            value: v, min, max, ..
        } => {
            let n = value.as_f64().filter(|n| n.is_finite()).ok_or_else(wrong)?;
            *v = n.clamp(*min, *max);
        }
        _ => return Err(wrong()),
    }
    Ok(())
}

/// Why `item` cannot be shown, if it cannot. `in_row` is whether it is inside a row.
fn problem(item: &PanelItem, in_row: bool) -> Option<String> {
    let text_ok = |t: &str| t.chars().count() <= PANEL_TEXT_MAX;
    let id_ok = |i: &str| !i.is_empty() && i.chars().count() <= PANEL_ID_MAX;
    let label_ok = |l: &str| !l.is_empty() && l.chars().count() <= LABEL_MAX;
    let finite = |n: f64| n.is_finite();
    let bad = match item {
        PanelItem::Heading { text } | PanelItem::Text { text } => !text_ok(text),
        PanelItem::Separator => false,
        PanelItem::Value { label, text } => !text_ok(label) || !text_ok(text),
        PanelItem::Progress { label, fraction } => !text_ok(label) || !finite(*fraction),
        PanelItem::Button { id, label } => !id_ok(id) || !label_ok(label),
        PanelItem::Checkbox { id, label, .. } => !id_ok(id) || !label_ok(label),
        PanelItem::TextInput { id, label, value } => {
            !id_ok(id) || !label_ok(label) || !text_ok(value)
        }
        PanelItem::Number {
            id,
            label,
            value,
            min,
            max,
        } => {
            !id_ok(id)
                || !label_ok(label)
                || !finite(*value)
                || min.is_some_and(|n| !finite(n))
                || max.is_some_and(|n| !finite(n))
                || min.zip(*max).is_some_and(|(lo, hi)| lo > hi)
        }
        PanelItem::Slider {
            id,
            label,
            value,
            min,
            max,
        } => {
            !id_ok(id)
                || !label_ok(label)
                || !(finite(*value) && finite(*min) && finite(*max))
                || min >= max
        }
        PanelItem::Dropdown {
            id,
            label,
            options,
            value,
        } => {
            !id_ok(id)
                || !label_ok(label)
                || options.is_empty()
                || options.len() > PANEL_OPTIONS_MAX
                || options.iter().any(|o| o.is_empty() || !text_ok(o))
                || !(value.is_empty() || options.contains(value))
        }
        PanelItem::Row { items } => {
            if in_row || items.is_empty() || items.len() > PANEL_ROW_MAX {
                return Some(format!(
                    "A row holds 1 to {PANEL_ROW_MAX} controls and no other row."
                ));
            }
            return items.iter().find_map(|i| problem(i, true));
        }
    };
    bad.then(|| {
        format!(
            "An item is empty, too long or out of range (text up to {PANEL_TEXT_MAX} characters, ids up to {PANEL_ID_MAX}, labels up to {LABEL_MAX}, a slider's min below its max, at most {PANEL_OPTIONS_MAX} dropdown choices)."
        )
    })
}

/// Every item including those in rows.
fn count(items: &[PanelItem]) -> usize {
    items
        .iter()
        .map(|i| match i {
            PanelItem::Row { items } => 1 + items.len(),
            _ => 1,
        })
        .sum()
}

/// A dropdown with no value yet shows its first choice.
fn settle(items: &mut [PanelItem]) {
    for item in items {
        match item {
            PanelItem::Dropdown { value, options, .. } if value.is_empty() => {
                if let Some(first) = options.first() {
                    value.clone_from(first);
                }
            }
            PanelItem::Number {
                value, min, max, ..
            } => *value = value.clamp(min.unwrap_or(f64::MIN), max.unwrap_or(f64::MAX)),
            PanelItem::Slider {
                value, min, max, ..
            } => *value = value.clamp(*min, *max),
            PanelItem::Row { items } => settle(items),
            _ => {}
        }
    }
}

/// Check the items of a panel or a form and settle their values; the
/// controls' ids with the values they were sent with.
pub(in crate::plugins) fn check_items(
    items: &mut [PanelItem],
) -> Result<Vec<(String, Value)>, ApiError> {
    if count(items) > PANEL_ITEMS_MAX {
        return Err(refuse(format!(
            "A panel has at most {PANEL_ITEMS_MAX} items."
        )));
    }
    if let Some(why) = items.iter().find_map(|i| problem(i, false)) {
        return Err(refuse(why));
    }
    settle(items);
    let declared: Vec<(String, Value)> = controls(items)
        .into_iter()
        .map(|(i, v)| (i.to_string(), v))
        .collect();
    let mut seen = std::collections::HashSet::new();
    if !declared.iter().all(|(i, _)| seen.insert(i.as_str())) {
        return Err(refuse("Two controls in a panel have the same id."));
    }
    Ok(declared)
}

impl Hub {
    pub(in crate::plugins) fn panel_list(&self) -> MutexGuard<'_, Vec<PanelState>> {
        self.panels.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Show or replace the panel `args.panel` of `port`. A control keeps what
    /// the user made of it when the plugin sends the same value it sent before;
    /// a different value from the plugin replaces it.
    pub fn panel_set(&self, port: &Arc<Port>, args: PanelSetArgs) -> Result<(), ApiError> {
        let id = args.panel.trim().to_string();
        let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
        if id.is_empty() || id.chars().count() > PANEL_ID_MAX || !id.chars().all(plain) {
            return Err(refuse(format!(
                "A panel id is 1 to {PANEL_ID_MAX} letters, digits, - or _."
            )));
        }
        let title = args.title.trim().to_string();
        if title.is_empty() || title.chars().count() > PANEL_TITLE_MAX {
            return Err(refuse(format!(
                "A title is 1 to {PANEL_TITLE_MAX} characters."
            )));
        }
        if args.tab && args.window {
            return Err(refuse("A panel is a tab or a window, not both."));
        }
        let mut items = args.items;
        let declared = check_items(&mut items)?;
        let id_copy = id.clone();
        let mut panels = self.panel_list();
        let known = panels
            .iter()
            .position(|p| p.id == id && p.port.id == port.id);
        if known.is_none() && panels.iter().filter(|p| p.port.id == port.id).count() >= PANELS_MAX {
            return Err(refuse(format!(
                "A plugin may have at most {PANELS_MAX} panels."
            )));
        }
        if let Some(old) = known.map(|i| &panels[i]) {
            for (control_id, now) in &declared {
                let before = old.declared.iter().find(|(i, _)| i == control_id);
                if before.is_some_and(|(_, said)| said == now) {
                    let kept = controls(&old.items)
                        .into_iter()
                        .find(|(i, _)| i == control_id)
                        .map(|(_, v)| v);
                    if let (Some(kept), Some(item)) = (kept, control_mut(&mut items, control_id)) {
                        let _ = assign(item, &kept);
                    }
                }
            }
        }
        // A window the user closed stays closed when the plugin refreshes it.
        let open = !known.is_some_and(|i| panels[i].window && !panels[i].open);
        let state = PanelState {
            port: Arc::clone(port),
            id,
            title,
            items,
            tab: args.tab,
            window: args.window,
            open,
            declared,
        };
        let wants_tab = args.tab && !known.is_some_and(|i| panels[i].tab);
        match known {
            Some(i) => panels[i] = state,
            None => {
                // A window of its own does not open the shared tab.
                let shared = !args.window;
                panels.push(state);
                if shared {
                    self.new_panel
                        .store(true, std::sync::atomic::Ordering::Relaxed);
                }
            }
        }
        if wants_tab {
            self.tab_list(&self.new_tabs)
                .push((port.id.clone(), id_copy));
        }
        Ok(())
    }

    /// The user changed control `item` of `port`'s panel `panel` to `value`:
    /// keep it and tell the plugin. Nothing happens if the panel or control is
    /// gone or the value does not suit it.
    pub fn panel_edit(&self, port: &Arc<Port>, panel: &str, item: &str, value: &Value) {
        let mut panels = self.panel_list();
        let Some(state) = panels
            .iter_mut()
            .find(|p| p.id == panel && p.port.id == port.id)
        else {
            return;
        };
        let Some(target) = control_mut(&mut state.items, item) else {
            return;
        };
        if assign(target, value).is_err() {
            return;
        }
        let Some((_, now)) = control(target) else {
            return;
        };
        drop(panels);
        port.publish(
            "panel.changed",
            &json!({ "panel": panel, "item": item, "value": now }),
        );
    }

    /// Take the panel away (nothing happens if there is none).
    pub fn panel_remove(&self, port: &Arc<Port>, id: &str) {
        let mut panels = self.panel_list();
        let had_tab = panels
            .iter()
            .any(|p| p.port.id == port.id && p.id == id && p.tab);
        panels.retain(|p| !(p.port.id == port.id && p.id == id));
        drop(panels);
        if had_tab {
            self.tab_list(&self.removed_tabs)
                .push((port.id.clone(), id.to_string()));
        }
    }

    /// The panel `panel` of plugin `plugin`, if it is up now.
    pub fn panel(&self, plugin: &str, panel: &str) -> Option<PanelState> {
        self.panel_list()
            .iter()
            .find(|p| p.port.id == plugin && p.id == panel)
            .cloned()
    }

    /// The panels now, in the order they were first shown.
    pub fn panels(&self) -> Vec<PanelState> {
        self.panel_list().clone()
    }

    /// Whether a new panel appeared since this was last asked.
    pub fn take_new_panel(&self) -> bool {
        self.new_panel
            .swap(false, std::sync::atomic::Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use loricad_api::plugin_ops::PANELS_MAX;

    use super::*;
    use crate::plugins::port::Next;

    fn port(id: &str) -> Arc<Port> {
        Arc::new(Port::new(id, id, true))
    }

    fn set(hub: &Hub, p: &Arc<Port>, id: &str, title: &str, items: Vec<PanelItem>) -> bool {
        hub.panel_set(
            p,
            PanelSetArgs {
                panel: id.into(),
                title: title.into(),
                items,
                tab: false,
                window: false,
            },
        )
        .is_ok()
    }

    fn text(t: &str) -> PanelItem {
        PanelItem::Text { text: t.into() }
    }

    fn check(id: &str, value: bool) -> PanelItem {
        PanelItem::Checkbox {
            id: id.into(),
            label: "L".into(),
            value,
        }
    }

    fn input(id: &str, value: &str) -> PanelItem {
        PanelItem::TextInput {
            id: id.into(),
            label: "L".into(),
            value: value.into(),
        }
    }

    fn value_of(hub: &Hub, id: &str) -> Value {
        let panels = hub.panels();
        controls(&panels[0].items)
            .into_iter()
            .find(|(i, _)| *i == id)
            .unwrap()
            .1
    }

    #[test]
    fn panels_are_checked_replaced_and_removed_with_their_plugin() {
        let hub = Hub::default();
        let p = port("a");
        let button = |id: &str| PanelItem::Button {
            id: id.into(),
            label: "x".into(),
        };
        assert!(!set(&hub, &p, "", "T", vec![]));
        assert!(!set(&hub, &p, "a b", "T", vec![]));
        assert!(!set(&hub, &p, "ok", "", vec![]));
        assert!(!set(&hub, &p, "ok", "T", vec![button("")]));
        assert!(!set(&hub, &p, "ok", "T", vec![text(&"x".repeat(2001))]));
        assert!(set(&hub, &p, "one", "One", vec![text("a")]));
        assert!(set(
            &hub,
            &p,
            "one",
            "One again",
            vec![text("b"), PanelItem::Separator]
        ));
        assert_eq!(hub.panels().len(), 1);
        assert_eq!(hub.panels()[0].title, "One again");
        for n in 1..PANELS_MAX {
            assert!(set(&hub, &p, &format!("p{n}"), "T", vec![]));
        }
        assert!(!set(&hub, &p, "one-too-many", "T", vec![]));
        hub.panel_remove(&p, "p1");
        assert!(set(&hub, &p, "one-too-many", "T", vec![]));
        hub.remove_port("a");
        assert!(hub.panels().is_empty());
    }

    #[test]
    fn a_window_closed_by_the_user_stays_closed_until_shown_again() {
        let hub = Hub::default();
        let p = port("a");
        let window = |hub: &Hub, window: bool, tab: bool| {
            hub.panel_set(
                &p,
                PanelSetArgs {
                    panel: "w".into(),
                    title: "W".into(),
                    items: vec![],
                    tab,
                    window,
                },
            )
        };
        assert!(window(&hub, true, true).is_err(), "a tab or a window");
        window(&hub, true, false).unwrap();
        assert!(hub.panel("a", "w").unwrap().open);
        hub.panel_close(&p, "w");
        assert!(!hub.panel("a", "w").unwrap().open);
        window(&hub, true, false).unwrap();
        assert!(
            !hub.panel("a", "w").unwrap().open,
            "a refresh keeps it closed"
        );
        hub.panel_show(&p, "w");
        assert!(hub.panel("a", "w").unwrap().open);
        // Closing tells the plugin once, and only for a window.
        p.subscribe(vec!["panel.closed".into()]);
        hub.panel_close(&p, "w");
        hub.panel_close(&p, "w");
        assert!(p.next(std::time::Duration::from_millis(10)).is_some());
        assert!(p.next(std::time::Duration::from_millis(10)).is_none());
    }

    #[test]
    fn a_tabbed_panel_is_announced_once_and_its_removal_is_reported() {
        let hub = Hub::default();
        let p = port("a");
        let tabbed = |hub: &Hub, tab: bool| {
            hub.panel_set(
                &p,
                PanelSetArgs {
                    panel: "t".into(),
                    title: "T".into(),
                    items: vec![],
                    tab,
                    window: false,
                },
            )
            .unwrap()
        };
        tabbed(&hub, false);
        assert!(hub.take_new_tabs().is_empty(), "no tab asked for");
        tabbed(&hub, true);
        assert_eq!(hub.take_new_tabs(), vec![("a".into(), "t".into())]);
        tabbed(&hub, true);
        assert!(hub.take_new_tabs().is_empty(), "told once");
        assert!(hub.panel("a", "t").unwrap().tab);
        assert!(hub.panel("b", "t").is_none());
        hub.panel_remove(&p, "t");
        assert_eq!(hub.take_removed_tabs(), vec![("a".into(), "t".into())]);
        assert!(hub.take_removed_tabs().is_empty());
        // A panel without a tab leaves nothing to report.
        tabbed(&hub, false);
        hub.panel_remove(&p, "t");
        assert!(hub.take_removed_tabs().is_empty());
    }

    #[test]
    fn badly_made_controls_are_refused() {
        let hub = Hub::default();
        let p = port("a");
        let slider = |min: f64, max: f64| PanelItem::Slider {
            id: "s".into(),
            label: "S".into(),
            value: 0.0,
            min,
            max,
        };
        let drop = |options: &[&str], value: &str| PanelItem::Dropdown {
            id: "d".into(),
            label: "D".into(),
            options: options.iter().map(|o| o.to_string()).collect(),
            value: value.into(),
        };
        let row = |items| PanelItem::Row { items };
        assert!(!set(&hub, &p, "x", "T", vec![slider(1.0, 1.0)]));
        assert!(!set(&hub, &p, "x", "T", vec![slider(f64::NAN, 1.0)]));
        assert!(!set(&hub, &p, "x", "T", vec![drop(&[], "")]));
        assert!(!set(&hub, &p, "x", "T", vec![drop(&["a"], "b")]));
        assert!(!set(&hub, &p, "x", "T", vec![check("", true)]));
        assert!(!set(
            &hub,
            &p,
            "x",
            "T",
            vec![check("same", true), input("same", "")]
        ));
        assert!(!set(
            &hub,
            &p,
            "x",
            "T",
            vec![row(vec![row(vec![text("a")])])]
        ));
        assert!(!set(&hub, &p, "x", "T", vec![row(vec![])]));
        assert!(set(&hub, &p, "x", "T", vec![row(vec![check("a", false)])]));
        assert!(set(&hub, &p, "y", "T", vec![drop(&["a", "b"], "")]));
        let panels = hub.panels();
        assert!(matches!(&panels[1].items[0], PanelItem::Dropdown { value, .. } if value == "a"));
    }

    #[test]
    fn an_edit_is_kept_until_the_plugin_sends_a_different_value() {
        let hub = Hub::default();
        let p = port("a");
        assert!(set(
            &hub,
            &p,
            "p",
            "P",
            vec![input("name", "x"), check("on", false)]
        ));
        hub.panel_edit(&p, "p", "name", &json!("typed"));
        hub.panel_edit(&p, "p", "on", &json!(true));
        assert_eq!(value_of(&hub, "name"), json!("typed"));
        // The plugin sends the page again with the values it sent before.
        assert!(set(
            &hub,
            &p,
            "p",
            "P",
            vec![input("name", "x"), check("on", false)]
        ));
        assert_eq!(value_of(&hub, "name"), json!("typed"));
        assert_eq!(value_of(&hub, "on"), json!(true));
        // A different value from the plugin wins.
        assert!(set(
            &hub,
            &p,
            "p",
            "P",
            vec![input("name", "reset"), check("on", false)]
        ));
        assert_eq!(value_of(&hub, "name"), json!("reset"));
        assert_eq!(value_of(&hub, "on"), json!(true));
    }

    #[test]
    fn edits_are_checked_clamped_and_reported_to_a_listening_plugin() {
        let hub = Hub::default();
        let p = port("a");
        let number = PanelItem::Number {
            id: "n".into(),
            label: "N".into(),
            value: 1.0,
            min: Some(0.0),
            max: Some(10.0),
        };
        let choice = PanelItem::Dropdown {
            id: "d".into(),
            label: "D".into(),
            options: vec!["a".into(), "b".into()],
            value: "a".into(),
        };
        assert!(set(
            &hub,
            &p,
            "p",
            "P",
            vec![number, choice, check("c", false)]
        ));
        p.subscribe(vec!["panel.changed".into()]);
        hub.panel_edit(&p, "p", "n", &json!(99));
        assert_eq!(value_of(&hub, "n"), json!(10.0));
        hub.panel_edit(&p, "p", "d", &json!("zzz"));
        assert_eq!(value_of(&hub, "d"), json!("a"));
        hub.panel_edit(&p, "p", "c", &json!("not a bool"));
        assert_eq!(value_of(&hub, "c"), json!(false));
        hub.panel_edit(&p, "p", "d", &json!("b"));
        hub.panel_edit(&p, "gone", "d", &json!("b"));
        hub.panel_edit(&p, "p", "nothing", &json!(1));
        let mut heard = Vec::new();
        while let Some(Next::Event(e)) = p.next(std::time::Duration::from_millis(1)) {
            heard.push((e.name, e.data));
        }
        assert_eq!(
            heard,
            vec![
                (
                    "panel.changed",
                    json!({ "panel": "p", "item": "n", "value": 10.0 })
                ),
                (
                    "panel.changed",
                    json!({ "panel": "p", "item": "d", "value": "b" })
                ),
            ]
        );
    }
}
