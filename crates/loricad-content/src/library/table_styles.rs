//! Table styles in the library (issue #324), kept as every style is (see
//! `styles.rs`): a drawing holding the one style and the text style it uses,
//! which comes along with it.

use loricad_core::{Document, TableStyle, TextStyle};

use super::db::Index;
use super::shelf::{Kind, Shelf, Shelved};
use super::styles::{StyleKind, Styled};
use super::text_styles::put;

/// The table styles' kind.
pub struct TableStyles;

/// A table style of the library.
pub type TableStyleDef = Styled<TableStyles>;
pub type TableStyleInfo = Shelved<TableStyleDef>;

impl StyleKind for TableStyles {
    const KIND: Kind = Kind {
        items: "table_styles",
        folders: "table_style_folders",
        favourites: "table_style_favourites",
        recents: "table_style_recents",
        noun: "table style",
    };

    fn names(doc: &Document) -> Vec<String> {
        doc.table_styles().iter().map(|s| s.name.clone()).collect()
    }

    fn extract(doc: &Document, name: &str) -> Option<Document> {
        let mut style = doc.table_style(name)?.clone();
        // A missing text style reads as Standard, as the drawing draws it.
        let text = doc
            .text_style(style.text_style)
            .cloned()
            .unwrap_or_else(TextStyle::standard);
        let mut out = Document::default();
        out.set_units(*doc.units());
        style.text_style = put(&mut out, text);
        let name = style.name.clone();
        out.set_table_styles(vec![style], &name);
        Some(out)
    }

    fn rename(doc: &mut Document, from: &str, to: &str) {
        let key = loricad_core::table_style_key(from);
        let mut table = doc.table_styles().to_vec();
        for style in table.iter_mut() {
            if loricad_core::table_style_key(&style.name) == key {
                style.name = to.to_owned();
            }
        }
        let mut current = doc.current_table_style().name.clone();
        if loricad_core::table_style_key(&current) == key {
            current = to.to_owned();
        }
        doc.set_table_styles(table, &current);
    }

    fn same(da: &Document, a: &str, db: &Document, b: &str) -> bool {
        let (Some(sa), Some(sb)) = (da.table_style(a), db.table_style(b)) else {
            return false;
        };
        let (Some(ta), Some(tb)) = (da.text_style(sa.text_style), db.text_style(sb.text_style))
        else {
            return false;
        };
        if !ta.name.eq_ignore_ascii_case(&tb.name) {
            return false;
        }
        // Ids differ from one drawing to the other, and loading keeps the
        // drawing's own text style of the name: only the name counts.
        let mut other: TableStyle = sb.clone();
        other.name = sa.name.clone();
        other.text_style = sa.text_style;
        *sa == other
    }

    fn shelf(index: &Index) -> &Shelf<TableStyleDef> {
        &index.table_styles
    }
}
