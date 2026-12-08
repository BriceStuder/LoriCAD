//! The `ACAD_TABLESTYLE` dictionary and one `TABLESTYLE` object for each of
//! the drawing's table styles, with the values of AutoCAD's own Standard
//! style (`private_material/TableRef1.dxf`) but for the name, the text style
//! and the text height. The three cell styles (data, title and header) are
//! written alike: the model has one.

use loricad_core::{Document, TableStyle};

use super::{hex, Ids};
use crate::dxf::write::{dxf_name, finite, Out};
use crate::FileError;

/// The dictionary, and the styles under it; `root` owns the dictionary.
pub(super) fn write(
    out: &mut Out,
    ids: &Ids,
    document: &Document,
    root: u32,
) -> Result<(), FileError> {
    out.pair(0, "DICTIONARY");
    out.pair(5, hex(ids.table_dict));
    out.pair(330, hex(root));
    out.pair(100, "AcDbDictionary");
    out.pair(281, 1);
    for (style, handle) in document.table_styles().iter().zip(&ids.table_styles) {
        out.pair(3, dxf_name(&style.name));
        out.pair(350, hex(*handle));
    }
    for (style, handle) in document.table_styles().iter().zip(&ids.table_styles) {
        object(out, ids, document, style, *handle)?;
    }
    Ok(())
}

fn object(
    out: &mut Out,
    ids: &Ids,
    document: &Document,
    style: &TableStyle,
    handle: u32,
) -> Result<(), FileError> {
    let text_style = document
        .text_styles()
        .iter()
        .find(|t| t.id == style.text_style)
        .map_or_else(|| "Standard".to_owned(), |t| dxf_name(&t.name));
    out.pair(0, "TABLESTYLE");
    out.pair(5, hex(handle));
    out.pair(102, "{ACAD_REACTORS");
    out.pair(330, hex(ids.table_dict));
    out.pair(102, "}");
    out.pair(330, hex(ids.table_dict));
    out.pair(100, "AcDbTableStyle");
    out.pair(280, 0);
    out.pair(3, "");
    out.pair(70, 0);
    out.pair(71, 0);
    out.pair(40, 0.06);
    out.pair(41, 0.06);
    out.pair(280, 0);
    out.pair(281, 0);
    for _ in 0..3 {
        out.pair(7, &text_style);
        out.pair(140, finite(style.text_height)?);
        // The middle centre, no colour of its own and no fill.
        out.pair(170, 5);
        out.pair(62, 0);
        out.pair(63, 7);
        out.pair(283, 0);
        out.pair(90, 512);
        out.pair(91, 0);
        out.pair(1, "");
        // The six borders: lineweight, visibility, colour; by the style's own.
        for (weight, shown, colour) in [
            (274, 284, 64),
            (275, 285, 65),
            (276, 286, 66),
            (277, 287, 67),
            (278, 288, 68),
            (279, 289, 69),
        ] {
            out.pair(weight, -2);
            out.pair(shown, 1);
            out.pair(colour, 0);
        }
    }
    Ok(())
}
