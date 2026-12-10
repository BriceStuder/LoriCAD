//! The items plugins add to the right-click menu (`[[menu]]` in `plugin.toml`),
//! after a rule and before the tools at the bottom. A plugin with one item has
//! it as a row, a plugin with more has a submenu named for it. A row is greyed
//! until the plugin has registered the command.

use loricad_core::EntityKind;

use super::{Action, Kind, LoriCADApp, Row};

/// The kinds of the selected objects, one for each object.
fn kinds_selected(app: &LoriCADApp) -> Vec<EntityKind> {
    let doc = &app.state.docs[app.state.active];
    let document = doc.session.document();
    app.state
        .selection()
        .iter()
        .filter_map(|id| document.get(*id).map(|e| e.kind()))
        .collect()
}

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
    /// A picked plugin item does what its ribbon button does.
    pub(super) fn run_plugin_item(&mut self, name: &str) {
        self.run(&format!("{}{name}", crate::plugins::ribbon::PREFIX));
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
        let selected = kinds_selected(self);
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
