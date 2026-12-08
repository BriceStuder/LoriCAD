//! Keeping the running plugins in step with the ones switched on.

use std::time::Duration;

use eframe::egui;

use super::LoriCADApp;

/// How often a running plugin is looked at to see whether it has ended.
const WATCH: Duration = Duration::from_secs(1);

impl LoriCADApp {
    /// Start the plugins switched on and stop the ones switched off, and
    /// notice any that ended. Cheap when nothing changed.
    pub(super) fn update_plugins(&mut self, ctx: &egui::Context) {
        self.plugin_runner.poll();
        self.plugin_runner.sync(
            &self.plugins_known,
            &self.state.settings.plugins_enabled,
            &self.automation.core,
            &self.plugin_env,
        );
        if !self.state.settings.plugins_enabled.is_empty() {
            ctx.request_repaint_after(WATCH);
        }
    }
}

impl crate::state::AppState {
    /// The user typed the name of a command a plugin registered: run it as
    /// the active command, which asks and draws through the plugin.
    pub(crate) fn start_plugin_command(&mut self, command: crate::plugins::Registered) {
        if self.home {
            self.cmdline.say("Open a drawing first.");
            return;
        }
        self.cmdline.echo_command(&command.name);
        let name = command.name.clone();
        self.start_command(&name, move |ed| crate::plugins::run_command(ed, command));
    }
}
