//! What a double-click on an object does.

use loricad_core::{Entity, EntityId, Point};

use super::LoriCADApp;
use crate::plugins::{PickedObject, Registered};
use crate::state::AppState;

impl AppState {
    /// The command the first plugin that made something of `id` declares for a
    /// double-click (`double_click` of its `[[object]]`), if it can run now:
    /// else the object is what it is without the plugin.
    pub(crate) fn plugin_double_click(&self, id: EntityId) -> Option<(Registered, PickedObject)> {
        let (document, automation) = (self.session().document(), &self.automation);
        let mut types = automation.plugin_objects.all_of(document, id);
        let command = types.find_map(|kind| {
            let name = kind.decl.double_click.as_deref()?;
            let command = automation.plugin_hub.find(name)?;
            (command.port.id == kind.plugin).then_some(command)
        })?;
        Some((command, self.picked_object(id)?))
    }

    /// `id` as the object a plugin's command is started on, at the pointer.
    fn picked_object(&self, id: EntityId) -> Option<PickedObject> {
        let kind = self.session().document().get(id)?.kind();
        let at = self.pointer.cursor.unwrap_or(Point::new(0.0, 0.0));
        Some(PickedObject { id, at, kind })
    }

    /// The object a command picked from the right-click menu is for: the one
    /// selected. With more there is no telling which.
    pub(crate) fn one_selected(&self) -> Option<PickedObject> {
        let mut selected = self.selection().iter();
        let only = selected.next().filter(|_| selected.next().is_none())?;
        self.picked_object(*only)
    }
}

impl LoriCADApp {
    /// Double-clicking a text or a dimension edits its words, as TEXTEDIT
    /// would, a table edits the cell under the pointer, and a block reference
    /// opens its block in the Block Editor, or its attribute editor when it
    /// carries attributes.
    pub(super) fn edit_double_clicked(&mut self, id: EntityId) {
        if let Some((command, picked)) = self.state.plugin_double_click(id) {
            if !self.state.command_running() {
                self.state.docs[self.state.active].selection = [id].into();
                (self.state).start_plugin_command_on(command, Some(picked));
            }
            return;
        }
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
