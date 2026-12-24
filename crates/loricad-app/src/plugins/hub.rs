//! Which commands the running plugins have registered. The command line looks
//! a typed name up here when it is not a built-in one.

use std::sync::{Arc, Mutex};

use loricad_api::plugin_ops::{COMMANDS_MAX, EVENTS, LABEL_MAX, NAME_MAX};
use loricad_api::{ApiError, ErrorCode};

use super::port::Port;

mod panel_places;
mod panels;
mod status;
pub use panels::PanelState;
pub(super) use panels::{check_items, controls};
pub use status::StatusItem;

/// A command a plugin registered.
#[derive(Clone)]
pub struct Registered {
    /// In capitals, as it is typed.
    pub name: String,
    /// Names the undo step. Kept for the rest of the run: a name for an undo
    /// step has to live as long as the history, and only a handful are made.
    pub label: &'static str,
    pub port: Arc<Port>,
}

type TabList = Mutex<Vec<(String, String)>>;

#[derive(Default)]
pub struct Hub {
    pub(super) panels: Mutex<Vec<PanelState>>,
    /// Set when a panel the app has not shown before appears, so the dock tab
    /// can open by itself the first time.
    pub(super) new_panel: std::sync::atomic::AtomicBool,
    /// Panels that asked for a dock tab, and ones that had one and went, as
    /// (plugin id, panel id), until the app has dealt with them.
    pub(super) new_tabs: TabList,
    pub(super) removed_tabs: TabList,
    commands: Mutex<Vec<Registered>>,
    /// The status bar items plugins keep.
    status: Mutex<Vec<StatusItem>>,
    /// Ribbon tabs a plugin showed or hid at runtime: (plugin id, tab, visible).
    ribbon_tabs: Mutex<Vec<(String, String, bool)>>,
    /// The aliases and shortcuts the plugins that are on may use.
    bindings: Mutex<super::Bindings>,
    /// The plugins that are running.
    running: Mutex<Vec<Arc<Port>>>,
    /// The connections plugins made, with whose each is.
    grants: Mutex<Vec<(u64, String)>>,
    /// Plugins that asked to hear about events.
    listeners: Mutex<Vec<Arc<Port>>>,
    /// Text the ribbon needs for the rest of the run, kept once each however
    /// often a plugin starts again.
    kept: Mutex<std::collections::HashSet<&'static str>>,
}

pub(super) fn refuse(message: impl Into<String>) -> ApiError {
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
            port: Arc::clone(port),
        };
        match known {
            Some(i) => commands[i] = entry,
            None => commands.push(entry),
        }
        Ok(name)
    }

    /// `text` for the rest of the run: the same copy each time it is asked for.
    pub fn keep_text(&self, text: &str) -> &'static str {
        self.keep(text)
    }

    fn keep(&self, text: &str) -> &'static str {
        let mut kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(have) = kept.get(text) {
            return have;
        }
        let text: &'static str = Box::leak(text.to_owned().into_boxed_str());
        kept.insert(text);
        text
    }

    /// The command the user typed, if a running plugin registered it.
    pub fn find(&self, typed: &str) -> Option<Registered> {
        let typed = typed.trim().trim_start_matches('_').to_uppercase();
        self.lock().iter().find(|c| c.name == typed).cloned()
    }

    /// The form a running command is waiting on, with the plugin that opened it.
    pub fn open_form(&self) -> Option<(Arc<Port>, super::form::FormView)> {
        self.lock()
            .iter()
            .find_map(|c| c.port.form.view().map(|v| (Arc::clone(&c.port), v)))
    }

    /// A plugin shows or hides its ribbon tab `tab`.
    pub fn ribbon_visible(
        &self,
        port: &Arc<Port>,
        tab: &str,
        visible: bool,
    ) -> Result<(), ApiError> {
        if tab.trim().is_empty() || tab.chars().count() > super::ribbon_decl::TITLE_MAX {
            return Err(refuse("A tab title is 1 to 24 characters."));
        }
        let mut tabs = self.ribbon_tabs.lock().unwrap_or_else(|e| e.into_inner());
        match tabs.iter_mut().find(|(p, t, _)| *p == port.id && t == tab) {
            Some(entry) => entry.2 = visible,
            None => tabs.push((port.id.clone(), tab.to_string(), visible)),
        }
        Ok(())
    }

    /// What plugins showed or hid at runtime.
    pub fn ribbon_overrides(&self) -> Vec<(String, String, bool)> {
        self.ribbon_tabs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Replace the aliases and shortcuts plugins may use.
    pub fn set_bindings(&self, bindings: super::Bindings) {
        *self.bindings.lock().unwrap_or_else(|e| e.into_inner()) = bindings;
    }

    /// The command a plugin's alias `typed` names, if that plugin is running.
    pub fn find_alias(&self, typed: &str) -> Option<Registered> {
        let typed = typed.trim().to_uppercase();
        let command = {
            let bindings = self.bindings.lock().unwrap_or_else(|e| e.into_inner());
            bindings
                .aliases
                .iter()
                .find(|(n, _)| *n == typed)?
                .1
                .clone()
        };
        self.find(&command)
    }

    /// The keys plugins may use and the command each runs.
    pub fn shortcuts(&self) -> Vec<(eframe::egui::KeyboardShortcut, String)> {
        let bindings = self.bindings.lock().unwrap_or_else(|e| e.into_inner());
        bindings.shortcuts.clone()
    }

    fn ports(&self) -> std::sync::MutexGuard<'_, Vec<Arc<Port>>> {
        self.running.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A plugin's program was started.
    pub fn add_port(&self, port: &Arc<Port>) {
        self.ports().push(Arc::clone(port));
    }

    /// The running plugin `id`.
    pub fn port(&self, id: &str) -> Option<Arc<Port>> {
        self.ports().iter().find(|p| p.id == id).cloned()
    }

    /// The plugin `id` made the connection `grant`.
    pub fn note_grant(&self, grant: u64, id: &str) {
        let mut grants = self.grants.lock().unwrap_or_else(|e| e.into_inner());
        grants.push((grant, id.to_owned()));
    }

    /// The plugin that made the connection `grant`, if one did.
    pub fn plugin_of(&self, grant: u64) -> Option<String> {
        let grants = self.grants.lock().unwrap_or_else(|e| e.into_inner());
        let found = grants.iter().find(|(g, _)| *g == grant);
        found.map(|(_, id)| id.clone())
    }

    /// A plugin stopped: its commands go, and it hears nothing more.
    pub fn remove_port(&self, id: &str) {
        self.ports().retain(|p| p.id != id);
        self.lock().retain(|c| c.port.id != id);
        self.listeners().retain(|p| p.id != id);
        self.panel_list().retain(|p| p.port.id != id);
        self.status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|i| i.port.id != id);
        self.ribbon_tabs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|(plugin, _, _)| plugin != id);
    }

    fn listeners(&self) -> std::sync::MutexGuard<'_, Vec<Arc<Port>>> {
        self.listeners.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Let `port` hear about `names` (replacing what it asked for before).
    /// Only a plugin that may read is told about drawings, and only the
    /// events there are.
    pub fn subscribe(&self, port: &Arc<Port>, names: &[String]) -> Result<(), ApiError> {
        // Undo of its own objects is no news about the drawing.
        if !port.can_read && names.iter().any(|n| n != "objects.undone") {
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
    fn an_alias_finds_its_command_only_while_the_plugin_runs() {
        let hub = Hub::default();
        let mut bindings = crate::plugins::Bindings::default();
        bindings.aliases.push(("RY".into(), "HELLO".into()));
        hub.set_bindings(bindings);
        assert!(hub.find_alias("ry").is_none(), "not running yet");
        let p = port("a");
        hub.register(&p, "hello", "Say hello").unwrap();
        assert_eq!(hub.find_alias("Ry").unwrap().name, "HELLO");
        assert!(hub.find_alias("other").is_none());
        hub.remove_port("a");
        assert!(hub.find_alias("ry").is_none());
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
}
