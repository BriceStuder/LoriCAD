//! The aliases and shortcuts plugins declare, kept in step with the plugins
//! that are switched on and with what the program and the user already use.

use eframe::egui::{self, KeyboardShortcut};
use loricad_ui::shortcuts::parse_shortcut;

use super::LoriCADApp;
use crate::alias_settings::AliasEdits;
use crate::plugins::{self, Taken};

/// What the program already answers to.
struct InUse<'a> {
    aliases: &'a AliasEdits,
    keys: &'a [(KeyboardShortcut, &'static str)],
    hub: &'a plugins::Hub,
}

impl Taken for InUse<'_> {
    fn alias(&self, name: &str) -> bool {
        // The built-in names of the language in use and in English, the
        // user's own, the system variables and the commands plugins register.
        let locale = rust_i18n::locale();
        [locale.as_ref(), "en"]
            .iter()
            .any(|l| crate::command_language::command_for_with(name, l, self.aliases).is_some())
            || crate::sysvars::table().find(name).is_some()
            || self
                .aliases
                .contains_key(&crate::option_language::fold(name).into_owned())
            || self.hub.find(name).is_some()
    }

    fn keys(&self, keys: &KeyboardShortcut) -> bool {
        // The clipboard keys are taken before the table, and are not in it.
        let clipboard = ["Ctrl+C", "Ctrl+X", "Ctrl+V"]
            .iter()
            .filter_map(|k| parse_shortcut(k))
            .any(|k| k == *keys);
        clipboard || self.keys.iter().any(|(k, _)| k == keys)
    }
}

impl LoriCADApp {
    /// Give the hub the aliases and shortcuts of the plugins that are on,
    /// when they or what they could clash with have changed, and say which
    /// were refused.
    pub(super) fn update_plugin_bindings(&mut self) {
        let wanted =
            plugins::wanted_bindings(&self.plugins_known, &self.state.settings.plugins_enabled);
        let edits = &self.state.settings.command_aliases;
        let key = (wanted, edits.clone());
        if self.plugin_bindings == key {
            return;
        }
        let hub = std::sync::Arc::clone(&self.state.automation.plugin_hub);
        let taken = InUse {
            aliases: edits,
            keys: &self.shortcuts,
            hub: &hub,
        };
        let (bindings, refused) = plugins::resolve_bindings(&key.0, &taken);
        hub.set_bindings(bindings);
        for line in refused {
            self.state.cmdline.say(line);
        }
        self.plugin_bindings = key;
    }

    /// A plugin's shortcut pressed: run its command, unless a command is
    /// already asking something.
    pub(super) fn plugin_shortcut(&mut self, ctx: &egui::Context) {
        if self.state.command_running() {
            return;
        }
        let hub = std::sync::Arc::clone(&self.state.automation.plugin_hub);
        let fired = ctx.input_mut(|input| {
            hub.shortcuts()
                .into_iter()
                .find(|(shortcut, _)| loricad_ui::shortcuts::consume_shortcut(input, shortcut))
                .map(|(_, command)| command)
        });
        if let Some(command) = fired {
            self.run(&format!("{}{command}", plugins::ribbon::PREFIX));
        }
    }
}
