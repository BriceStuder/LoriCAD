//! Undoable switch of whether annotations take their size from scale zones.

use loricad_core::Document;

use crate::{Action, Changes};

/// Turn the drawing's automatic sizing by scale zones on or off.
pub struct SetZoneSizing {
    /// Applying and reverting both swap, so each leaves the other state ready.
    on: Option<bool>,
}

impl SetZoneSizing {
    pub fn new(on: bool) -> Self {
        Self { on: Some(on) }
    }

    fn swap(&mut self, doc: &mut Document) {
        self.on = doc.set_zone_sizing(self.on);
    }
}

impl Action for SetZoneSizing {
    fn name(&self) -> String {
        "Automatic sizing".to_owned()
    }

    fn apply(&mut self, doc: &mut Document) {
        self.swap(doc);
    }

    fn revert(&mut self, doc: &mut Document) {
        self.swap(doc);
    }

    /// Nothing drawn changes: only what is drawn next.
    fn changes(&self) -> Changes {
        Changes::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Session;

    #[test]
    fn the_choice_is_undone_to_never_chosen_and_marks_the_drawing_modified() {
        let mut session = Session::default();
        session.perform(SetZoneSizing::new(false));
        assert_eq!(session.document().zone_sizing(), Some(false));
        assert!(session.is_modified());
        session.undo();
        assert_eq!(session.document().zone_sizing(), None);
        assert!(!session.is_modified());
    }
}
