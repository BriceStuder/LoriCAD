//! The items a plugin adds to the menu a right click on the drawing opens,
//! one `[[menu]]` record each:
//!
//! ```toml
//! [[menu]]
//! command = "RAYS"             # a command the plugin registers
//! label = "Rays from here"     # optional; the command's name when left out
//! when = "selection"           # "always" (the default), "selection" or "nothing"
//! kinds = ["circle", "arc"]    # optional: only when everything selected is one of these
//! ```
//!
//! `kinds` are the names the automation wire uses (`line`, `circle`,
//! `block_reference`...) or a plugin's types of object as `"<plugin>:<type>"`
//! (`"pid:valve"`, declared in an `[[object]]`); an item with `kinds` only shows
//! while something is selected. An external reference counts as a
//! `block_reference` here, as it does on that wire. The menu is built in
//! `app/context_menu.rs` and `menu.rs` says which
//! items show.

use loricad_api::plugin_ops::LABEL_MAX;
use loricad_core::{is_ext_type, EntityKind};
use serde::Deserialize;

use super::hub::clean_name;
use super::manifest::{valid_id, ManifestError};
use super::object_decl::{declared, ObjectDecl};
use super::Plugin;

/// Most items one plugin may add.
pub const ITEMS_MAX: usize = 16;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum When {
    #[default]
    Always,
    /// Something is selected.
    Selection,
    /// Nothing is selected.
    Nothing,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MenuItem {
    pub command: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub when: When,
    #[serde(default)]
    pub kinds: Vec<String>,
}

/// Why `kinds` and `when` cannot go together, if they cannot.
pub fn check_when(when: When, kinds: &[String]) -> Result<(), ManifestError> {
    let known = |k: &String| match k.split_once(':') {
        Some((plugin, name)) => valid_id(plugin) && is_ext_type(name),
        None => EntityKind::from_wire(k).is_some(),
    };
    if let Some(kind) = kinds.iter().find(|k| !known(k)) {
        return Err(ManifestError(format!("\"{kind}\" is not a kind of object")));
    }
    if when == When::Nothing && !kinds.is_empty() {
        return Err(ManifestError(
            "An item cannot be for nothing selected and for kinds of object".into(),
        ));
    }
    Ok(())
}

/// Refuse a type of the plugin's own (`id`) that is not among its `objects`.
/// Another plugin's cannot be checked: it may not be installed.
pub fn check_own_types<'a>(
    id: &str,
    objects: &[ObjectDecl],
    mut kinds: impl Iterator<Item = &'a String>,
) -> Result<(), ManifestError> {
    let undeclared = kinds.find(|k| {
        let own = k.split_once(':').filter(|(plugin, _)| *plugin == id);
        own.is_some_and(|(_, name)| declared(objects, Some(name)).is_none())
    });
    match undeclared {
        Some(kind) => Err(ManifestError(format!(
            "\"{kind}\" is not one of its [[object]] types"
        ))),
        None => Ok(()),
    }
}

/// What a selected object is to `kinds`: its kind, and the types plugins gave
/// it (`"<plugin>:<type>"`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Selected {
    pub kind: EntityKind,
    pub types: Vec<&'static str>,
}

impl From<EntityKind> for Selected {
    fn from(kind: EntityKind) -> Self {
        let types = Vec::new();
        Selected { kind, types }
    }
}

impl Selected {
    /// Whether it is one of `kinds`.
    fn is_one_of(&self, kinds: &[String]) -> bool {
        kinds.iter().any(|wanted| {
            EntityKind::from_wire(wanted) == Some(self.kind.wire_kind())
                || self.types.iter().any(|t| t == wanted)
        })
    }
}

pub fn check(items: &[MenuItem]) -> Result<(), ManifestError> {
    let bad = |what: String| Err(ManifestError(what));
    if items.len() > ITEMS_MAX {
        return bad(format!(
            "A plugin may add at most {ITEMS_MAX} items to the context menu"
        ));
    }
    for item in items {
        if clean_name(&item.command).is_err() {
            return bad(format!(
                "The menu command \"{}\" is not a command name",
                item.command
            ));
        }
        if item.label.chars().count() > LABEL_MAX {
            return bad(format!("A menu label is at most {LABEL_MAX} characters"));
        }
        check_when(item.when, &item.kinds)?;
    }
    Ok(())
}

/// One item with the plugin it is from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub plugin_name: String,
    pub item: MenuItem,
}

/// The items of the plugins in `enabled` that can run here, in order.
pub fn entries(known: &[Plugin], enabled: &[String]) -> Vec<Entry> {
    let mut found = Vec::new();
    for plugin in known {
        let Ok(manifest) = &plugin.manifest else {
            continue;
        };
        if !enabled.contains(&plugin.id) || !manifest.compatible() || !manifest.app_is_new_enough()
        {
            continue;
        }
        found.extend(manifest.menu.iter().map(|item| Entry {
            plugin_name: manifest.name.clone(),
            item: item.clone(),
        }));
    }
    found
}

/// Whether something declared with `when` and `kinds` shows for a selection of
/// objects that are `selected` (empty when nothing is selected).
pub fn shows(when: When, kinds: &[String], selected: &[Selected]) -> bool {
    let any = !selected.is_empty();
    let by_when = match when {
        When::Always => true,
        When::Selection => any,
        When::Nothing => !any,
    };
    let by_kind = kinds.is_empty() || (any && selected.iter().all(|s| s.is_one_of(kinds)));
    by_when && by_kind
}

impl MenuItem {
    /// Whether it shows for the selection (see [`shows`]).
    pub fn shows(&self, selected: &[Selected]) -> bool {
        shows(self.when, &self.kinds, selected)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(when: When, kinds: &[&str]) -> MenuItem {
        MenuItem {
            command: "RAYS".into(),
            label: String::new(),
            when,
            kinds: kinds.iter().map(|k| k.to_string()).collect(),
        }
    }

    #[test]
    fn an_item_shows_for_the_selection_it_names() {
        let (none, circle, mixed) = (
            vec![],
            vec![EntityKind::Circle.into()],
            vec![EntityKind::Circle.into(), EntityKind::Line.into()],
        );
        assert!(item(When::Always, &[]).shows(&none));
        assert!(item(When::Selection, &[]).shows(&circle));
        assert!(!item(When::Selection, &[]).shows(&none));
        assert!(item(When::Nothing, &[]).shows(&none));
        assert!(!item(When::Nothing, &[]).shows(&circle));
        let kinds = item(When::Always, &["circle", "arc"]);
        assert!(kinds.shows(&circle));
        assert!(!kinds.shows(&mixed), "every selected object must be one");
        assert!(!kinds.shows(&none), "kinds need a selection");
    }

    #[test]
    fn bad_commands_kinds_and_combinations_are_refused() {
        assert!(check(&[item(When::Always, &["circle"])]).is_ok());
        assert!(check(&[item(When::Always, &["blob"])]).is_err());
        assert!(check(&[item(When::Nothing, &["circle"])]).is_err());
        let mut bad = item(When::Always, &[]);
        bad.command = "9".into();
        assert!(check(&[bad]).is_err());
    }

    #[test]
    fn a_plugins_type_is_a_kind_whatever_object_carries_it() {
        let valves = item(When::Always, &["pid:valve", "circle"]);
        assert!(check_when(valves.when, &valves.kinds).is_ok());
        let valve = Selected {
            kind: EntityKind::Insert,
            types: vec!["other:thing", "pid:valve"],
        };
        let plain: Selected = EntityKind::Insert.into();
        assert!(valves.shows(&[valve.clone(), EntityKind::Circle.into()]));
        assert!(!valves.shows(&[valve.clone(), plain]));
        assert!(item(When::Always, &["block_reference"]).shows(&[valve]));
        for bad in ["pid:", ":valve", "Pid:valve", "pid:a b"] {
            assert!(check_when(When::Always, &[bad.into()]).is_err(), "{bad}");
        }
        let own = ["pid:valve".to_owned(), "other:thing".to_owned()];
        assert!(check_own_types("pid", &[], own.iter()).is_err());
        assert!(check_own_types("mine", &[], own.iter()).is_ok());
    }
}
