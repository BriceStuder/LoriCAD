//! Table styles saved in the drawing (TABLESTYLE).

use loricad_core::TableStyle;
use loricad_core::{Document, TextStyleId};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
pub(super) struct TableStyleDto {
    name: String,
    text_style: u64,
    text_height: f64,
    row_height: f64,
    column_width: f64,
}

impl From<&TableStyle> for TableStyleDto {
    fn from(s: &TableStyle) -> Self {
        Self {
            name: s.name.clone(),
            text_style: s.text_style.0,
            text_height: s.text_height,
            row_height: s.row_height,
            column_width: s.column_width,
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
        document.set_table_styles(vec![TableStyle::standard(), parts], "Parts");
        assert_eq!(roundtrip(&document), document);
    }

    #[test]
    fn a_drawing_with_only_standard_writes_nothing() {
        let (styles, current) = of(&Document::default());
        assert!(styles.is_empty() && current.is_empty());
    }
}
