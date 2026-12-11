//! REFEDIT: editing a placed block reference in place, in the drawing's own
//! coordinates (a Block Editor session with a `reference_transform`), so it
//! is saved and closed by the same machinery; REFCLOSE asks Save or Discard.

use loricad_commands::{Answer, Options, Picked, Wording};
use loricad_core::{Entity, EntityId};
use loricad_ui::key;

use super::{push, BlockEditRequest};
use crate::state::AppState;

impl AppState {
    pub fn in_reference_editor(&self) -> bool {
        self.docs[self.active]
            .block_edit
            .as_ref()
            .is_some_and(|edit| edit.reference_transform.is_some())
    }

    pub fn in_isolated_block_editor(&self) -> bool {
        self.in_block_editor() && !self.in_reference_editor()
    }

    /// REFEDIT: use a single preselected insert or ask the user to pick one.
    pub fn refedit(&mut self) {
        if self.in_block_editor() {
            return;
        }
        if self.space() != loricad_canvas::Space::Model {
            self.tell(key!("REFEDIT is available in model space."));
            return;
        }
        let doc = &self.docs[self.active];
        let uid = doc.uid;
        let requests = self.block_requests.clone();
        self.start_command("REFEDIT", move |ed| {
            let mut implied = match ed.pickset() {
                [id] => Some(*id),
                _ => None,
            };
            loop {
                let entity = match implied.take() {
                    Some(id) => id,
                    None => {
                        match ed.ask_object(Options::<Picked>::new(key!("Select reference")))? {
                            Answer::Value(picked) => picked.id,
                            _ => return Ok(()),
                        }
                    }
                };
                if ed.read(move |doc| matches!(doc.get(entity), Some(Entity::Insert(_))))? {
                    push(
                        &requests,
                        BlockEditRequest::OpenReference { doc: uid, entity },
                    );
                    return Ok(());
                }
                ed.say(key!("Select a placed block or external reference."));
            }
        });
    }

    pub(super) fn open_reference_editor(&mut self, entity: EntityId) {
        let doc = &self.docs[self.active];
        if doc.block_edit.is_some() {
            return;
        }
        let document = doc.session.document();
        let Some(object) = document.object(entity) else {
            return;
        };
        let Entity::Insert(insert) = &object.entity else {
            return;
        };
        let id = insert.block.id;
        if document.is_xref_block(id) || insert.is_xref {
            self.tell(key!("REFEDIT cannot save external references. Edit the source drawing, then reload the reference."));
            return;
        }
        if !document.is_selectable(object) {
            self.tell(key!(
                "The selected reference is on a locked or hidden layer."
            ));
            return;
        }
        if insert.block.is_dynamic() {
            self.tell(key!("Use BEDIT to edit dynamic block definitions."));
            return;
        }
        let transform = insert.transform();
        let Some(editor) = document.reference_editor_document(id, transform) else {
            self.tell(key!("This reference transform cannot be edited in place."));
            return;
        };
        let name = insert.block.name.clone();
        self.begin_block_edit(id, name.clone(), editor, Some((entity, transform)));
        self.tell(Wording::new(
            key!(
                "Editing reference \"%{name}\" in place. Use REFCLOSE to save or discard changes."
            ),
            &[("name", &name)],
        ));
    }

    /// REFCLOSE requires an explicit choice. Enter or Esc leaves the session open.
    pub fn refclose(&mut self) {
        if !self.in_reference_editor() {
            return;
        }
        let uid = self.docs[self.active].uid;
        let requests = self.block_requests.clone();
        self.start_command("REFCLOSE", move |ed| {
            let options = Options::<String>::new(key!("Close reference editing"))
                .keyword(key!("Save"), "S")
                .keyword(key!("Discard"), "D");
            let save = match ed.ask_keyword(options)?.as_deref() {
                Some("Save") => true,
                Some("Discard") => false,
                _ => return Ok(()),
            };
            push(
                &requests,
                BlockEditRequest::CloseReference { doc: uid, save },
            );
            Ok(())
        });
    }
}
