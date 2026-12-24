//! What the plugins' ribbon buttons and right-click items need to know of the
//! selection and of what the plugins showed or hid at runtime.

use std::collections::BTreeSet;

use super::LoriCADApp;
use crate::plugins::menu_decl::Selected;
use crate::plugins::ribbon::{declared, follows_selection, Declared};

impl LoriCADApp {
    /// The kinds of the selected objects and their plugins' types, each once, in order (empty with
    /// nothing selected).
    pub(super) fn selected_kinds(&self) -> Vec<Selected> {
        let doc = &self.state.docs[self.state.active];
        let document = doc.session.document();
        let catalogue = &self.state.automation.plugin_objects;
        let selected = self.state.selection().iter();
        let kinds: BTreeSet<Selected> = selected
            .filter_map(|id| {
                Some(Selected {
                    kind: document.get(*id)?.kind(),
                    types: catalogue.all_of(document, *id).map(|k| k.id).collect(),
                })
            })
            .collect();
        kinds.into_iter().collect()
    }

    /// The plugins' ribbon buttons that show now. The selection is only looked
    /// at when a button follows it, because it is looked at every frame.
    pub(super) fn plugin_ribbon_buttons(&self) -> Vec<Declared> {
        let enabled = &self.state.settings.plugins_enabled;
        let selected = if follows_selection(&self.plugins_known, enabled) {
            self.selected_kinds()
        } else {
            Vec::new()
        };
        let overrides = self.state.automation.plugin_hub.ribbon_overrides();
        declared(&self.plugins_known, enabled, &selected, &overrides)
    }
}
