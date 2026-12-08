//! Which commands the running plugins have registered. The command line looks
//! a typed name up here when it is not a built-in one.

use std::sync::{Arc, Mutex};

use loricad_api::plugin_ops::{
    PanelItem, PanelSetArgs, COMMANDS_MAX, EVENTS, LABEL_MAX, NAME_MAX, PANELS_MAX, PANEL_ID_MAX,
    PANEL_ITEMS_MAX, PANEL_TEXT_MAX, PANEL_TITLE_MAX,
};
use loricad_api::{ApiError, ErrorCode};

use super::port::Port;

/// A command a plugin registered.
#[derive(Clone)]
pub struct Registered {
    /// In capitals, as it is typed.
    pub name: String,
    /// Names the undo step. Kept for the rest of the run: a name for an undo
    /// step has to live as long as the history, and only a handful are made.
    pub label: &'static str,
    /// What its ribbon button reports when clicked (`plugin:` and the name).
    pub id: &'static str,
    /// The plugin's name, as the title of its ribbon panel.
    pub plugin: &'static str,
    pub port: Arc<Port>,
}

/// A panel a plugin put in the Plugin Panels dock tab.
#[derive(Clone)]
pub struct PanelState {
    pub port: Arc<Port>,
    /// The plugin's name for it.
    pub id: String,
    pub title: String,
    pub items: Vec<PanelItem>,
}

#[derive(Default)]
pub struct Hub {
    panels: Mutex<Vec<PanelState>>,
    /// Set when a panel the app has not shown before appears, so the dock tab
    /// can open by itself the first time.
    new_panel: std::sync::atomic::AtomicBool,
    commands: Mutex<Vec<Registered>>,
    /// Plugins that asked to hear about events.
    listeners: Mutex<Vec<Arc<Port>>>,
    /// Text the ribbon needs for the rest of the run, kept once each however
    /// often a plugin starts again.
    kept: Mutex<std::collections::HashSet<&'static str>>,
}

fn refuse(message: impl Into<String>) -> ApiError {
    ApiError::new(ErrorCode::InvalidArguments, message)
}

/// A command name in capitals, or why it cannot be one.
pub fn clean_name(name: &str) -> Result<String, ApiError> {
    let name = name.trim().to_uppercase();
    let mut chars = name.chars();
    let valid = matches!(chars.next(), Some(c) if c.is_ascii_uppercase())
        && name.len() <= NAME_MAX
        && chars.all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '-' || c == '_');
    if valid {
        Ok(name)
    } else {
        Err(refuse(format!(
            "A command name is 1 to {NAME_MAX} letters, digits, - or _, starting with a letter."
        )))
    }
}

impl Hub {
    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<Registered>> {
        self.commands.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Register `name` for `port`, or change its label when the same plugin
    /// registers it again. A name another plugin has is refused.
    pub fn register(&self, port: &Arc<Port>, name: &str, label: &str) -> Result<String, ApiError> {
        let name = clean_name(name)?;
        let label = label.trim();
        if label.is_empty() || label.chars().count() > LABEL_MAX {
            return Err(refuse(format!("A label is 1 to {LABEL_MAX} characters.")));
        }
        let mut commands = self.lock();
        let mine = commands.iter().filter(|c| c.port.id == port.id).count();
        if let Some(taken) = commands
            .iter()
            .find(|c| c.name == name && c.port.id != port.id)
        {
            return Err(refuse(format!(
                "The name {name} is already used by the plugin {}.",
                taken.port.name
            )));
        }
        let known = commands
            .iter()
            .position(|c| c.name == name && c.port.id == port.id);
        if known.is_none() && mine >= COMMANDS_MAX {
            return Err(refuse(format!(
                "A plugin may register at most {COMMANDS_MAX} commands."
            )));
        }
        let entry = Registered {
            name: name.clone(),
            label: self.keep(label),
            id: self.keep(&format!("plugin:{name}")),
            plugin: self.keep(&port.name),
            port: Arc::clone(port),
        };
        match known {
            Some(i) => commands[i] = entry,
            None => commands.push(entry),
        }
        Ok(name)
    }

    /// `text` for the rest of the run: the same copy each time it is asked for.
    fn keep(&self, text: &str) -> &'static str {
        let mut kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(have) = kept.get(text) {
            return have;
        }
        let text: &'static str = Box::leak(text.to_owned().into_boxed_str());
        kept.insert(text);
        text
    }

    /// Every registered command, in the order they were registered.
    pub fn all(&self) -> Vec<Registered> {
        self.lock().clone()
    }

    /// The command the user typed, if a running plugin registered it.
    pub fn find(&self, typed: &str) -> Option<Registered> {
        let typed = typed.trim().trim_start_matches('_').to_uppercase();
        self.lock().iter().find(|c| c.name == typed).cloned()
    }

    /// A plugin stopped: its commands go, and it hears nothing more.
    pub fn remove_port(&self, id: &str) {
        self.lock().retain(|c| c.port.id != id);
        self.listeners().retain(|p| p.id != id);
        self.panel_list().retain(|p| p.port.id != id);
    }

    fn panel_list(&self) -> std::sync::MutexGuard<'_, Vec<PanelState>> {
        self.panels.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Show or replace the panel `args.panel` of `port`.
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
        if args.items.len() > PANEL_ITEMS_MAX {
            return Err(refuse(format!(
                "A panel has at most {PANEL_ITEMS_MAX} items."
            )));
        }
        for item in &args.items {
            let too_long = |t: &str| t.chars().count() > PANEL_TEXT_MAX;
            let bad = match item {
                PanelItem::Heading { text } | PanelItem::Text { text } => too_long(text),
                PanelItem::Button { id, label } => {
                    id.is_empty()
                        || id.chars().count() > PANEL_ID_MAX
                        || label.is_empty()
                        || label.chars().count() > LABEL_MAX
                }
                PanelItem::Separator => false,
            };
            if bad {
                return Err(refuse(format!(
                    "An item is too long or empty (text up to {PANEL_TEXT_MAX} characters, buttons need an id up to {PANEL_ID_MAX} and a label up to {LABEL_MAX})."
                )));
            }
        }
        let mut panels = self.panel_list();
        let known = panels
            .iter()
            .position(|p| p.id == id && p.port.id == port.id);
        if known.is_none() && panels.iter().filter(|p| p.port.id == port.id).count() >= PANELS_MAX {
            return Err(refuse(format!(
                "A plugin may have at most {PANELS_MAX} panels."
            )));
        }
        let state = PanelState {
            port: Arc::clone(port),
            id,
            title,
            items: args.items,
        };
        match known {
            Some(i) => panels[i] = state,
            None => {
                panels.push(state);
                self.new_panel
                    .store(true, std::sync::atomic::Ordering::Relaxed);
            }
        }
        Ok(())
    }

    /// Take the panel away (nothing happens if there is none).
    pub fn panel_remove(&self, port: &Arc<Port>, id: &str) {
        self.panel_list()
            .retain(|p| !(p.port.id == port.id && p.id == id));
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

    fn listeners(&self) -> std::sync::MutexGuard<'_, Vec<Arc<Port>>> {
        self.listeners.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Let `port` hear about `names` (replacing what it asked for before).
    /// Only a plugin that may read is told about drawings, and only the
    /// events there are.
    pub fn subscribe(&self, port: &Arc<Port>, names: &[String]) -> Result<(), ApiError> {
        if !port.can_read {
            return Err(ApiError::new(
                ErrorCode::ScopeDenied,
                "This plugin did not ask to read drawings (permissions.read in plugin.toml), so it cannot hear about them.",
            ));
        }
        if let Some(bad) = names.iter().find(|n| !EVENTS.contains(&n.as_str())) {
            return Err(refuse(format!(
                "There is no event called \"{bad}\". The events are {}.",
                EVENTS.join(", ")
            )));
        }
        port.subscribe(names.to_vec());
        let mut listeners = self.listeners();
        listeners.retain(|p| p.id != port.id);
        if !names.is_empty() {
            listeners.push(Arc::clone(port));
        }
        Ok(())
    }

    /// Whether any plugin is listening, so the app can skip looking.
    pub fn has_listeners(&self) -> bool {
        !self.listeners().is_empty()
    }

    /// Tell every plugin that subscribed to `name`.
    pub fn publish(&self, name: &'static str, data: &serde_json::Value) {
        for port in self.listeners().iter() {
            port.publish(name, data);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn port(id: &str) -> Arc<Port> {
        Arc::new(Port::new(id, id, true))
    }

    #[test]
    fn a_registered_command_is_found_by_any_case_and_leaves_with_its_plugin() {
        let hub = Hub::default();
        let p = port("a");
        assert_eq!(hub.register(&p, "hello", "Say hello").unwrap(), "HELLO");
        assert_eq!(hub.find("Hello").unwrap().label, "Say hello");
        assert_eq!(hub.find("_hello").unwrap().name, "HELLO");
        hub.remove_port("a");
        assert!(hub.find("HELLO").is_none());
    }

    #[test]
    fn the_same_plugin_may_change_a_label_but_another_may_not_take_the_name() {
        let hub = Hub::default();
        let (a, b) = (port("a"), port("b"));
        hub.register(&a, "go", "One").unwrap();
        hub.register(&a, "GO", "Two").unwrap();
        assert_eq!(hub.find("go").unwrap().label, "Two");
        assert!(hub.register(&b, "go", "Mine").is_err());
    }

    #[test]
    fn bad_names_and_labels_and_too_many_commands_are_refused() {
        let hub = Hub::default();
        let p = port("a");
        for name in ["", "1x", "a b", "a/b", &"a".repeat(33)] {
            assert!(hub.register(&p, name, "L").is_err(), "{name:?}");
        }
        assert!(hub.register(&p, "ok", "").is_err());
        assert!(hub.register(&p, "ok", &"x".repeat(41)).is_err());
        for n in 0..COMMANDS_MAX {
            hub.register(&p, &format!("c{n}"), "L").unwrap();
        }
        assert!(hub.register(&p, "one-too-many", "L").is_err());
        assert!(hub.register(&p, "c0", "again").is_ok());
    }

    #[test]
    fn panels_are_checked_replaced_and_removed_with_their_plugin() {
        use loricad_api::plugin_ops::{PanelItem, PanelSetArgs, PANELS_MAX};
        let hub = Hub::default();
        let p = port("a");
        let set = |id: &str, title: &str, items: Vec<PanelItem>| {
            hub.panel_set(
                &p,
                PanelSetArgs {
                    panel: id.into(),
                    title: title.into(),
                    items,
                },
            )
        };
        let text = |t: &str| PanelItem::Text { text: t.into() };
        assert!(set("", "T", vec![]).is_err());
        assert!(set("a b", "T", vec![]).is_err());
        assert!(set("ok", "", vec![]).is_err());
        assert!(set(
            "ok",
            "T",
            vec![PanelItem::Button {
                id: "".into(),
                label: "x".into()
            }]
        )
        .is_err());
        assert!(set("ok", "T", vec![text(&"x".repeat(2001))]).is_err());
        set("one", "One", vec![text("a")]).unwrap();
        set("one", "One again", vec![text("b"), PanelItem::Separator]).unwrap();
        assert_eq!(hub.panels().len(), 1);
        assert_eq!(hub.panels()[0].title, "One again");
        for n in 1..PANELS_MAX {
            set(&format!("p{n}"), "T", vec![]).unwrap();
        }
        assert!(set("one-too-many", "T", vec![]).is_err());
        hub.panel_remove(&p, "p1");
        set("one-too-many", "T", vec![]).unwrap();
        hub.remove_port("a");
        assert!(hub.panels().is_empty());
    }
}
