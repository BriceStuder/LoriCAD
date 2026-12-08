//! Asking the app to open the image dialogs.

use loricad_core::{ImageAdjustDraft, ImageAttachDraft, TableInsertDraft};

use loricad_core::key;

use super::{Cancelled, Editor, Options, Prompt, Reply, Wants};

impl Editor {
    /// Open the Attach Image dialog on `draft`; the answer is what OK held.
    pub fn ask_image_attach(&self, draft: ImageAttachDraft) -> Result<ImageAttachDraft, Cancelled> {
        let options = Options::<()>::new(key!("Attach Image"));
        let mut prompt = Prompt::new(Wants::ImageAttachDialog, &options, None);
        prompt.image_attach = Some(Box::new(draft));
        match self.ask(prompt)? {
            Reply::ImageAttach(draft) => Ok(*draft),
            _ => Err(Cancelled),
        }
    }

    /// Open the Image Adjust dialog on `draft`; the answer is what OK held.
    pub fn ask_image_adjust(&self, draft: ImageAdjustDraft) -> Result<ImageAdjustDraft, Cancelled> {
        let options = Options::<()>::new(key!("Image Adjust"));
        let mut prompt = Prompt::new(Wants::ImageAdjustDialog, &options, None);
        prompt.image_adjust = Some(Box::new(draft));
        match self.ask(prompt)? {
            Reply::ImageAdjust(draft) => Ok(*draft),
            _ => Err(Cancelled),
        }
    }

    /// Open the Insert Table dialog on `draft`; the answer is what OK held.
    pub fn ask_table_insert(&self, draft: TableInsertDraft) -> Result<TableInsertDraft, Cancelled> {
        let options = Options::<()>::new(key!("Insert Table"));
        let mut prompt = Prompt::new(Wants::TableInsertDialog, &options, None);
        prompt.table_insert = Some(Box::new(draft));
        match self.ask(prompt)? {
            Reply::TableInsert(draft) => Ok(*draft),
            _ => Err(Cancelled),
        }
    }
}
