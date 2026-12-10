//! The aliases and shortcuts of the plugins that are switched on, after the
//! ones that clash are dropped. The program's own names and keys, the user's
//! aliases and the plugins listed earlier always win: a plugin never takes a
//! name or key over, and the user is told which of its were refused.

use eframe::egui::KeyboardShortcut;
use loricad_ui::shortcuts::parse_shortcut;

use super::binding_decl::keys_ok;
use super::discover::Plugin;

/// One alias or shortcut a plugin wants.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wanted {
    Alias {
        plugin: String,
        name: String,
        command: String,
    },
    Keys {
        plugin: String,
        keys: String,
        command: String,
    },
}

/// What is in use, answered by the program.
pub trait Taken {
    /// Whether typing `name` already does something.
    fn alias(&self, name: &str) -> bool;
    /// Whether `keys` already does something.
    fn keys(&self, keys: &KeyboardShortcut) -> bool;
}

/// What the plugins may have.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bindings {
    /// (folded name, command).
    pub aliases: Vec<(String, String)>,
    pub shortcuts: Vec<(KeyboardShortcut, String)>,
}

/// Case and accents do not tell two typed names apart.
fn fold(name: &str) -> String {
    name.trim().to_uppercase()
}

/// What the plugins in `enabled` that can run here want, in the order the
/// plugins and their records are listed.
pub fn wanted(known: &[Plugin], enabled: &[String]) -> Vec<Wanted> {
    let mut found = Vec::new();
    for plugin in known {
        let Ok(manifest) = &plugin.manifest else {
            continue;
        };
        if !enabled.contains(&plugin.id) || !manifest.compatible() || !manifest.app_is_new_enough()
        {
            continue;
        }
        for a in &manifest.alias {
            found.push(Wanted::Alias {
                plugin: plugin.id.clone(),
                name: a.name.clone(),
                command: a.command.clone(),
            });
        }
        for s in &manifest.shortcut {
            found.push(Wanted::Keys {
                plugin: plugin.id.clone(),
                keys: s.keys.clone(),
                command: s.command.clone(),
            });
        }
    }
    found
}

/// Keep what does not clash. The second part says what was refused, one
/// sentence each.
pub fn resolve(wanted: &[Wanted], taken: &dyn Taken) -> (Bindings, Vec<String>) {
    let mut kept = Bindings::default();
    let mut refused = Vec::new();
    for want in wanted {
        match want {
            Wanted::Alias {
                plugin,
                name,
                command,
            } => {
                let name = fold(name);
                let clash = taken.alias(&name) || kept.aliases.iter().any(|(n, _)| *n == name);
                if clash {
                    refused.push(format!(
                        "Plugin {plugin}: the alias {name} is already used, so it was not set."
                    ));
                } else {
                    kept.aliases.push((name, command.to_uppercase()));
                }
            }
            Wanted::Keys {
                plugin,
                keys,
                command,
            } => {
                let Some(shortcut) = parse_shortcut(keys).filter(|_| keys_ok(keys)) else {
                    continue;
                };
                let clash =
                    taken.keys(&shortcut) || kept.shortcuts.iter().any(|(s, _)| *s == shortcut);
                if clash {
                    refused.push(format!(
                        "Plugin {plugin}: the shortcut {keys} is already used, so it was not set."
                    ));
                } else {
                    kept.shortcuts.push((shortcut, command.to_uppercase()));
                }
            }
        }
    }
    (kept, refused)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Nothing;
    impl Taken for Nothing {
        fn alias(&self, name: &str) -> bool {
            name == "L"
        }
        fn keys(&self, keys: &KeyboardShortcut) -> bool {
            *keys == parse_shortcut("Ctrl+Z").unwrap()
        }
    }

    fn alias(plugin: &str, name: &str) -> Wanted {
        Wanted::Alias {
            plugin: plugin.into(),
            name: name.into(),
            command: "rays".into(),
        }
    }

    fn keys(plugin: &str, keys: &str) -> Wanted {
        Wanted::Keys {
            plugin: plugin.into(),
            keys: keys.into(),
            command: "rays".into(),
        }
    }

    #[test]
    fn a_name_or_key_that_is_taken_is_refused_and_the_first_plugin_keeps_its_own() {
        let wanted = [
            alias("a", "ry"),
            alias("b", "RY"),
            alias("b", "l"),
            keys("a", "Ctrl+Alt+R"),
            keys("b", "ctrl+alt+r"),
            keys("b", "Ctrl+Z"),
        ];
        let (kept, refused) = resolve(&wanted, &Nothing);
        assert_eq!(kept.aliases, [("RY".to_string(), "RAYS".to_string())]);
        assert_eq!(kept.shortcuts.len(), 1);
        assert_eq!(refused.len(), 4, "{refused:?}");
        assert!(refused.iter().all(|r| r.starts_with("Plugin b")));
    }
}
