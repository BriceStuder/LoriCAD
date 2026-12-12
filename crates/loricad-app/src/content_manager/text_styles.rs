//! Text styles in the Content Manager (issue #324): the user's own (My text
//! styles, with folders) and the drawing's (This drawing), which can be
//! added to the library, shown through the shared `shelf` code as a list.
//! There is no Built-in place (Standard is in every drawing) and no import:
//! a style comes into the library from a drawing. A double-click loads the
//! style into the drawing (the app asks before replacing one of the same
//! name that writes otherwise); it does not make it current.

use loricad_content::library::{Stored, TextStyleDef, TextStyles};
use loricad_core::units::format_length;
use loricad_core::Document;
use loricad_ui::{icons, key};
use rust_i18n::t;

use super::actions::Action;
use super::shelf::{ShelfAction, ShelfKind, ShelfPlace, ShelfState, Words, UNUSED};
use super::{Place, Request, Window};

impl ShelfKind for TextStyles {
    type Def = TextStyleDef;
    const REAL_SIZE: bool = false;
    const BUILT_IN: bool = false;
    const PICTURES: bool = false;
    const UNITS: bool = false;
    const FACTS_HEADING: &'static str = key!("Font");
    const MANAGER: Option<(&'static str, &'static str)> =
        Some(("annotate.textstyle", key!("Open the Text Style dialog")));
    const WORDS: Words = Words {
        heading: key!("Text styles"),
        mine: key!("My text styles"),
        built_in: UNUSED,
        favourites: key!("Favourite text styles"),
        recent: key!("Text styles loaded recently"),
        trash: key!("Text styles in the Trash"),
        empty_mine: key!(
            "Nothing here yet. Add a text style from This drawing with Add to library."
        ),
        empty_favourites: key!("No favourites yet: pick a text style and choose Favourite."),
        empty_recent: key!("No text style loaded yet: the text styles you load come here."),
        delete_folder: key!("Delete (text styles go to the Trash)"),
        details_hint: key!(
            "Choose a text style to see its details. Double-click a text style to load it into the drawing."
        ),
        use_it: key!("Load into the drawing"),
        search: key!("Search text styles"),
        import_tip: UNUSED,
        import_title: UNUSED,
        import_from: UNUSED,
        none_in_file: UNUSED,
        no_match: UNUSED,
        point_at: UNUSED,
        tick: UNUSED,
        imported: UNUSED,
        moved_to_mine: key!("Moved to My text styles."),
        drawing: key!("Text styles of this drawing"),
        empty_drawing: UNUSED,
        built_in_same: UNUSED,
        built_in_differs: UNUSED,
        library_differs: key!("It writes otherwise than the library's text style of this name."),
        built_in_taken: UNUSED,
        library_taken: key!("The library's \"%{name}\" writes otherwise:"),
        nothing_to_add: UNUSED,
        added: key!("\"%{name}\" added to My text styles."),
        not_in_drawing: key!("This drawing has no text style \"%{name}\"."),
        icon: icons::ANNOTATE_TEXTSTYLE,
        id: "cm_text_styles",
    };

    fn metric(def: &TextStyleDef) -> bool {
        def.metric()
    }

    fn facts(def: &TextStyleDef) -> String {
        let Some(style) = def.drawing().text_style_named(def.name()) else {
            return String::new();
        };
        let (font, _, _) = style.font.name_and_flags();
        match style.fixed_height {
            Some(height) => t!(
                "%{font}, height %{height}",
                font = font,
                height = format_length(def.drawing().units(), height)
            )
            .into_owned(),
            None => font,
        }
    }

    fn wrap(place: ShelfPlace) -> Place {
        Place::TextStyles(place)
    }

    fn unwrap(place: &Place) -> Option<&ShelfPlace> {
        match place {
            Place::TextStyles(p) => Some(p),
            _ => None,
        }
    }

    fn act(action: ShelfAction) -> Action {
        Action::TextStyle(action)
    }

    fn state(window: &mut Window) -> &mut ShelfState<TextStyleDef> {
        &mut window.text_styles
    }

    fn state_ref(window: &Window) -> &ShelfState<TextStyleDef> {
        &window.text_styles
    }

    fn use_it(name: String, replace: bool) -> Request {
        Request::LoadTextStyle(name, replace)
    }

    fn of_drawing(doc: &Document) -> Vec<(TextStyleDef, String)> {
        let mut found: Vec<(TextStyleDef, String)> = doc
            .text_styles()
            .iter()
            .filter_map(|style| {
                let def = TextStyleDef::from_drawing(doc, &style.name, "")?;
                let uses = if doc.text_style_in_use(style.id) {
                    t!("Used in the drawing.")
                } else {
                    t!("Not used in the drawing.")
                };
                Some((def, uses.into_owned()))
            })
            .collect();
        found.sort_by_key(|(d, _)| d.name().to_lowercase());
        found
    }

    fn same(a: &TextStyleDef, b: &TextStyleDef) -> bool {
        a.same(b)
    }

    fn not_storable(_def: &TextStyleDef) -> Option<String> {
        None
    }
}

#[cfg(test)]
#[path = "text_style_tests.rs"]
mod tests;
