//! The command-line names and keys a plugin declares in `plugin.toml`:
//!
//! ```toml
//! [[alias]]
//! name = "RY"            # what the user types: letters, digits, - and _
//! command = "RAYS"       # a command the plugin registers
//!
//! [[shortcut]]
//! keys = "Ctrl+Alt+R"    # a modifier and a key, or a function key
//! command = "RAYS"
//! ```
//!
//! A name or key the program or another plugin already has is refused when the
//! plugin is switched on, never taken over (`bindings.rs`).

use loricad_ui::shortcuts::parse_shortcut;
use serde::Deserialize;

use super::hub::clean_name;
use super::manifest::ManifestError;

/// Most aliases, and most shortcuts, one plugin may declare.
pub const ITEMS_MAX: usize = 32;
const NAME_MAX: usize = 16;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AliasDecl {
    pub name: String,
    pub command: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShortcutDecl {
    pub keys: String,
    pub command: String,
}

/// Whether `name` can be typed as an alias: letters, digits, `-` and `_`,
/// starting with a letter.
fn alias_ok(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && name.len() <= NAME_MAX
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Whether `keys` is a key a plugin may have: parsable, and not a bare key
/// that would be typed into a field (a function key is fine).
pub fn keys_ok(keys: &str) -> bool {
    parse_shortcut(keys).is_some_and(|s| {
        let m = s.modifiers;
        m.command || m.ctrl || m.alt || format!("{:?}", s.logical_key).starts_with('F')
    })
}

pub fn check(aliases: &[AliasDecl], shortcuts: &[ShortcutDecl]) -> Result<(), ManifestError> {
    let bad = |what: String| Err(ManifestError(what));
    if aliases.len() > ITEMS_MAX || shortcuts.len() > ITEMS_MAX {
        return bad(format!(
            "A plugin may declare at most {ITEMS_MAX} aliases and {ITEMS_MAX} shortcuts"
        ));
    }
    for a in aliases {
        if !alias_ok(&a.name) {
            return bad(format!(
                "The alias \"{}\" is 1 to {NAME_MAX} letters, digits, - or _, starting with a letter",
                a.name
            ));
        }
        if clean_name(&a.command).is_err() {
            return bad(format!(
                "The alias \"{}\" names \"{}\", which is not a command name",
                a.name, a.command
            ));
        }
    }
    for s in shortcuts {
        if !keys_ok(&s.keys) {
            return bad(format!(
                "The shortcut \"{}\" is not keys such as Ctrl+Alt+R or F9 (a modifier and a key, or a function key)",
                s.keys
            ));
        }
        if clean_name(&s.command).is_err() {
            return bad(format!(
                "The shortcut \"{}\" names \"{}\", which is not a command name",
                s.keys, s.command
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alias(name: &str, command: &str) -> AliasDecl {
        AliasDecl {
            name: name.into(),
            command: command.into(),
        }
    }

    fn keys(keys: &str) -> ShortcutDecl {
        ShortcutDecl {
            keys: keys.into(),
            command: "RAYS".into(),
        }
    }

    #[test]
    fn good_aliases_and_keys_pass() {
        assert!(check(&[alias("ry", "RAYS")], &[keys("Ctrl+Alt+R"), keys("F9")]).is_ok());
    }

    #[test]
    fn bad_names_commands_and_keys_are_refused() {
        assert!(check(&[alias("1ry", "RAYS")], &[]).is_err());
        assert!(check(&[alias("r y", "RAYS")], &[]).is_err());
        assert!(check(&[alias("ry", "9")], &[]).is_err());
        // A bare letter would be typed into a field; a made-up key is no key.
        assert!(check(&[], &[keys("R")]).is_err());
        assert!(check(&[], &[keys("Ctrl+Nonsense")]).is_err());
        let many: Vec<_> = (0..=ITEMS_MAX)
            .map(|i| alias(&format!("a{i}"), "X"))
            .collect();
        assert!(check(&many, &[]).is_err());
    }
}
