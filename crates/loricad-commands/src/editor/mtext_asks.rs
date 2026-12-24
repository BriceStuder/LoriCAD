//! Typing text in place, in the text editor.

use loricad_core::{key, EntityId, MText};

use super::{Cancelled, Editor, Options, Prompt, Reply, Wants};

impl Editor {
    /// Open the in-place text editor on `text` and wait. `Some` is the text
    /// as it was accepted; `None` is the editor closed with nothing to keep.
    /// Esc is `Err(Cancelled)`, like any prompt.
    pub fn edit_mtext(&self, text: MText) -> Result<Option<MText>, Cancelled> {
        self.edit_mtext_of(None, text)
    }

    /// [`Self::edit_mtext`] on the text object `id`, which the drawing then
    /// leaves out while the editor shows its draft.
    pub fn edit_mtext_entity(&self, id: EntityId, text: MText) -> Result<Option<MText>, Cancelled> {
        self.edit_mtext_of(Some(id), text)
    }

    /// Like [`Self::edit_mtext`], for one line of plain text (the projection
    /// of a single-line text): Enter accepts, and nothing can be formatted.
    pub fn edit_line(&self, of: Option<EntityId>, text: MText) -> Result<Option<MText>, Cancelled> {
        self.edit_mtext_prompt(of, text, true, None, None)
    }

    /// Like [`Self::edit_mtext`], for a new text: `paper` is how many drawing
    /// units make one of paper when a scale zone sizes it, and the editor
    /// then shows heights as they are on paper.
    pub fn edit_new_mtext(
        &self,
        text: MText,
        paper: Option<f64>,
    ) -> Result<Option<MText>, Cancelled> {
        self.edit_mtext_prompt(None, text, false, None, paper)
    }

    fn edit_mtext_of(&self, of: Option<EntityId>, text: MText) -> Result<Option<MText>, Cancelled> {
        self.edit_mtext_prompt(of, text, false, None, None)
    }

    pub(super) fn edit_mtext_prompt(
        &self,
        of: Option<EntityId>,
        text: MText,
        single_line: bool,
        cell: Option<(usize, usize)>,
        paper: Option<f64>,
    ) -> Result<Option<MText>, Cancelled> {
        let options = Options::<()>::new(key!("Edit text"));
        let mut prompt = Prompt::new(Wants::MTextEditor, &options, None);
        prompt.mtext = Some(Box::new(text));
        prompt.mtext_of = of;
        prompt.single_line = single_line;
        prompt.mtext_cell = cell;
        prompt.mtext_paper = paper;
        match self.ask(prompt)? {
            Reply::MText(text) => Ok(Some(*text)),
            Reply::Enter => Ok(None),
            _ => Err(Cancelled),
        }
    }
}
