//! Where a plugin's panel is shown besides the shared tab: a dock tab of its
//! own, or a window. What the hub keeps for each and how the app is told.

use std::sync::{Arc, MutexGuard};

use serde_json::json;

use super::{Hub, TabList};
use crate::plugins::port::Port;

impl Hub {
    /// The user closed the window of panel `id`: hide it and tell the plugin.
    pub fn panel_close(&self, port: &Arc<Port>, id: &str) {
        if self.panel_open_set(port, id, false) {
            port.publish("panel.closed", &json!({ "panel": id }));
        }
    }

    /// Open the window of panel `id` again (the plugin asked, or the user did
    /// from the Plugin Panels tab).
    pub fn panel_show(&self, port: &Arc<Port>, id: &str) {
        self.panel_open_set(port, id, true);
    }

    /// Whether the window of the panel was open or closed, so it changed.
    fn panel_open_set(&self, port: &Arc<Port>, id: &str, open: bool) -> bool {
        let mut panels = self.panel_list();
        match panels
            .iter_mut()
            .find(|p| p.port.id == port.id && p.id == id && p.window)
        {
            Some(p) if p.open != open => {
                p.open = open;
                true
            }
            _ => false,
        }
    }

    pub(super) fn tab_list<'a>(&self, list: &'a TabList) -> MutexGuard<'a, Vec<(String, String)>> {
        list.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The panels that asked for a tab of their own since this was last asked,
    /// as (plugin id, panel id).
    pub fn take_new_tabs(&self) -> Vec<(String, String)> {
        std::mem::take(&mut *self.tab_list(&self.new_tabs))
    }

    /// The tabbed panels a plugin took away since this was last asked.
    pub fn take_removed_tabs(&self) -> Vec<(String, String)> {
        std::mem::take(&mut *self.tab_list(&self.removed_tabs))
    }
}
