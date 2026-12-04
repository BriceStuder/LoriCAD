//! Per-profile changes to the built-in command aliases.

use std::collections::{BTreeMap, BTreeSet};

use crate::cmdline::{Suggestion, ALIASES};
use crate::command_language;
use crate::option_language::fold;

/// Normalized name -> command id, or None to suppress the built-in alias.
pub type AliasEdits = BTreeMap<String, Option<String>>;

fn alias_key(text: &str) -> Option<String> {
    let text = text.trim();
    let body = text.strip_prefix('-').unwrap_or(text);
    let mut chars = body.chars();
    if !chars.next().is_some_and(char::is_alphabetic)
        || !chars.all(|c| c.is_alphanumeric() || c == '_')
    {
        return None;
    }
    Some(fold(text).into_owned())
}

fn protected_names() -> BTreeSet<String> {
    let mut names: BTreeSet<_> = ALIASES
        .iter()
        .map(|(_, name, _)| fold(name).into_owned())
        .collect();
    for (locale, _) in crate::language::LANGUAGES {
        if locale != "en" {
            names.extend(
                command_language::local_names(locale)
                    .into_iter()
                    .map(|entry| fold(&entry.name).into_owned()),
            );
        }
    }
    names
}

fn reserved(name: &str, protected: &BTreeSet<String>) -> bool {
    protected.contains(name) || crate::sysvars::table().find(name).is_some()
}

pub fn sanitize(edits: &mut AliasEdits) {
    if edits.is_empty() {
        return;
    }
    let protected = protected_names();
    *edits = std::mem::take(edits)
        .into_iter()
        .filter_map(|(alias, id)| {
            let key = alias_key(&alias)?;
            let known = id
                .as_ref()
                .is_none_or(|id| ALIASES.iter().any(|(_, _, command)| command == id));
            (known && !reserved(&key, &protected)).then_some((key, id))
        })
        .collect();
}

pub fn effective_names(
    mut names: Vec<Suggestion>,
    edits: &AliasEdits,
    locale: &str,
) -> Vec<Suggestion> {
    if edits.is_empty() {
        return names;
    }
    for entry in &mut names {
        if edits.contains_key(fold(&entry.alias).as_ref()) {
            // Keep every callable full name, even when its last alias is removed.
            entry.alias = entry.name.clone();
        }
    }
    names.extend(edits.iter().filter_map(|(alias, id)| {
        let id = id.as_deref()?;
        let &(_, english, command) = ALIASES.iter().find(|(_, _, command)| *command == id)?;
        Some(Suggestion {
            alias: alias.clone().into(),
            name: command_language::shown_name(command, english, locale)
                .into_owned()
                .into(),
            command,
        })
    }));
    names
}

pub struct Catalog {
    protected: BTreeSet<String>,
    pub defaults: BTreeMap<String, Suggestion>,
    /// (Command id, English name, displayed name), sorted by displayed name.
    pub commands: Vec<(&'static str, &'static str, String)>,
}

pub enum AliasError {
    Invalid,
    Reserved,
    UnknownCommand,
    InUse { key: String, command: String },
}

impl Catalog {
    pub fn new(locale: &str) -> Self {
        let protected = protected_names();
        let aliases = |entries: Vec<Suggestion>| {
            entries
                .into_iter()
                .filter_map(|entry| {
                    let key = alias_key(&entry.alias)?;
                    (!reserved(&key, &protected)).then_some((key, entry))
                })
                .collect::<BTreeMap<_, _>>()
        };
        let mut defaults = aliases(command_language::local_names(locale));
        if locale != "en" {
            for (key, mut entry) in aliases(command_language::english_names()) {
                entry.alias = format!("_{}", entry.alias).into();
                defaults.entry(key).or_insert(entry);
            }
        }
        let mut commands: Vec<_> = command_language::commands()
            .into_iter()
            .map(|(id, english)| {
                let shown = command_language::shown_name(id, english, locale).into_owned();
                (id, english, shown)
            })
            .collect();
        commands.sort_by(|a, b| a.2.cmp(&b.2));
        Self {
            protected,
            defaults,
            commands,
        }
    }

    pub fn command_name(&self, id: &str) -> &str {
        self.commands
            .iter()
            .find(|(command, _, _)| *command == id)
            .map_or("", |(_, _, name)| name)
    }

    fn command_id(&self, text: &str) -> Option<&'static str> {
        let (english, typed) = command_language::read(text);
        if !english {
            if let Some((id, _, _)) = self
                .commands
                .iter()
                .find(|(_, _, name)| fold(name) == typed)
            {
                return Some(id);
            }
        }
        ALIASES
            .iter()
            .find(|(_, name, _)| fold(name) == typed)
            .map(|(_, _, id)| *id)
    }

    pub fn binding<'a>(&'a self, edits: &'a AliasEdits, key: &str) -> Option<&'a str> {
        match edits.get(key) {
            Some(id) => id.as_deref(),
            None => self.defaults.get(key).map(|entry| entry.command),
        }
    }

    pub fn remove(&self, edits: &mut AliasEdits, key: &str) {
        if self.defaults.contains_key(key) {
            edits.insert(key.to_owned(), None);
        } else {
            edits.remove(key);
        }
    }

    pub fn set(
        &self,
        edits: &mut AliasEdits,
        original: Option<&str>,
        text: &str,
        command_name: &str,
    ) -> Result<String, AliasError> {
        let key = alias_key(text).ok_or(AliasError::Invalid)?;
        let command = self
            .command_id(command_name)
            .ok_or(AliasError::UnknownCommand)?;
        if reserved(&key, &self.protected) {
            return Err(AliasError::Reserved);
        }
        if original == Some(key.as_str()) {
            if self.binding(edits, &key) == Some(command) {
                return Ok(key);
            }
        } else if let Some(id) = self.binding(edits, &key) {
            return Err(AliasError::InUse {
                command: self.command_name(id).to_owned(),
                key,
            });
        }
        if let Some(old) = original.filter(|old| *old != key) {
            self.remove(edits, old);
        }
        edits.insert(key.clone(), Some(command.to_owned()));
        Ok(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command_language::command_for_with;

    #[test]
    fn edits_conflicts_suppression_and_restoration_follow_one_table() {
        let catalog = Catalog::new("en");
        let mut edits = AliasEdits::new();
        assert!(matches!(
            catalog.set(&mut edits, None, "o", "line"),
            Err(AliasError::InUse { command, .. }) if command == "OFFSET"
        ));
        for reserved in ["line", "ALIASES", "OSMODE", "LIGNE"] {
            assert!(
                matches!(
                    catalog.set(&mut edits, None, reserved, "MOVE"),
                    Err(AliasError::Reserved)
                ),
                "{reserved}"
            );
        }
        assert!(edits.is_empty());

        assert!(catalog.set(&mut edits, None, " ln ", " line ").is_ok());
        assert_eq!(command_for_with("lN", "en", &edits), Some("draw.line"));
        assert_eq!(command_for_with("_ln", "fr", &edits), Some("draw.line"));
        catalog.set(&mut edits, Some("LN"), "LL", "LINE").ok();
        assert_eq!(command_for_with("LN", "en", &edits), None);
        assert_eq!(command_for_with("LL", "en", &edits), Some("draw.line"));

        catalog.remove(&mut edits, "L");
        assert_eq!(command_for_with("L", "en", &edits), None);
        assert_eq!(command_for_with("_L", "fr", &edits), None);
        assert_eq!(command_for_with("LINE", "en", &edits), Some("draw.line"));
        edits.remove("L");
        assert_eq!(command_for_with("L", "en", &edits), Some("draw.line"));
    }
}
