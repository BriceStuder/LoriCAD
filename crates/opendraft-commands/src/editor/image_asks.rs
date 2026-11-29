//! Asking the app to open the Attach Image dialog.

use opendraft_core::ImageAttachDraft;

use super::{Cancelled, Editor, Options, Prompt, Reply, Wants};

impl Editor {
    /// Open the Attach Image dialog on `draft`; the answer is what OK held.
    pub fn ask_image_attach(&self, draft: ImageAttachDraft) -> Result<ImageAttachDraft, Cancelled> {
        let options = Options::<()>::new("Attach Image");
        let mut prompt = Prompt::new(Wants::ImageAttachDialog, &options, None);
        prompt.image_attach = Some(Box::new(draft));
        match self.ask(prompt)? {
            Reply::ImageAttach(draft) => Ok(*draft),
            _ => Err(Cancelled),
        }
    }
}
