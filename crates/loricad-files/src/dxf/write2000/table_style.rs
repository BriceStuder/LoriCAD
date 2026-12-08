//! The `ACAD_TABLESTYLE` dictionary and one `TABLESTYLE` object for each of
//! the drawing's table styles, with the values of AutoCAD's own Standard
//! style (`private_material/TableRef1.dxf`) but for the name, the text style,
//! the text height, whether the title and header rows are suppressed, and
//! each cell style's fill and six borders. Colours are written as the
//! nearest colour index, which is all a cell style's groups hold.

use loricad_core::{border, Border, Color, Document, RowKind, TableStyle};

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
    out.pair(280, i32::from(style.title_suppressed));
    out.pair(281, i32::from(style.header_suppressed));
    for kind in RowKind::ALL {
        let cell = style.cell_style(kind);
        out.pair(7, &text_style);
        out.pair(140, finite(style.text_height)?);
        // The middle centre and no colour of its own.
        out.pair(170, 5);
        out.pair(62, 0);
        out.pair(63, cell.fill.map_or(7, index));
        out.pair(283, i32::from(cell.fill.is_some()));
        out.pair(90, 512);
        out.pair(91, 0);
        out.pair(1, "");
        // The six borders: lineweight (by block, the table's own, when none),
        // visibility and colour (0, by block, when none).
        let edges = [
            border::TOP,
            border::INSIDE_H,
            border::BOTTOM,
            border::LEFT,
            border::INSIDE_V,
            border::RIGHT,
        ];
        for (at, edge) in edges.into_iter().enumerate() {
            let Border {
                visible,
                weight,
                colour,
            } = cell.borders[edge];
            out.pair(274 + at as i32, weight.map_or(-2, |w| i32::from(w.0)));
            out.pair(284 + at as i32, i32::from(visible));
            out.pair(64 + at as i32, colour.map_or(0, index));
        }
    }
    Ok(())
}

/// The colour index nearest `colour` (7 for the foreground).
fn index(colour: Color) -> i32 {
    match colour {
        Color::Foreground => 7,
        Color::Rgb(r, g, b) => i32::from(loricad_core::aci::nearest_aci((r, g, b))),
    }
}
