//! What the running program keeps for automation and for telling its commands
//! apart: the file operations callers asked for, the event log, the replies to
//! keyed operations, and how the last few commands ended.

use loricad_commands::Outcome;

use super::{EventLog, FileOps, Replays};

#[derive(Default)]
pub struct AutomationState {
    /// File operations automation has asked for (see `file_ops.rs`).
    pub(crate) file_ops: FileOps,
    /// What happened lately, for `events.poll`.
    pub(crate) events: EventLog,
    /// What keyed automation operations did, so a repeat does nothing.
    pub(crate) replays: Replays,
    /// Counts the commands started with `start_command`, so something can
    /// tell "this one" from the next.
    pub(crate) command_serial: u64,
    /// How the last few commands ended, by serial.
    pub(crate) command_ends: Vec<(u64, Outcome)>,
    /// The commands the running plugins have registered.
    pub(crate) plugin_hub: std::sync::Arc<crate::plugins::Hub>,
    /// The types of object the installed plugins declare.
    pub(crate) plugin_objects: crate::plugins::Catalogue,
    /// Edits plugins are being asked about in the background.
    pub(crate) plugin_reviews: Vec<crate::plugins::Reviewing>,
}
