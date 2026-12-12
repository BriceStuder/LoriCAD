//! Multileader styles in the Content Manager (issue #324): the user's own (My
//! multileader styles, with folders) and the drawing's (This drawing), which
//! can be added to the library, shown through the shared `shelf` code as a
//! list. There is no Built-in place and no import: a style comes into the
//! library from a drawing. A double-click loads the style into the drawing,
//! with the text style and leader linetype it uses (the app asks before
//! replacing one of the same name that writes otherwise); it does not make
//! it current.

use loricad_content::library::{MLeaderStyleDef, MLeaderStyles, Stored};
use loricad_core::units::format_length;
use loricad_core::Document;
use loricad_ui::{icons, key};
use rust_i18n::t;

use super::actions::Action;
use super::shelf::{ShelfAction, ShelfKind, ShelfPlace, ShelfState, Words, UNUSED};
use super::{Place, Request, Window};

impl ShelfKind for MLeaderStyles {
    type Def = MLeaderStyleDef;
    const REAL_SIZE: bool = false;
    const BUILT_IN: bool = false;
    const PICTURES: bool = false;
    const UNITS: bool = false;
    const FACTS_HEADING: &'static str = key!("Text");
    const MANAGER: Option<(&'static str, &'static str)> = Some((
        "annotate.mleaderstyle",
        key!("Open the Multileader Style Manager"),
    ));
    const WORDS: Words = Words {
        heading: key!("Multileader styles"),
        mine: key!("My multileader styles"),
        built_in: UNUSED,
        favourites: key!("Favourite multileader styles"),
        recent: key!("Multileader styles loaded recently"),
        trash: key!("Multileader styles in the Trash"),
        empty_mine: key!(
            "Nothing here yet. Add a multileader style from This drawing with Add to library."
        ),
        empty_favourites: key!("No favourites yet: pick a multileader style and choose Favourite."),
        empty_recent: key!(
            "No multileader style loaded yet: the multileader styles you load come here."
        ),
        delete_folder: key!("Delete (multileader styles go to the Trash)"),
        details_hint: key!(
            "Choose a multileader style to see its details. Double-click a multileader style to load it into the drawing."
        ),
        use_it: key!("Load into the drawing"),
        search: key!("Search multileader styles"),
        import_tip: UNUSED,
        import_title: UNUSED,
        import_from: UNUSED,
        none_in_file: UNUSED,
        no_match: UNUSED,
        point_at: UNUSED,
        tick: UNUSED,
        imported: UNUSED,
        moved_to_mine: key!("Moved to My multileader styles."),
        drawing: key!("Multileader styles of this drawing"),
        empty_drawing: UNUSED,
        built_in_same: UNUSED,
        built_in_differs: UNUSED,
        library_differs: key!(
            "It writes otherwise than the library's multileader style of this name."
        ),
        built_in_taken: UNUSED,
        library_taken: key!("The library's \"%{name}\" writes otherwise:"),
        nothing_to_add: UNUSED,
        added: key!("\"%{name}\" added to My multileader styles."),
        not_in_drawing: key!("This drawing has no multileader style \"%{name}\"."),
        icon: icons::ANNOTATE_MLEADERSTYLE,
        id: "cm_mleader_styles",
    };

    fn metric(def: &MLeaderStyleDef) -> bool {
        def.metric()
    }

    fn facts(def: &MLeaderStyleDef) -> String {
        let drawing = def.drawing();
        let Some(style) = drawing.mleader_style_named(def.name()) else {
            return String::new();
        };
        let Some(text) = drawing.text_style(style.content.text_style) else {
            return String::new();
        };
        let (font, _, _) = text.font.name_and_flags();
        t!(
            "%{font}, height %{height}",
            font = font,
            height = format_length(drawing.units(), style.content.text_height)
        )
        .into_owned()
    }

    fn wrap(place: ShelfPlace) -> Place {
        Place::MLeaderStyles(place)
    }

    fn unwrap(place: &Place) -> Option<&ShelfPlace> {
        match place {
            Place::MLeaderStyles(p) => Some(p),
            _ => None,
        }
    }

    fn act(action: ShelfAction) -> Action {
        Action::MLeaderStyle(action)
    }

    fn state(window: &mut Window) -> &mut ShelfState<MLeaderStyleDef> {
        &mut window.mleader_styles
    }

    fn state_ref(window: &Window) -> &ShelfState<MLeaderStyleDef> {
        &window.mleader_styles
    }

    fn use_it(name: String, replace: bool) -> Request {
        Request::LoadMLeaderStyle(name, replace)
    }

    fn of_drawing(doc: &Document) -> Vec<(MLeaderStyleDef, String)> {
        let mut found: Vec<(MLeaderStyleDef, String)> = doc
            .mleader_styles()
            .iter()
            .filter_map(|style| {
                let def = MLeaderStyleDef::from_drawing(doc, &style.name, "")?;
                let uses = if doc.mleader_style_in_use(&style.name) {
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

    fn same(a: &MLeaderStyleDef, b: &MLeaderStyleDef) -> bool {
        a.same(b)
    }

    fn not_storable(_def: &MLeaderStyleDef) -> Option<String> {
        None
    }
}

#[cfg(test)]
#[path = "mleader_style_tests.rs"]
mod tests;
