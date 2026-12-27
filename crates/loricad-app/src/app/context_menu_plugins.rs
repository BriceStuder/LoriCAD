//! The items plugins add to the right-click menu (`[[menu]]` in `plugin.toml`),
//! after a rule and before the tools at the bottom. A plugin with one item has
//! it as a row, a plugin with more has a submenu named for it. A row is greyed
//! until the plugin has registered the command.

use super::{Action, Kind, LoriCADApp, Row};
use crate::plugins::ribbon::PREFIX;

/// A command name read as a label: `RAYS` is "Rays".
fn titled(command: &str) -> String {
    let mut chars = command.chars();
    chars.next().map_or_else(String::new, |first| {
        first
            .to_uppercase()
            .chain(chars.flat_map(char::to_lowercase))
            .collect()
    })
}

impl LoriCADApp {
    /// What Repeat and Recent Input call the command `id`: a plugin's by the
    /// name it is typed by.
    pub(in crate::app) fn name_in_menu(&self, id: &str, locale: &str) -> Option<String> {
        if let Some(name) = id.strip_prefix(PREFIX) {
            return Some(name.to_owned());
        }
        let command = self.registry.get(id)?;
        Some(super::names::shown(id, command.label, locale))
    }

    /// Whether the row for the command `id` is live: a plugin's while the
    /// plugin that registered it is running.
    pub(in crate::app) fn can_run_from_menu(&self, id: &str) -> bool {
        match id.strip_prefix(PREFIX) {
            Some(name) => self.state.automation.plugin_hub.find(name).is_some(),
            None => self.registry.is_enabled(id, &self.state),
        }
    }

    /// A picked plugin item does what its ribbon button does, on the object
    /// selected when there is just one.
    pub(in crate::app) fn run_plugin_item(&mut self, name: &str) {
        if let Some(command) = self.state.automation.plugin_hub.find(name) {
            let on = self.state.one_selected();
            self.state.start_plugin_command_on(command, on);
        }
    }

    /// The plugin rows for the selection as it is now, starting with a rule,
    /// or none when no plugin has an item for it.
    pub(super) fn plugin_rows(&self) -> Vec<Row> {
        let entries = crate::plugins::menu_decl::entries(
            &self.plugins_known,
            &self.state.settings.plugins_enabled,
        );
        if entries.is_empty() {
            return Vec::new();
        }
        let selected = self.selected_kinds();
        let hub = &self.state.automation.plugin_hub;
        let mut rows: Vec<Row> = Vec::new();
        let mut plugins: Vec<&str> = Vec::new();
        for entry in &entries {
            if !plugins.contains(&entry.plugin_name.as_str()) {
                plugins.push(&entry.plugin_name);
            }
        }
        for name in plugins {
            let mine: Vec<Row> = entries
                .iter()
                .filter(|e| e.plugin_name == name && e.item.shows(&selected))
                .map(|e| {
                    let label = if e.item.label.is_empty() {
                        titled(&e.item.command)
                    } else {
                        e.item.label.clone()
                    };
                    let command = hub.keep_text(&e.item.command.to_uppercase());
                    Row::new(None, label, Kind::Item(Action::Plugin(command)))
                })
                .collect();
            match mine.len() {
                0 => {}
                1 => rows.extend(mine),
                _ => rows.push(Row::sub(name.to_owned(), mine)),
            }
        }
        if rows.is_empty() {
            return rows;
        }
        rows.insert(0, Row::rule());
        rows
    }
}
