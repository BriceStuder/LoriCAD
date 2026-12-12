//! Table styles in the Content Manager (issue #324): the user's own (My
//! table styles, with folders) and the drawing's (This drawing), which can be
//! added to the library, shown through the shared `shelf` code as a list.
//! There is no Built-in place and no import: a style comes into the library
//! from a drawing. A double-click loads the style into the drawing, with the
//! text style it uses (the app asks before replacing one of the same name
//! that writes otherwise); it does not make it current.

use loricad_content::library::{Stored, TableStyleDef, TableStyles};
use loricad_core::units::format_length;
use loricad_core::Document;
use loricad_ui::{icons, key};
use rust_i18n::t;

use super::actions::Action;
use super::shelf::{ShelfAction, ShelfKind, ShelfPlace, ShelfState, Words, UNUSED};
use super::{Place, Request, Window};

impl ShelfKind for TableStyles {
    type Def = TableStyleDef;
    const REAL_SIZE: bool = false;
    const BUILT_IN: bool = false;
    const PICTURES: bool = false;
    const UNITS: bool = false;
    const FACTS_HEADING: &'static str = key!("Text");
    const MANAGER: Option<(&'static str, &'static str)> =
        Some(("annotate.tablestyle", key!("Open the Table Style Manager")));
    const WORDS: Words = Words {
        heading: key!("Table styles"),
        mine: key!("My table styles"),
        built_in: UNUSED,
        favourites: key!("Favourite table styles"),
        recent: key!("Table styles loaded recently"),
        trash: key!("Table styles in the Trash"),
        empty_mine: key!("Nothing here yet. Add a table style from This drawing with Add to library."),
        empty_favourites: key!("No favourites yet: pick a table style and choose Favourite."),
        empty_recent: key!("No table style loaded yet: the table styles you load come here."),
        delete_folder: key!("Delete (table styles go to the Trash)"),
        details_hint: key!(
            "Choose a table style to see its details. Double-click a table style to load it into the drawing."
        ),
        use_it: key!("Load into the drawing"),
        search: key!("Search table styles"),
        import_tip: UNUSED,
        import_title: UNUSED,
        import_from: UNUSED,
        none_in_file: UNUSED,
        no_match: UNUSED,
        point_at: UNUSED,
        tick: UNUSED,
        imported: UNUSED,
        moved_to_mine: key!("Moved to My table styles."),
        drawing: key!("Table styles of this drawing"),
        empty_drawing: UNUSED,
        built_in_same: UNUSED,
        built_in_differs: UNUSED,
        library_differs: key!("It writes otherwise than the library's table style of this name."),
        built_in_taken: UNUSED,
        library_taken: key!("The library's \"%{name}\" writes otherwise:"),
        nothing_to_add: UNUSED,
        added: key!("\"%{name}\" added to My table styles."),
        not_in_drawing: key!("This drawing has no table style \"%{name}\"."),
        icon: icons::ANNOTATE_TABLESTYLE,
        id: "cm_table_styles",
    };

    fn metric(def: &TableStyleDef) -> bool {
        def.metric()
    }

    fn facts(def: &TableStyleDef) -> String {
        let drawing = def.drawing();
        let Some(style) = drawing.table_style(def.name()) else {
            return String::new();
        };
        let Some(text) = drawing.text_style(style.text_style) else {
            return String::new();
        };
        let (font, _, _) = text.font.name_and_flags();
        t!(
            "%{font}, height %{height}",
            font = font,
            height = format_length(drawing.units(), style.text_height)
        )
        .into_owned()
    }

    fn wrap(place: ShelfPlace) -> Place {
        Place::TableStyles(place)
    }

    fn unwrap(place: &Place) -> Option<&ShelfPlace> {
        match place {
            Place::TableStyles(p) => Some(p),
            _ => None,
        }
    }

    fn act(action: ShelfAction) -> Action {
        Action::TableStyle(action)
    }

    fn state(window: &mut Window) -> &mut ShelfState<TableStyleDef> {
        &mut window.table_styles
    }

    fn state_ref(window: &Window) -> &ShelfState<TableStyleDef> {
        &window.table_styles
    }

    fn use_it(name: String, replace: bool) -> Request {
        Request::LoadTableStyle(name, replace)
    }

    fn of_drawing(doc: &Document) -> Vec<(TableStyleDef, String)> {
        let mut found: Vec<(TableStyleDef, String)> = doc
            .table_styles()
            .iter()
            .filter_map(|style| {
                let def = TableStyleDef::from_drawing(doc, &style.name, "")?;
                let uses = if doc.table_style_users(&style.name) > 0 {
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

    fn same(a: &TableStyleDef, b: &TableStyleDef) -> bool {
        a.same(b)
    }

    fn not_storable(_def: &TableStyleDef) -> Option<String> {
        None
    }
}

#[cfg(test)]
#[path = "table_style_tests.rs"]
mod tests;
