//! The Content Manager's table styles and the drawing (issue #324): loading a
//! library table style into the drawing as one undo step, with the text
//! style it uses. A style the drawing has under the same name that writes
//! otherwise is not replaced until the user agrees, as every table in it
//! would change; the tables in it follow the replacement. A text style of the
//! drawing with the same name is kept as it is; a missing one comes in.
//! Loading does not make the style current.

use loricad_commands::{SetTableStyles, SetTextStyles};
use loricad_content::library::{Stored, TableStyleDef};
use loricad_core::table_style_key;
use rust_i18n::t;

use crate::content_manager::Loaded;
use crate::dim_style_library::text_style_in;
use crate::state::AppState;

impl AppState {
    /// Loads the library's table style `name` into the drawing. Returns what
    /// to say, or the name of a style the drawing has that writes otherwise
    /// when `replace` is not set.
    pub(crate) fn load_library_table_style(&mut self, name: &str, replace: bool) -> Loaded {
        let found = self
            .defaults()
            .library
            .with(|lib| lib.find_live::<TableStyleDef>(name));
        let def = match found {
            Ok(Some(def)) => def,
            Ok(None) => {
                let said = t!("No table style is called \"%{name}\".", name = name);
                return Loaded::Said(said.into_owned());
            }
            Err(error) => return Loaded::Said(crate::content_library::error_text(&error)),
        };
        let drawing = def.drawing();
        let Some(mut style) = drawing.table_style(def.name()).cloned() else {
            return Loaded::Said(String::new());
        };
        let Some(text) = drawing.text_style(style.text_style).cloned() else {
            return Loaded::Said(String::new());
        };
        let document = self.session().document();
        let existing = TableStyleDef::from_drawing(document, def.name(), "");
        let mut text_styles = document.text_styles().to_vec();
        let mut next_text = document.next_text_style_id();
        let text_current = document.current_text_style();
        let mut tables = document.table_styles().to_vec();
        let current = document.current_table_style().name.clone();
        let said = match existing {
            Some(old) if old.same(&def) => {
                t!("The drawing already has \"%{name}\".", name = old.name()).into_owned()
            }
            Some(old) if !replace => return Loaded::Differs(old.name().to_owned()),
            found => {
                style.text_style = text_style_in(&mut text_styles, &mut next_text, &text);
                // The tables in the replaced style follow it, under its own name.
                let restyle = match found {
                    Some(old) => {
                        let key = table_style_key(old.name());
                        let Some(slot) =
                            tables.iter().position(|s| table_style_key(&s.name) == key)
                        else {
                            return Loaded::Said(String::new());
                        };
                        style.name = tables[slot].name.clone();
                        tables[slot] = style.clone();
                        Some(style.name.clone())
                    }
                    None => {
                        tables.push(style.clone());
                        None
                    }
                };
                let command = SetTableStyles::new("Load table style", tables, current);
                let command = match restyle {
                    Some(old) => command.restyling(old, style),
                    None => command,
                };
                self.interrupt_command();
                let session = &mut self.docs[self.active].session;
                let _ = session.transaction("Load table style", |tx| {
                    tx.perform(SetTextStyles::new(text_styles, text_current, next_text));
                    tx.perform(command);
                    Ok::<(), ()>(())
                });
                self.docs[self.active].prune_selection();
                t!("\"%{name}\" loaded into the drawing.", name = def.name()).into_owned()
            }
        };
        let _ = self
            .defaults()
            .library
            .with(|lib| lib.touch_shelved::<TableStyleDef>(def.name()));
        Loaded::Said(said)
    }
}
