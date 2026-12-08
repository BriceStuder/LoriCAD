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
