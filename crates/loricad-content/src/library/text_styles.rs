//! Text styles in the library (issue #324), kept as every style is (see
//! `styles.rs`): a drawing holding the one style. A text style uses nothing
//! else: its font is a name, found again on the computer that loads it.

use loricad_core::{Document, TextStyle, TextStyleId};

use super::db::Index;
use super::shelf::{Kind, Shelf, Shelved};
use super::styles::{StyleKind, Styled};

/// The text styles' kind.
pub struct TextStyles;

/// A text style of the library.
pub type TextStyleDef = Styled<TextStyles>;
pub type TextStyleInfo = Shelved<TextStyleDef>;

impl StyleKind for TextStyles {
    const KIND: Kind = Kind {
        items: "text_styles",
        folders: "text_style_folders",
        favourites: "text_style_favourites",
        recents: "text_style_recents",
        noun: "text style",
    };

    fn names(doc: &Document) -> Vec<String> {
        doc.text_styles().iter().map(|s| s.name.clone()).collect()
    }

    fn extract(doc: &Document, name: &str) -> Option<Document> {
        let style = doc.text_style_named(name)?.clone();
        let mut out = Document::default();
        out.set_units(*doc.units());
        put(&mut out, style);
        Some(out)
    }

    fn rename(doc: &mut Document, from: &str, to: &str) {
        if let Some(style) = doc.text_style_named(from) {
            let mut style = style.clone();
            style.name = to.to_owned();
            doc.replace_text_style(style);
        }
    }

    fn same(da: &Document, a: &str, db: &Document, b: &str) -> bool {
        match (da.text_style_named(a), db.text_style_named(b)) {
            (Some(a), Some(b)) => same_text_style(a, b),
            _ => false,
        }
    }

    fn shelf(index: &Index) -> &Shelf<TextStyleDef> {
        &index.text_styles
    }
}

/// Whether two text styles write the same, whatever their names and ids.
pub fn same_text_style(a: &TextStyle, b: &TextStyle) -> bool {
    let b = TextStyle {
        id: a.id,
        name: a.name.clone(),
        ..b.clone()
    };
    *a == b
}

/// Puts `style` in `doc`: in place of the one of its name, keeping that
/// one's id, or as a new one. Returns the id it has in `doc`.
pub(super) fn put(doc: &mut Document, mut style: TextStyle) -> TextStyleId {
    match doc.text_style_named(&style.name).map(|old| old.id) {
        Some(id) => {
            style.id = id;
            doc.replace_text_style(style);
            id
        }
        None => {
            style.id = doc.allocate_text_style_id();
            let id = style.id;
            doc.push_text_style(style);
            id
        }
    }
}
