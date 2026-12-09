//! The ribbon's Plugins tab: one panel per running plugin, with a button for
//! each command it registered. It exists only while some plugin has a
//! command, and a click does what typing the command's name does.

use loricad_ui::icons;
use loricad_ui::ribbon::{Column, Item, Panel, Ribbon, Tab};

use super::hub::{Hub, Registered};

/// The start of the id a plugin's button reports.
pub const PREFIX: &str = "plugin:";
pub const TAB: &str = "Plugins";
/// Small buttons stacked in a column.
const STACK: usize = 3;

pub fn commands(hub: &Hub) -> Vec<Registered> {
    hub.all()
}

/// `ribbon` with the Plugins tab after the usual tabs (before any contextual
/// one), when `commands` has anything.
pub fn with_tab(mut ribbon: Ribbon, commands: &[Registered]) -> Ribbon {
    if let Some(tab) = tab(commands) {
        let at = ribbon
            .tabs
            .iter()
            .position(|t| t.contextual)
            .unwrap_or(ribbon.tabs.len());
        ribbon.tabs.insert(at, tab);
    }
    ribbon
}

fn tab(commands: &[Registered]) -> Option<Tab> {
    let mut panels: Vec<Panel> = Vec::new();
    let mut owners: Vec<&str> = Vec::new();
    for command in commands {
        let items = match owners.iter().position(|o| *o == command.port.id) {
            Some(i) => &mut panels[i],
            None => {
                owners.push(&command.port.id);
                panels.push(Panel {
                    title: command.plugin,
                    columns: vec![Column::Stack(Vec::new())],
                    ..Default::default()
                });
                panels.last_mut()?
            }
        };
        let item = Item::new(command.id, command.label, icons::VIEW_COMMAND_LINE);
        match items.columns.last_mut() {
            Some(Column::Stack(stack)) if stack.len() < STACK => stack.push(item),
            _ => items.columns.push(Column::Stack(vec![item])),
        }
    }
    (!panels.is_empty()).then(|| Tab {
        title: TAB,
        panels,
        contextual: false,
        collapse_first: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::port::Port;
    use std::sync::Arc;

    fn hub_with(commands: &[(&str, &str, &str)]) -> Hub {
        let hub = Hub::default();
        for (plugin, name, label) in commands {
            let port = Arc::new(Port::new(plugin, plugin, true));
            hub.register(&port, name, label).unwrap();
        }
        hub
    }

    #[test]
    fn no_commands_means_no_tab() {
        let ribbon = with_tab(Ribbon::default(), &commands(&Hub::default()));
        assert!(ribbon.tabs.is_empty());
    }

    #[test]
    fn a_panel_per_plugin_with_a_button_per_command_before_contextual_tabs() {
        let hub = hub_with(&[
            ("a", "ONE", "One"),
            ("a", "TWO", "Two"),
            ("a", "THREE", "Three"),
            ("a", "FOUR", "Four"),
            ("b", "OTHER", "Other"),
        ]);
        let mut ribbon = Ribbon::default();
        for (title, contextual) in [("Home", false), ("Layout", true)] {
            ribbon.tabs.push(Tab {
                title: Box::leak(title.to_string().into_boxed_str()),
                panels: Vec::new(),
                contextual,
                collapse_first: Vec::new(),
            });
        }
        let ribbon = with_tab(ribbon, &commands(&hub));
        let titles: Vec<_> = ribbon.tabs.iter().map(|t| t.title).collect();
        assert_eq!(titles, ["Home", "Plugins", "Layout"]);
        let panels = &ribbon.tabs[1].panels;
        assert_eq!(panels.len(), 2);
        assert_eq!(panels[0].title, "a");
        // Four commands stack three and one.
        assert_eq!(panels[0].columns.len(), 2);
        let first = match &panels[0].columns[0] {
            Column::Stack(items) => items,
            other => panic!("{other:?}"),
        };
        assert_eq!(first[0].command, "plugin:ONE");
        assert_eq!(first[0].label, "One");
    }
}
