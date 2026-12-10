//! The Content Manager's linetypes and the drawing (issue #324): importing a
//! `.lin` file into the library, and loading a built-in or library linetype
//! into the drawing, sized for its `MEASUREMENT`, as one undo step. A
//! linetype the drawing has under the same name with another pattern is not
//! replaced until the user agrees, as everything that uses it would change.

use std::sync::Arc;

use loricad_core::linetype::LinetypeDef;
use rust_i18n::t;

use crate::content_manager::{Linetypes, Loaded};
use crate::state::AppState;

impl AppState {
    /// Asks for a `.lin` file and offers its linetypes to the Content
    /// Manager for import.
    pub(crate) fn pick_linetypes_to_import(&mut self) {
        const LIN: crate::picker::Filter = ("Linetype files", &["lin"]);
        let title = t!("Import linetypes");
        let Some(path) = self.picker.open_file(&title, None, LIN) else {
            return;
        };
        let file = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let content = &mut self.command_dialogs.content;
        match std::fs::read(&path) {
            // AutoCAD's own .lin files are not all UTF-8: only descriptions
            // can lose a character, never the lengths.
            Ok(bytes) => {
                let text = String::from_utf8_lossy(&bytes);
                content.start_shelf_import::<Linetypes>(&file, &text);
            }
            Err(error) => content.say(format!("Could not read {file}: {error}")),
        }
    }

    /// Loads the built-in or library linetype `name` into the drawing.
    /// Returns what to say, or the name of a linetype the drawing has with
    /// another pattern when `replace` is not set.
    pub(crate) fn load_library_linetype(&mut self, name: &str, replace: bool) -> Loaded {
        let library = Arc::clone(self.defaults());
        let stock = LinetypeDef::stock()
            .into_iter()
            .find(|d| d.name.eq_ignore_ascii_case(name));
        let def = match stock {
            Some(def) => Some(def),
            None => library
                .library
                .with(|lib| lib.find_live::<LinetypeDef>(name))
                .unwrap_or(None),
        };
        let Some(def) = def else {
            let said = t!("No linetype is called \"%{name}\".", name = name);
            return Loaded::Said(said.into_owned());
        };
        let document = self.session().document();
        let elements = def.for_drawing(document.units().metric());
        let mut table = document.linetypes().clone();
        let scale = document.linetype_scale();
        let said = match table.named(&def.name) {
            Some(record) if record.elements == elements => {
                t!("The drawing already has \"%{name}\".", name = record.name).into_owned()
            }
            Some(record) if !replace => return Loaded::Differs(record.name.clone()),
            _ => {
                if let Err(error) = table.load_definition(&def.name, &def.description, elements) {
                    return Loaded::Said(error.to_string());
                }
                self.set_linetypes(table, scale);
                let mut said = t!("\"%{name}\" loaded into the drawing.", name = def.name);
                if def.complex {
                    said = format!("{said} {}", t!("Its text or shapes are not drawn yet.")).into();
                }
                said.into_owned()
            }
        };
        // Recent is a convenience: a library that cannot be written to does
        // not stop the load.
        let _ = library
            .library
            .with(|lib| lib.touch_shelved::<LinetypeDef>(&def.name));
        Loaded::Said(said)
    }
}
