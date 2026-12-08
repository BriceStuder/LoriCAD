//! Table styles saved in the drawing (TABLESTYLE).

use loricad_core::TableStyle;
use loricad_core::{CellStyle, Document, TextStyleId};
use serde::{Deserialize, Serialize};

use super::attr_dto::ColorDto;
use super::table_border::{cell_of, dto_of, BorderDto};

#[derive(Serialize, Deserialize)]
pub(super) struct TableStyleDto {
    name: String,
    text_style: u64,
    text_height: f64,
    row_height: f64,
    column_width: f64,
    /// The fill of the data, title and header cell styles; left out when
    /// none has one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    fills: Vec<Option<ColorDto>>,
    /// The six borders of each cell style, in the same order; left out when
    /// all are plain.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    borders: Vec<Vec<BorderDto>>,
    #[serde(default, skip_serializing_if = "is_false")]
    title_suppressed: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    header_suppressed: bool,
}

fn is_false(v: &bool) -> bool {
    !*v
}

impl From<&TableStyle> for TableStyleDto {
    fn from(s: &TableStyle) -> Self {
        Self {
            name: s.name.clone(),
            text_style: s.text_style.0,
            text_height: s.text_height,
            row_height: s.row_height,
            column_width: s.column_width,
            fills: if s.cells.iter().all(|c| c.fill.is_none()) {
                Vec::new()
            } else {
                s.cells.iter().map(|c| c.fill.map(Into::into)).collect()
            },
            borders: if s.borders_for().is_none() {
                Vec::new()
            } else {
                s.cells.iter().map(|c| dto_of(&c.borders)).collect()
            },
            title_suppressed: s.title_suppressed,
            header_suppressed: s.header_suppressed,
        }
    }
}

impl From<TableStyleDto> for TableStyle {
    fn from(dto: TableStyleDto) -> Self {
        Self {
            name: dto.name,
            text_style: TextStyleId(dto.text_style),
            text_height: dto.text_height,
            row_height: dto.row_height,
            column_width: dto.column_width,
            cells: std::array::from_fn(|i| CellStyle {
                fill: dto.fills.get(i).copied().flatten().map(Into::into),
                borders: dto.borders.get(i).map(|b| cell_of(b)).unwrap_or_default(),
            }),
            title_suppressed: dto.title_suppressed,
            header_suppressed: dto.header_suppressed,
        }
    }
}

/// The styles to write, or nothing for a drawing that has only Standard.
pub(super) fn of(document: &Document) -> (Vec<TableStyleDto>, String) {
    let styles = document.table_styles();
    let current = document.current_table_style().name.clone();
    if styles.len() == 1 && current == styles[0].name && styles[0] == TableStyle::standard() {
        return (Vec::new(), String::new());
    }
    (styles.iter().map(Into::into).collect(), current)
}

pub(super) fn load(document: &mut Document, styles: Vec<TableStyleDto>, current: &str) {
    if styles.is_empty() {
        return;
    }
    document.set_table_styles(styles.into_iter().map(Into::into).collect(), current);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native::tests::roundtrip;

    #[test]
    fn styles_and_the_current_one_survive_a_round_trip() {
        let mut document = Document::default();
        let parts = TableStyle {
            name: "Parts".into(),
            text_height: 3.5,
            ..TableStyle::standard()
        };
        let mut parts = parts;
        parts.cells[0].fill = Some(loricad_core::Color::Rgb(0, 0, 255));
        parts.cells[2].fill = Some(loricad_core::Color::Foreground);
        parts.cells[0].borders[loricad_core::border::TOP] = loricad_core::Border {
            visible: true,
            weight: Some(loricad_core::Lineweight(70)),
            colour: Some(loricad_core::Color::Rgb(255, 0, 0)),
        };
        parts.cells[1].borders[loricad_core::border::INSIDE_V].visible = false;
        parts.header_suppressed = true;
        document.set_table_styles(vec![TableStyle::standard(), parts], "Parts");
        assert_eq!(roundtrip(&document), document);
    }

    #[test]
    fn a_drawing_with_only_standard_writes_nothing() {
        let (styles, current) = of(&Document::default());
        assert!(styles.is_empty() && current.is_empty());
    }
}
