//! The plugins' buttons in the ribbon. A plugin declares them in its manifest
//! (`ribbon_decl.rs`), so the ribbon is known before the plugin starts; a
//! button is greyed until the command it names is registered, and a click does
//! what typing the command's name does. A plugin's buttons are shown while it
//! is switched on. There is no tab of plugin commands: a command nobody
//! declared a button for is reached from the command line.

use loricad_ui::icons;
use loricad_ui::ribbon::{Column, Item, Panel, Ribbon, Tab};

use super::discover::Plugin;
use super::hub::Hub;
use super::menu_decl::Selected;
use super::ribbon_decl::{RibbonItem, Size};

/// The start of the id a plugin's button reports.
pub const PREFIX: &str = "plugin:";
/// Small buttons stacked in a column.
const STACK: usize = 3;

/// A button declared by a plugin that is switched on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Declared {
    pub plugin_id: String,
    pub plugin_name: String,
    pub item: RibbonItem,
}

/// Whether any button of the plugins in `enabled` follows the selection, so
/// the kinds of the selected objects are worth working out.
pub fn follows_selection(known: &[Plugin], enabled: &[String]) -> bool {
    known
        .iter()
        .filter(|p| enabled.contains(&p.id))
        .filter_map(|p| p.manifest.as_ref().ok())
        .flat_map(|m| &m.ribbon)
        .any(|i| i.when != super::menu_decl::When::Always || !i.kinds.is_empty())
}

/// The buttons of the plugins in `enabled` that can run here and show now, in
/// the order the plugins and their records are listed: those for the selection
/// (what is `selected`, empty for nothing) that the plugin has not hidden, or
/// has not left hidden (`overrides` are what plugins showed or hid at runtime,
/// as (plugin id, tab, visible)).
pub fn declared(
    known: &[Plugin],
    enabled: &[String],
    selected: &[Selected],
    overrides: &[(String, String, bool)],
) -> Vec<Declared> {
    let mut found = Vec::new();
    for plugin in known {
        let Ok(manifest) = &plugin.manifest else {
            continue;
        };
        if !enabled.contains(&plugin.id) || !manifest.compatible() || !manifest.app_is_new_enough()
        {
            continue;
        }
        for item in &manifest.ribbon {
            let set = overrides
                .iter()
                .find(|(p, t, _)| *p == plugin.id && *t == item.tab);
            let visible = set.map_or(!item.hidden, |(_, _, v)| *v);
            if !visible || !super::menu_decl::shows(item.when, &item.kinds, selected) {
                continue;
            }
            found.push(Declared {
                plugin_id: plugin.id.clone(),
                plugin_name: manifest.name.clone(),
                item: item.clone(),
            });
        }
    }
    found
}

/// `ribbon` with the declared buttons in it. A button whose `tab` is the title
/// of one of the usual tabs goes in a panel at the end of that tab (or after
/// the panel its `after` names); any other `tab` is a tab of the plugin's own,
/// put after the usual tabs and before a contextual one.
pub fn contribute(mut ribbon: Ribbon, declared: &[Declared], hub: &Hub) -> Ribbon {
    // The ribbon wants text that lives for the run; the hub keeps one copy of each
    // however often the ribbon is rebuilt (a selection change can do that).
    let keep = |text: &str| hub.keep_text(text);
    // One panel of one plugin in one tab, its buttons in declaration order.
    let mut groups: Vec<(&str, &str, &str, &str, Vec<&Declared>)> = Vec::new();
    for entry in declared {
        let item = &entry.item;
        let title = if item.panel.is_empty() {
            entry.plugin_name.as_str()
        } else {
            item.panel.as_str()
        };
        match groups
            .iter_mut()
            .find(|g| g.0 == item.tab && g.1 == entry.plugin_id && g.2 == title)
        {
            Some(group) => group.4.push(entry),
            None => groups.push((&item.tab, &entry.plugin_id, title, &item.after, vec![entry])),
        }
    }
    for (tab, _, title, after, entries) in groups {
        let panel = Panel {
            title: keep(title),
            columns: columns(&entries, &keep),
            ..Default::default()
        };
        let at = ribbon
            .tabs
            .iter()
            .position(|t| !t.contextual && t.title == tab);
        let at = at.unwrap_or_else(|| {
            let end = ribbon
                .tabs
                .iter()
                .position(|t| t.contextual)
                .unwrap_or(ribbon.tabs.len());
            ribbon.tabs.insert(
                end,
                Tab {
                    title: keep(tab),
                    panels: Vec::new(),
                    contextual: false,
                    collapse_first: Vec::new(),
                },
            );
            end
        });
        let panels = &mut ribbon.tabs[at].panels;
        let place = panels
            .iter()
            .position(|p| !after.is_empty() && p.title == after)
            .map_or(panels.len(), |i| i + 1);
        panels.insert(place, panel);
    }
    ribbon
}

/// Large buttons by themselves, small ones stacked three to a column.
fn columns(entries: &[&Declared], keep: &dyn Fn(&str) -> &'static str) -> Vec<Column> {
    let mut columns: Vec<Column> = Vec::new();
    for entry in entries {
        let item = &entry.item;
        let name = item.command.trim().to_uppercase();
        let label = if item.label.is_empty() {
            name.clone()
        } else {
            item.label.clone()
        };
        let button = Item::new(
            keep(&format!("{PREFIX}{name}")),
            keep(&label),
            icons::VIEW_COMMAND_LINE,
        );
        match (item.size, columns.last_mut()) {
            (Size::Large, _) => columns.push(Column::Large(button)),
            (Size::Small, Some(Column::Stack(stack))) if stack.len() < STACK => stack.push(button),
            (Size::Small, _) => columns.push(Column::Stack(vec![button])),
        }
    }
    columns
}

#[cfg(test)]
mod tests {
    use loricad_core::EntityKind;

    use super::*;

    fn declare(
        plugin: &str,
        command: &str,
        tab: &str,
        panel: &str,
        size: Size,
        after: &str,
    ) -> Declared {
        Declared {
            plugin_id: plugin.into(),
            plugin_name: format!("Plugin {plugin}"),
            item: RibbonItem {
                command: command.into(),
                label: String::new(),
                tab: tab.into(),
                panel: panel.into(),
                size,
                after: after.into(),
                when: Default::default(),
                kinds: Vec::new(),
                hidden: false,
            },
        }
    }

    fn ribbon() -> Ribbon {
        let mut ribbon = Ribbon::default();
        let keep = |t: &str| -> &'static str { Box::leak(t.to_owned().into_boxed_str()) };
        for (title, contextual) in [("Home", false), ("View", false), ("Layout", true)] {
            ribbon.tabs.push(Tab {
                title: keep(title),
                panels: vec![
                    Panel {
                        title: "Draw",
                        ..Default::default()
                    },
                    Panel {
                        title: "Modify",
                        ..Default::default()
                    },
                ],
                contextual,
                collapse_first: Vec::new(),
            });
        }
        ribbon
    }

    fn titles(tab: &Tab) -> Vec<&str> {
        tab.panels.iter().map(|p| p.title).collect()
    }

    #[test]
    fn nothing_declared_changes_nothing() {
        let before = ribbon();
        let after = contribute(ribbon(), &[], &Hub::default());
        let names = |r: &Ribbon| r.tabs.iter().map(|t| t.title).collect::<Vec<_>>();
        assert_eq!(names(&before), names(&after));
    }

    #[test]
    fn an_unknown_tab_is_a_tab_of_the_plugins_own_before_contextual_ones() {
        let all = [
            declare("a", "one", "Tools", "", Size::Small, ""),
            declare("a", "two", "Tools", "", Size::Small, ""),
            declare("b", "other", "Tools", "Mine", Size::Large, ""),
        ];
        let ribbon = contribute(ribbon(), &all, &Hub::default());
        let tabs: Vec<_> = ribbon.tabs.iter().map(|t| t.title).collect();
        assert_eq!(tabs, ["Home", "View", "Tools", "Layout"]);
        let tools = &ribbon.tabs[2];
        assert_eq!(titles(tools), ["Plugin a", "Mine"]);
        // Two small buttons share a column; the command's name is the label.
        match &tools.panels[0].columns[..] {
            [Column::Stack(stack)] => {
                assert_eq!(stack.len(), 2);
                assert_eq!((stack[0].command, stack[0].label), ("plugin:ONE", "ONE"));
            }
            other => panic!("{other:?}"),
        }
        assert!(matches!(&tools.panels[1].columns[..], [Column::Large(_)]));
    }

    #[test]
    fn a_panel_on_a_usual_tab_goes_at_the_end_or_after_the_panel_named() {
        let all = [
            declare("a", "one", "Home", "Mine", Size::Small, ""),
            declare("b", "two", "View", "Theirs", Size::Small, "Draw"),
            // A contextual tab's title is not a usual tab: this makes a tab of its own.
            declare("c", "three", "Layout", "Third", Size::Small, ""),
        ];
        let ribbon = contribute(ribbon(), &all, &Hub::default());
        assert_eq!(titles(&ribbon.tabs[0]), ["Draw", "Modify", "Mine"]);
        assert_eq!(titles(&ribbon.tabs[1]), ["Draw", "Theirs", "Modify"]);
        assert_eq!(
            ribbon.tabs.iter().filter(|t| t.title == "Layout").count(),
            2
        );
    }

    #[test]
    fn four_small_buttons_stack_three_and_one() {
        let all: Vec<_> = (0..4)
            .map(|n| declare("a", &format!("c{n}"), "Tools", "P", Size::Small, ""))
            .collect();
        let ribbon = contribute(ribbon(), &all, &Hub::default());
        let columns = &ribbon.tabs[2].panels[0].columns;
        assert_eq!(columns.len(), 2);
        assert!(matches!(&columns[1], Column::Stack(s) if s.len() == 1));
    }

    fn plugin(records: &str) -> Plugin {
        let text = format!(
            "id = \"p\"\nname = \"P\"\nversion = \"1\"\napi = 1\nentry = \"main.py\"\n{records}"
        );
        Plugin {
            id: "p".into(),
            dir: std::path::PathBuf::new(),
            source: super::super::Source::User,
            manifest: super::super::Manifest::parse(&text),
        }
    }

    #[test]
    fn a_button_follows_the_selection_and_what_the_plugin_showed_or_hid() {
        let known = [plugin(
            "[[ribbon]]\ncommand = \"A\"\ntab = \"Circles\"\nwhen = \"selection\"\nkinds = [\"circle\"]\n\
             [[ribbon]]\ncommand = \"B\"\ntab = \"Later\"\nhidden = true\n",
        )];
        let on = ["p".to_string()];
        assert!(follows_selection(&known, &on));
        assert!(!follows_selection(&known, &[]));
        let commands = |sel: &[Selected], over: &[(String, String, bool)]| -> Vec<String> {
            declared(&known, &on, sel, over)
                .into_iter()
                .map(|d| d.item.command)
                .collect()
        };
        // Nothing selected: the circle button is not there, and B starts hidden.
        assert!(commands(&[], &[]).is_empty());
        assert_eq!(commands(&[EntityKind::Circle.into()], &[]), ["A"]);
        assert!(commands(&[EntityKind::Line.into()], &[]).is_empty());
        let shown = [("p".to_string(), "Later".to_string(), true)];
        assert_eq!(commands(&[], &shown), ["B"]);
        let hidden = [("p".to_string(), "Circles".to_string(), false)];
        assert!(commands(&[EntityKind::Circle.into()], &hidden).is_empty());
    }

    #[test]
    fn rebuilding_the_ribbon_keeps_one_copy_of_each_text() {
        let hub = Hub::default();
        let all = [declare("a", "one", "Tools", "", Size::Small, "")];
        let first = contribute(ribbon(), &all, &hub);
        let second = contribute(ribbon(), &all, &hub);
        let id = |r: &Ribbon| match &r.tabs[2].panels[0].columns[0] {
            Column::Stack(s) => s[0].command.as_ptr(),
            _ => unreachable!(),
        };
        assert_eq!(id(&first), id(&second));
    }
}
