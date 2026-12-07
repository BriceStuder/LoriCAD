//! The native format's description of a table.

use loricad_core::table::Merge;
use loricad_core::{Table, TextStyleId};
use serde::{Deserialize, Serialize};

use super::entity::{from_point, invalid, point, PointDto};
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
        })
    }

    pub(super) fn to_table(&self) -> Result<Table, FileError> {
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
        table.cells[3] = "Part".to_owned();
        let mut document = Document::default();
        document.add(Entity::Table(Box::new(table)));
        assert_eq!(roundtrip(&document), document);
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
