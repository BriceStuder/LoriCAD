//! The blocks last inserted, for the palette's Recent tab: those of the
//! library and those of a drawing, newest first. Every way of inserting a
//! block notes it here (the palette, INSERT, LIBINSERT, the Content
//! Manager); the list is kept with the user's settings.

use opendraft_commands::Editor;
use opendraft_content::blocks_payload::BlockUuid;
use serde::{Deserialize, Serialize};

use crate::defaults::EditorDefaults;

/// Most blocks the list keeps.
pub const KEPT: usize = 30;

/// The storage key of the list.
const KEY: &str = "blocks_palette_recent";

/// A block inserted: a library block by id, or a drawing's block by name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RecentBlock {
    Library(BlockUuid),
    Drawing(String),
}

impl RecentBlock {
    fn same_as(&self, other: &RecentBlock) -> bool {
        match (self, other) {
            (RecentBlock::Drawing(a), RecentBlock::Drawing(b)) => a.eq_ignore_ascii_case(b),
            _ => self == other,
        }
    }
}

/// `list` with `block` at its head, once, and no more than [`KEPT`].
pub fn noted(list: &mut Vec<RecentBlock>, block: RecentBlock) {
    list.retain(|b| !b.same_as(&block));
    list.insert(0, block);
    list.truncate(KEPT);
}

/// Notes `block` as just inserted, from a command.
pub fn note(ed: &Editor, block: RecentBlock) {
    ed.defaults()
        .recent_blocks
        .change(|list| noted(list, block));
}

/// The list saved by the last run (empty when there is none).
pub fn load(storage: Option<&dyn eframe::Storage>) -> Vec<RecentBlock> {
    storage
        .and_then(|s| s.get_string(KEY))
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn save(list: &[RecentBlock], storage: &mut dyn eframe::Storage) {
    if let Ok(text) = serde_json::to_string(list) {
        storage.set_string(KEY, text);
    }
}
