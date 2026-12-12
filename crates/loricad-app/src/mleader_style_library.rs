//! The Content Manager's multileader styles and the drawing (issue #324):
//! loading a library multileader style into the drawing as one undo step,
//! with the text style and the leader linetype it uses. A style the drawing
//! has under the same name that writes otherwise is not replaced until the
//! user agrees, as every multileader that uses it would change. A text style
//! or linetype of the drawing with the same name is kept as it is; a missing
//! one comes in. Loading does not make the style current.

use loricad_commands::{SetLinetypes, SetMLeaderStyles, SetTextStyles};
use loricad_content::library::{MLeaderStyleDef, Stored};
use loricad_core::{Attr, Linetype, MLeaderStyleId};
use rust_i18n::t;

use crate::content_manager::Loaded;
use crate::dim_style_library::text_style_in;
use crate::state::AppState;

impl AppState {
    /// Loads the library's multileader style `name` into the drawing. Returns
    /// what to say, or the name of a style the drawing has that writes
    /// otherwise when `replace` is not set.
    pub(crate) fn load_library_mleader_style(&mut self, name: &str, replace: bool) -> Loaded {
        let found = self
            .defaults()
            .library
            .with(|lib| lib.find_live::<MLeaderStyleDef>(name));
        let def = match found {
            Ok(Some(def)) => def,
            Ok(None) => {
                let said = t!("No multileader style is called \"%{name}\".", name = name);
                return Loaded::Said(said.into_owned());
            }
            Err(error) => return Loaded::Said(crate::content_library::error_text(&error)),
        };
        let drawing = def.drawing();
        let Some(mut style) = drawing.mleader_style_named(def.name()).cloned() else {
            return Loaded::Said(String::new());
        };
        let Some(text) = drawing.text_style(style.content.text_style).cloned() else {
            return Loaded::Said(String::new());
        };
        let line: Option<Linetype> = match &style.leader_linetype {
            Attr::Set(id) if !id.is_special() => match drawing.linetypes().get(*id) {
                Some(record) => Some(record.clone()),
                None => return Loaded::Said(String::new()),
            },
            _ => None,
        };
        let document = self.session().document();
        let existing = MLeaderStyleDef::from_drawing(document, def.name(), "");
        let mut text_styles = document.text_styles().to_vec();
        let mut next_text = document.next_text_style_id();
        let text_current = document.current_text_style();
        let mut table = document.linetypes().clone();
        let scale = document.linetype_scale();
        let mut styles = document.mleader_styles().to_vec();
        let current = document.current_mleader_style();
        let mut next_style = document.next_mleader_style_id();
        let mut edits = Vec::new();
        let said = match existing {
            Some(old) if old.same(&def) => {
                t!("The drawing already has \"%{name}\".", name = old.name()).into_owned()
            }
            Some(old) if !replace => return Loaded::Differs(old.name().to_owned()),
            found => {
                style.content.text_style = text_style_in(&mut text_styles, &mut next_text, &text);
                if let Some(record) = &line {
                    let known = table.named(&record.name).map(|r| r.id);
                    let id = match known {
                        Some(id) => id,
                        None => match table.add(
                            &record.name,
                            &record.description,
                            record.elements.clone(),
                        ) {
                            Ok(id) => id,
                            Err(error) => return Loaded::Said(error.to_string()),
                        },
                    };
                    style.leader_linetype = Attr::Set(id);
                }
                match found {
                    // The drawing's own name and id stay, so what uses it follows.
                    Some(old) => {
                        let Some(slot) = styles
                            .iter()
                            .position(|s| s.name.eq_ignore_ascii_case(old.name()))
                        else {
                            return Loaded::Said(String::new());
                        };
                        style.id = styles[slot].id;
                        style.name = styles[slot].name.clone();
                        edits = document.restyled_mleaders(&style.name, &style);
                        styles[slot] = style;
                    }
                    None => {
                        style.id = MLeaderStyleId(next_style);
                        next_style = next_style.saturating_add(1);
                        styles.push(style);
                    }
                }
                self.interrupt_command();
                let session = &mut self.docs[self.active].session;
                let _ = session.transaction("Load multileader style", |tx| {
                    tx.perform(SetTextStyles::new(text_styles, text_current, next_text));
                    tx.perform(SetLinetypes::new(table, scale));
                    tx.perform(SetMLeaderStyles::new(
                        "Load multileader style",
                        styles,
                        current,
                        next_style,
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
            .with(|lib| lib.touch_shelved::<MLeaderStyleDef>(def.name()));
        Loaded::Said(said)
    }
}
