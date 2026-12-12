//! The Content Manager's dimension styles and the drawing (issue #324):
//! loading a library dimension style into the drawing as one undo step,
//! with the text style it uses. A style the drawing has under the same name
//! that writes otherwise is not replaced until the user agrees, as every
//! dimension that uses it would change. A text style of the drawing with the
//! same name is kept as it is; a missing one comes in. Loading does not make
//! the style current.

use loricad_commands::{SetDimStyles, SetTextStyles};
use loricad_content::library::{DimStyleDef, Stored};
use loricad_core::TextStyleId;
use rust_i18n::t;

use crate::content_manager::Loaded;
use crate::state::AppState;

impl AppState {
    /// Loads the library's dimension style `name` into the drawing. Returns
    /// what to say, or the name of a style the drawing has that writes
    /// otherwise when `replace` is not set.
    pub(crate) fn load_library_dim_style(&mut self, name: &str, replace: bool) -> Loaded {
        let found = self
            .defaults()
            .library
            .with(|lib| lib.find_live::<DimStyleDef>(name));
        let def = match found {
            Ok(Some(def)) => def,
            Ok(None) => {
                let said = t!("No dimension style is called \"%{name}\".", name = name);
                return Loaded::Said(said.into_owned());
            }
            Err(error) => return Loaded::Said(error.to_string()),
        };
        let drawing = def.drawing();
        let Some(mut style) = drawing.dim_style_named(def.name()).cloned() else {
            return Loaded::Said(String::new());
        };
        let Some(text) = drawing.text_style(style.text_style).cloned() else {
            return Loaded::Said(String::new());
        };
        let document = self.session().document();
        let existing = DimStyleDef::from_drawing(document, def.name(), "");
        let mut text_styles = document.text_styles().to_vec();
        let mut next_text = document.next_text_style_id();
        let text_current = document.current_text_style();
        let mut dims = document.dim_styles().to_vec();
        let mut current = document.dim_style().clone();
        let mut edits = Vec::new();
        let said = match existing {
            Some(old) if old.same(&def) => {
                t!("The drawing already has \"%{name}\".", name = old.name()).into_owned()
            }
            Some(old) if !replace => return Loaded::Differs(old.name().to_owned()),
            found => {
                // The drawing's own text style of that name stays; a missing one comes in.
                let text_id = match text_styles
                    .iter()
                    .find(|s| s.name.eq_ignore_ascii_case(&text.name))
                {
                    Some(own) => own.id,
                    None => {
                        let id = TextStyleId(next_text);
                        next_text = next_text.saturating_add(1);
                        let mut added = text.clone();
                        added.id = id;
                        text_styles.push(added);
                        id
                    }
                };
                style.text_style = text_id;
                match found {
                    // The drawing's own name stays, so what uses it follows.
                    Some(old) => {
                        style.name = old.name().to_owned();
                        edits = document.restyled_dimensions(&style.name, &style);
                        if current.name.eq_ignore_ascii_case(&style.name) {
                            current = style.clone();
                        }
                        if let Some(slot) = dims
                            .iter_mut()
                            .find(|s| s.name.eq_ignore_ascii_case(&style.name))
                        {
                            *slot = style;
                        }
                    }
                    None => dims.push(style),
                }
                self.interrupt_command();
                let session = &mut self.docs[self.active].session;
                let _ = session.transaction("Load dimension style", |tx| {
                    tx.perform(SetTextStyles::new(text_styles, text_current, next_text));
                    tx.perform(SetDimStyles::new(
                        "Load dimension style",
                        dims,
                        current,
                        edits,
                    ));
                    Ok::<(), ()>(())
                });
                self.docs[self.active].prune_selection();
                t!("\"%{name}\" loaded into the drawing.", name = def.name()).into_owned()
            }
        };
        let _ = self
            .defaults()
            .library
            .with(|lib| lib.touch_shelved::<DimStyleDef>(def.name()));
        Loaded::Said(said)
    }
}
