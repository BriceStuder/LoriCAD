//! Dimension styles in the library (issue #324), kept as every style is (see
//! `styles.rs`): a drawing holding the one style and the text style it uses,
//! which comes along with it.

use loricad_core::{Document, TextStyle};

use super::db::Index;
use super::shelf::{Kind, Shelf, Shelved};
use super::styles::{StyleKind, Styled};
use super::text_styles::put;

/// The dimension styles' kind.
pub struct DimStyles;

/// A dimension style of the library.
pub type DimStyleDef = Styled<DimStyles>;
pub type DimStyleInfo = Shelved<DimStyleDef>;

impl StyleKind for DimStyles {
    const KIND: Kind = Kind {
        items: "dim_styles",
        folders: "dim_style_folders",
        favourites: "dim_style_favourites",
        recents: "dim_style_recents",
        noun: "dimension style",
    };

    fn names(doc: &Document) -> Vec<String> {
        doc.dim_styles().iter().map(|s| s.name.clone()).collect()
    }

    fn extract(doc: &Document, name: &str) -> Option<Document> {
        let mut style = doc.dim_style_named(name)?.clone();
        // A missing text style reads as Standard, as the drawing draws it.
        let text = doc
            .text_style(style.text_style)
            .cloned()
            .unwrap_or_else(TextStyle::standard);
        let mut out = Document::default();
        out.set_units(*doc.units());
        style.text_style = put(&mut out, text);
        // After the default table's Standard, which a drawing must start with.
        out.set_dim_style(style);
        Some(out)
    }

    fn rename(doc: &mut Document, from: &str, to: &str) {
        let mut styles = doc.dim_styles().to_vec();
        let mut current = doc.dim_style().clone();
        for style in styles.iter_mut().chain(std::iter::once(&mut current)) {
            if style.name.eq_ignore_ascii_case(from) {
                style.name = to.to_owned();
            }
        }
        doc.set_dim_styles(styles, current);
    }

    fn same(da: &Document, a: &str, db: &Document, b: &str) -> bool {
        let (Some(sa), Some(sb)) = (da.dim_style_named(a), db.dim_style_named(b)) else {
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
        let mut other = sb.clone();
        other.name = sa.name.clone();
        other.text_style = sa.text_style;
        *sa == other
    }

    fn shelf(index: &Index) -> &Shelf<DimStyleDef> {
        &index.dim_styles
    }
}
