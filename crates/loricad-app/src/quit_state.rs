//! Closing: the question about unsaved changes, and whether the program is
//! on its way out.

use crate::files::Confirm;

#[derive(Default)]
pub struct QuitState {
    /// A question about unsaved changes waiting for the user's answer.
    pub confirm: Option<Confirm>,
    /// The user asked to quit (Exit command); the app acts on it.
    pub exit_requested: bool,
    /// Every unsaved change has been dealt with: the window may close.
    pub exit_ok: bool,
}
