//! What a double-click on an object does.

use loricad_core::{Entity, EntityId};

use super::LoriCADApp;

impl LoriCADApp {
    /// Double-clicking a text or a dimension edits its words, as TEXTEDIT
    /// would, a table edits the cell under the pointer, and a block reference
    /// opens its block in the Block Editor, or its attribute editor when it
    /// carries attributes.
    pub(super) fn edit_double_clicked(&mut self, id: EntityId) {
        let doc = &self.state.docs[self.state.active];
        let (command, table) = match doc.session.document().get(id) {
            Some(Entity::MText(_) | Entity::Text(_) | Entity::Dimension(_)) => {
                (Some("annotate.textedit"), false)
            }
            Some(Entity::Table(_)) => (Some("annotate.tableedit"), true),
            Some(Entity::Insert(i)) if !i.attributes.is_empty() => (Some("block.attedit"), false),
            Some(Entity::Insert(_)) => (Some("block.edit"), false),
            _ => (None, false),
        };
        let Some(command) = command.filter(|_| !self.state.command_running()) else {
            return;
        };
        let doc = &mut self.state.docs[self.state.active];
        doc.selection.clear();
        doc.selection.insert(id);
        self.run(command);
        // The command asks for a table cell: the one that was clicked.
        if let (true, Some(at)) = (table, self.state.pointer.cursor) {
            self.state.answer_object(at, Some(id), false);
        }
    }
}
