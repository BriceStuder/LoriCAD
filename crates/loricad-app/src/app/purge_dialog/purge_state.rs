//! The Purge dialog's state: the page, the lists and the picture of the item
//! picked in the tree. It lives with the dialog (`purge_dialog.rs`) because it
//! holds an egui texture; `purge_cmd.rs` stays free of egui.

use loricad_core::purge::{blocked, purgeable, unnamed, Blocked, Item, Purgeable};

/// Which page of the dialog shows.
#[derive(Clone, Copy, Default, PartialEq)]
pub enum Tab {
    #[default]
    Purgeable,
    NonPurgeable,
}

/// The Purge dialog while it is open.
#[derive(Default)]
pub struct Dialog {
    pub open: bool,
    pub tab: Tab,
    /// What can go, and which of it is ticked.
    pub items: Vec<(Purgeable, bool)>,
    /// What stays, and why.
    pub blocked: Vec<Blocked>,
    /// The row of `blocked` that is open.
    pub detail: Option<usize>,
    /// The item picked in the tree, and its picture when it has one.
    pub selected: Option<Item>,
    pub preview: Option<(Item, eframe::egui::TextureHandle)>,
    /// How many zero-length objects and empty texts there are.
    pub zero_length: usize,
    pub empty_text: usize,
    /// A purge was started: list again once it is done.
    pub stale: bool,
}

impl crate::state::AppState {
    /// Open the Purge dialog on what can go now, nothing ticked.
    pub fn open_purge(&mut self) {
        self.command_dialogs.purge.items.clear();
        self.refresh_purge();
        self.command_dialogs.purge.open = true;
    }

    /// List what can go and what stays again, keeping the ticks of what is
    /// still there.
    pub fn refresh_purge(&mut self) {
        let doc = self.session().document();
        let (found, blocked) = (purgeable(doc), blocked(doc));
        let loose = unnamed(doc);
        let old = std::mem::take(&mut self.command_dialogs.purge.items);
        self.command_dialogs.purge.items = found
            .into_iter()
            .map(|p| {
                let ticked = old.iter().any(|(o, on)| o.item == p.item && *on);
                (p, ticked)
            })
            .collect();
        self.command_dialogs.purge.blocked = blocked;
        self.command_dialogs.purge.detail = None;
        self.command_dialogs.purge.selected = None;
        self.command_dialogs.purge.preview = None;
        self.command_dialogs.purge.zero_length = loose.zero_length.len();
        self.command_dialogs.purge.empty_text = loose.empty_text.len();
        self.command_dialogs.purge.stale = false;
    }
}
