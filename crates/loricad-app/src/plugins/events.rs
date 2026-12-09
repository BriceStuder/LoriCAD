//! Telling plugins what happens in the app. Nothing in the app announces
//! events, so each frame the watcher compares what is on screen with what it
//! saw last time and tells the plugins that subscribed about the difference.
//! It looks at nothing while no plugin is listening, and its first look after
//! one starts listening only sets the baseline, so a plugin is never told
//! about what was already there.

use std::collections::{BTreeSet, HashMap};

use loricad_core::EntityId;
use serde_json::json;

use super::hub::Hub;
use crate::automation::document_id;
use crate::state::AppState;

/// What was on screen: enough to tell what changed.
#[derive(Clone, Default, PartialEq)]
struct Snapshot {
    /// Open drawings by their uid, with their titles.
    docs: Vec<(u64, String)>,
    /// The drawing in view, if any.
    active: Option<u64>,
    /// Whether each drawing has unsaved changes.
    modified: HashMap<u64, bool>,
    /// The selection of the drawing in view.
    selection: BTreeSet<EntityId>,
    /// The command running now.
    command: Option<String>,
}

fn look(state: &AppState) -> Snapshot {
    let shown: Vec<_> = state.docs.iter().filter(|d| !d.placeholder).collect();
    let active = (!state.home)
        .then(|| state.docs.get(state.active))
        .flatten()
        .filter(|d| !d.placeholder);
    Snapshot {
        docs: shown.iter().map(|d| (d.uid, d.title.clone())).collect(),
        active: active.map(|d| d.uid),
        modified: shown.iter().map(|d| (d.uid, d.is_modified())).collect(),
        selection: active.map(|d| d.selection.clone()).unwrap_or_default(),
        command: state.runner.as_ref().map(|r| r.name().to_owned()),
    }
}

#[derive(Default)]
pub struct Watcher {
    seen: Option<Snapshot>,
}

impl Watcher {
    /// Look, and tell `hub`'s listeners what changed since the last look.
    pub fn update(&mut self, state: &AppState, instance: &str, hub: &Hub) {
        if !hub.has_listeners() {
            self.seen = None;
            return;
        }
        let now = look(state);
        if let Some(before) = self.seen.replace(now.clone()) {
            if before != now {
                tell(&before, &now, instance, hub);
            }
        }
    }
}

fn tell(before: &Snapshot, now: &Snapshot, instance: &str, hub: &Hub) {
    let id = |uid: u64| document_id(instance, uid);
    for (uid, title) in &now.docs {
        if !before.docs.iter().any(|(u, _)| u == uid) {
            hub.publish(
                "document.opened",
                &json!({ "document_id": id(*uid), "title": title }),
            );
        }
    }
    for (uid, _) in &before.docs {
        if !now.docs.iter().any(|(u, _)| u == uid) {
            hub.publish("document.closed", &json!({ "document_id": id(*uid) }));
        }
    }
    if before.active != now.active {
        if let Some(uid) = now.active {
            hub.publish("document.activated", &json!({ "document_id": id(uid) }));
        }
    }
    for (uid, modified) in &before.modified {
        if *modified && now.modified.get(uid) == Some(&false) {
            hub.publish("document.saved", &json!({ "document_id": id(*uid) }));
        }
    }
    if before.active == now.active && before.selection != now.selection {
        if let Some(uid) = now.active {
            hub.publish(
                "selection.changed",
                &json!({ "document_id": id(uid), "count": now.selection.len() }),
            );
        }
    }
    if before.command != now.command {
        if let Some(name) = &before.command {
            hub.publish("command.ended", &json!({ "name": name }));
        }
        if let Some(name) = &now.command {
            hub.publish("command.started", &json!({ "name": name }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::port::{Next, Port};
    use std::sync::Arc;
    use std::time::Duration;

    fn names(port: &Port) -> Vec<String> {
        let mut heard = Vec::new();
        while let Some(Next::Event(e)) = port.next(Duration::from_millis(1)) {
            heard.push(e.name.to_string());
        }
        heard
    }

    #[test]
    fn a_listener_hears_what_changed_and_nothing_before_it_listened() {
        let mut state = AppState::new();
        let hub = Hub::default();
        let port = Arc::new(Port::new("p", "P", false).reading(true));
        let mut watcher = Watcher::default();
        watcher.update(&state, "inst", &hub);
        hub.subscribe(
            &port,
            &[
                "document.opened".to_string(),
                "document.closed".to_string(),
                "document.activated".to_string(),
                "selection.changed".to_string(),
                "command.started".to_string(),
                "command.ended".to_string(),
            ],
        )
        .unwrap();
        // The first look after subscribing is the baseline.
        watcher.update(&state, "inst", &hub);
        assert!(names(&port).is_empty());

        state.new_document();
        watcher.update(&state, "inst", &hub);
        let heard = names(&port);
        assert!(heard.contains(&"document.opened".to_string()), "{heard:?}");

        state.start_command("TEST", |_ed| Ok(()));
        watcher.update(&state, "inst", &hub);
        state.settle_command();
        watcher.update(&state, "inst", &hub);
        let heard = names(&port);
        assert!(heard.contains(&"command.started".to_string()), "{heard:?}");
        assert!(heard.contains(&"command.ended".to_string()), "{heard:?}");
    }

    #[test]
    fn a_plugin_that_may_not_read_cannot_subscribe_and_a_bad_name_is_refused() {
        let hub = Hub::default();
        let blind = Arc::new(Port::new("a", "A", false));
        assert!(hub
            .subscribe(&blind, &["document.opened".to_string()])
            .is_err());
        let port = Arc::new(Port::new("b", "B", false).reading(true));
        assert!(hub.subscribe(&port, &["nonsense".to_string()]).is_err());
        assert!(!hub.has_listeners());
        hub.subscribe(&port, &["document.opened".to_string()])
            .unwrap();
        assert!(hub.has_listeners());
        hub.remove_port("b");
        assert!(!hub.has_listeners());
    }
}
