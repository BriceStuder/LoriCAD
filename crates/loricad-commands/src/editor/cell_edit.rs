//! Editing the text of one table cell in place.

use loricad_core::{EntityId, MText};

use super::{Cancelled, Editor};

impl Editor {
    /// Like [`Self::edit_line`], for cell (`row`, `column`) of the table `id`:
    /// the drawing leaves out only that cell's text while the draft is shown,
    /// and a draft emptied of words is accepted, to clear the cell.
    pub fn edit_cell(
        &self,
        id: EntityId,
        cell: (usize, usize),
        text: MText,
    ) -> Result<Option<MText>, Cancelled> {
        self.edit_mtext_prompt(Some(id), text, true, Some(cell), None)
    }
}
