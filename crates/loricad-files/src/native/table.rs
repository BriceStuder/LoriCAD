//! The native format's description of a table.

use loricad_core::table::Merge;
use loricad_core::{CellAlign, Table, TextStyleId};
use serde::{Deserialize, Serialize};

use super::attr_dto::ColorDto;
use super::entity::{from_point, invalid, point, PointDto};
use super::table_border::TableBordersDto;
use crate::FileError;

#[derive(Serialize, Deserialize)]
pub(super) struct TableDto {
    origin: PointDto,
    #[serde(default, skip_serializing_if = "is_zero")]
    rotation: f64,
    columns: Vec<f64>,
    rows: Vec<f64>,
    /// Row by row, `rows.len() * columns.len()` of them.
    cells: Vec<String>,
    text_height: f64,
    text_style: u64,
    /// The table style's name; a file without one is in `Standard`.
    #[serde(default = "standard", skip_serializing_if = "is_standard")]
    style: String,
    /// Merged blocks as row, column, rows, columns.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    merges: Vec<[usize; 4]>,
    /// Each cell's alignment as AutoCAD's 1 to 9, row by row; left out when
    /// every cell has the default.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    aligns: Vec<u8>,
    /// Each cell's fill, row by row; left out when no cell has one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    fills: Vec<Option<ColorDto>>,
    /// The borders its style gave it; left out when they are all plain.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    borders: Option<TableBordersDto>,
}

fn standard() -> String {
    loricad_core::TableStyle::standard().name
}

fn is_standard(name: &String) -> bool {
    *name == standard()
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

impl TableDto {
    pub(super) fn from_table(t: &Table) -> Result<Self, FileError> {
        if let Err(why) = t.validate() {
            return invalid(format!("a table is not valid: {why}"));
        }
        Ok(Self {
            origin: point(t.origin),
            rotation: t.rotation,
            columns: t.columns.clone(),
            rows: t.rows.clone(),
            cells: t.cells.clone(),
            text_height: t.text_height,
            text_style: t.text_style.0,
            style: t.style.clone(),
            merges: t
                .merges
                .iter()
                .map(|m| [m.row, m.column, m.rows, m.columns])
                .collect(),
            aligns: t.aligns.iter().map(|a| a.code()).collect(),
            fills: t.fills.iter().map(|f| f.map(Into::into)).collect(),
            borders: t.borders.as_ref().map(Into::into),
        })
    }

    pub(super) fn to_table(&self) -> Result<Table, FileError> {
        let Some(aligns) = self
            .aligns
            .iter()
            .map(|&code| CellAlign::from_code(i64::from(code)))
            .collect::<Option<Vec<_>>>()
        else {
            return invalid("a table has a cell alignment that is not 1 to 9".to_owned());
        };
        let t = Table {
            origin: from_point(self.origin)?,
            rotation: self.rotation,
            columns: self.columns.clone(),
            rows: self.rows.clone(),
            cells: self.cells.clone(),
            text_height: self.text_height,
            text_style: TextStyleId(self.text_style),
            style: self.style.clone(),
            merges: self
                .merges
                .iter()
                .map(|&[row, column, rows, columns]| Merge {
                    row,
                    column,
                    rows,
                    columns,
                })
                .collect(),
            aligns,
            fills: self.fills.iter().map(|f| f.map(Into::into)).collect(),
            borders: self.borders.as_ref().and_then(Into::into),
        };
        match t.validate() {
            Ok(()) => Ok(t),
            Err(why) => invalid(format!("a table is not valid: {why}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use loricad_core::{Document, Entity, Point};

    use crate::native::tests::roundtrip;

    use super::*;

    #[test]
    fn tables_survive_a_round_trip_exactly() {
        let mut table = Table::new(
            Point::new(5.0, 20.0),
            3,
            2,
            8.0,
            30.0,
            2.5,
            TextStyleId::STANDARD,
        );
        table.rotation = 0.5;
        table.style = "Parts".to_owned();
        table = table.with_merged((0, 0), (1, 0)).unwrap();
        table = table
            .with_align(2, 1, loricad_core::CellAlign::BottomRight)
            .unwrap();
        table.fills = (0..6)
            .map(|i| (i % 2 == 0).then_some(loricad_core::Color::Rgb(255, 0, i)))
            .collect();
        table.fills[4] = Some(loricad_core::Color::Foreground);
        table.cells[3] = "Part".to_owned();
        let mut style = loricad_core::TableStyle::standard();
        style.cells[0].borders[loricad_core::border::BOTTOM].weight =
            Some(loricad_core::Lineweight(50));
        table.borders = style.borders_for();
        let mut document = Document::default();
        document.add(Entity::Table(Box::new(table)));
        assert_eq!(roundtrip(&document), document);
    }

    #[test]
    fn a_table_with_an_alignment_that_is_not_one_to_nine_is_refused() {
        let mut dto = TableDto::from_table(&Table::new(
            Point::new(0.0, 0.0),
            1,
            2,
            8.0,
            30.0,
            2.5,
            TextStyleId::STANDARD,
        ))
        .unwrap();
        dto.aligns = vec![5, 10];
        assert!(dto.to_table().is_err());
        dto.aligns = vec![5];
        assert!(dto.to_table().is_err());
    }

    #[test]
    fn a_table_with_the_wrong_number_of_cells_is_refused() {
        let mut dto = TableDto::from_table(&Table::new(
            Point::new(0.0, 0.0),
            2,
            2,
            8.0,
            30.0,
            2.5,
            TextStyleId::STANDARD,
        ))
        .unwrap();
        dto.cells.pop();
        assert!(dto.to_table().is_err());
    }
}
