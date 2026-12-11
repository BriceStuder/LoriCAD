//! BCLOSE: leaving the Block Editor, asking first about unsaved changes.

use crate::state::AppState;

impl AppState {
    /// BCLOSE: leave the Block Editor, asking first whether to save
    /// unsaved changes.
    pub fn bclose(&mut self) {
        let doc = &self.docs[self.active];
        if doc.block_edit.is_none() {
            return;
        }
        // A block file has nothing to go back to: closing the editor closes
        // the tab, asking about unsaved changes as for a drawing.
        if doc.lcblock.is_some() {
            return self.request_close(self.active);
        }
        if !doc.session.is_modified() {
            return self.close_block_editor(false);
        }
        self.ask_to_save_block(self.active);
    }

    /// Ask, in a dialog, what to do with the block's unsaved changes.
    pub(super) fn ask_to_save_block(&mut self, index: usize) {
        self.abort_command();
        if let Some(edit) = self.docs.get_mut(index).and_then(|d| d.block_edit.as_mut()) {
            edit.closing = true;
        }
    }

    /// The answer to that question: Save closes the Block Editor after
    /// saving, Discard closes it without, Cancel stays in it.
    pub fn answer_block_close(&mut self, choice: crate::files::Choice) {
        use crate::files::Choice;
        let Some(edit) = self.docs[self.active].block_edit.as_mut() else {
            return;
        };
        edit.closing = false;
        match choice {
            Choice::Save => self.close_block_editor(true),
            Choice::Discard => self.close_block_editor(false),
            Choice::Cancel => {}
        }
    }
}
