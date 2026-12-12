//! The Content Manager's text styles and the drawing (issue #324): loading
//! a library text style into the drawing as one undo step. A style the
//! drawing has under the same name that writes otherwise is not replaced
//! until the user agrees, as every text that uses it would change. Loading
//! does not make the style current.

use loricad_commands::SetTextStyles;
use loricad_content::library::{same_text_style, Stored, TextStyleDef};
use loricad_core::TextStyleId;
use rust_i18n::t;

use crate::content_manager::Loaded;
use crate::state::AppState;

impl AppState {
    /// Loads the library's text style `name` into the drawing. Returns what
    /// to say, or the name of a style the drawing has that writes otherwise
    /// when `replace` is not set.
    pub(crate) fn load_library_text_style(&mut self, name: &str, replace: bool) -> Loaded {
        let found = self
            .defaults()
            .library
            .with(|lib| lib.find_live::<TextStyleDef>(name));
        let def = match found {
            Ok(Some(def)) => def,
            Ok(None) => {
                let said = t!("No text style is called \"%{name}\".", name = name);
                return Loaded::Said(said.into_owned());
            }
            Err(error) => return Loaded::Said(crate::content_library::error_text(&error)),
        };
        let Some(mut style) = def.drawing().text_style_named(def.name()).cloned() else {
            return Loaded::Said(String::new());
        };
        let document = self.session().document();
        let mut styles = document.text_styles().to_vec();
        let mut next = document.next_text_style_id();
        let current = document.current_text_style();
        let old = styles
            .iter_mut()
            .find(|s| s.name.eq_ignore_ascii_case(&style.name));
        let said = match old {
            Some(old) if same_text_style(old, &style) => {
                t!("The drawing already has \"%{name}\".", name = old.name).into_owned()
            }
            Some(old) if !replace => return Loaded::Differs(old.name.clone()),
            found => {
                match found {
                    // The drawing's own name and id stay, so what uses it follows.
                    Some(old) => {
                        style.id = old.id;
                        style.name = old.name.clone();
                        *old = style;
                    }
                    None => {
                        style.id = TextStyleId(next);
                        next = next.saturating_add(1);
                        styles.push(style);
                    }
                }
                self.perform(SetTextStyles::new(styles, current, next));
                t!("\"%{name}\" loaded into the drawing.", name = def.name()).into_owned()
            }
        };
        let _ = self
            .defaults()
            .library
            .with(|lib| lib.touch_shelved::<TextStyleDef>(def.name()));
        Loaded::Said(said)
    }
}
