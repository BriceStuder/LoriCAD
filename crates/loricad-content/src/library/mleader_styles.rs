//! Multileader styles in the library (issue #324), kept as every style is (see
//! `styles.rs`): a drawing holding the one style, with the text style it uses
//! and its leader linetype when that is one of the drawing's own. Both come
//! along with it.

use loricad_core::{Attr, Document, LinetypeId, MLeaderStyleId, TextStyle};

use super::db::Index;
use super::shelf::{Kind, Shelf, Shelved};
use super::styles::{StyleKind, Styled};
use super::text_styles::put;

/// The multileader styles' kind.
pub struct MLeaderStyles;

/// A multileader style of the library.
pub type MLeaderStyleDef = Styled<MLeaderStyles>;
pub type MLeaderStyleInfo = Shelved<MLeaderStyleDef>;

impl StyleKind for MLeaderStyles {
    const KIND: Kind = Kind {
        items: "mleader_styles",
        folders: "mleader_style_folders",
        favourites: "mleader_style_favourites",
        recents: "mleader_style_recents",
        noun: "multileader style",
    };

    fn names(doc: &Document) -> Vec<String> {
        doc.mleader_styles()
            .iter()
            .map(|s| s.name.clone())
            .collect()
    }

    fn extract(doc: &Document, name: &str) -> Option<Document> {
        let mut style = doc.mleader_style_named(name)?.clone();
        // A missing text style reads as Standard, as the drawing draws it.
        let text = doc
            .text_style(style.content.text_style)
            .cloned()
            .unwrap_or_else(TextStyle::standard);
        let mut out = Document::default();
        out.set_units(*doc.units());
        style.content.text_style = put(&mut out, text);
        style.leader_linetype = copy_linetype(doc, &mut out, &style.leader_linetype)?;
        // The codec wants Standard first, with the id Standard has: a style of
        // that name takes the table and that id.
        let mut table = out.mleader_styles().to_vec();
        if style.name.eq_ignore_ascii_case("Standard") {
            table.clear();
            style.id = MLeaderStyleId::STANDARD;
        } else {
            style.id = MLeaderStyleId(table.iter().map(|s| s.id.0).max().unwrap_or(0) + 1);
        }
        let id = style.id;
        table.push(style);
        out.set_mleader_styles(table, id, id.0 + 1);
        Some(out)
    }

    fn rename(doc: &mut Document, from: &str, to: &str) {
        let mut table = doc.mleader_styles().to_vec();
        for style in table.iter_mut() {
            if style.name.eq_ignore_ascii_case(from) {
                style.name = to.to_owned();
            }
        }
        let current = doc.current_mleader_style();
        let next = doc.next_mleader_style_id();
        doc.set_mleader_styles(table, current, next);
    }

    fn same(da: &Document, a: &str, db: &Document, b: &str) -> bool {
        let (Some(sa), Some(sb)) = (da.mleader_style_named(a), db.mleader_style_named(b)) else {
            return false;
        };
        let (Some(ta), Some(tb)) = (
            da.text_style(sa.content.text_style),
            db.text_style(sb.content.text_style),
        ) else {
            return false;
        };
        if !ta.name.eq_ignore_ascii_case(&tb.name)
            || !same_linetype(da, &sa.leader_linetype, db, &sb.leader_linetype)
        {
            return false;
        }
        // Ids differ from one drawing to the other, and loading keeps the
        // drawing's own text style and linetype of the name: only their
        // names count, compared above, so they are made to agree first.
        let mut other = sb.clone();
        other.id = sa.id;
        other.name = sa.name.clone();
        other.description = sa.description.clone();
        other.content.text_style = sa.content.text_style;
        other.leader_linetype = sa.leader_linetype.clone();
        *sa == other
    }

    fn shelf(index: &Index) -> &Shelf<MLeaderStyleDef> {
        &index.mleader_styles
    }
}

/// The linetype `attr` names, copied into `out` unless it is ByLayer, ByBlock
/// or one of the special linetypes every drawing has.
fn copy_linetype(
    doc: &Document,
    out: &mut Document,
    attr: &Attr<LinetypeId>,
) -> Option<Attr<LinetypeId>> {
    let Attr::Set(id) = attr else {
        return Some(attr.clone());
    };
    if id.is_special() {
        return Some(attr.clone());
    }
    let record = doc.linetypes().get(*id)?;
    let mut table = out.linetypes().clone();
    let found = table.named(&record.name).map(|r| r.id);
    let kept = match found {
        Some(id) => id,
        None => table
            .add(&record.name, &record.description, record.elements.clone())
            .ok()?,
    };
    out.set_linetypes(table);
    Some(Attr::Set(kept))
}

/// Whether two leader linetypes are the same by name and pattern (ids
/// differ from one drawing to another).
fn same_linetype(da: &Document, a: &Attr<LinetypeId>, db: &Document, b: &Attr<LinetypeId>) -> bool {
    match (a, b) {
        (Attr::Set(a), Attr::Set(b)) => match (da.linetypes().get(*a), db.linetypes().get(*b)) {
            (Some(a), Some(b)) => a.name.eq_ignore_ascii_case(&b.name),
            _ => false,
        },
        (a, b) => a == b,
    }
}
