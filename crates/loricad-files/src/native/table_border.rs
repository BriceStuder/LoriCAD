//! The native format's description of table borders.

use loricad_core::{Border, CellBorders, Lineweight, TableBorders};
use serde::{Deserialize, Serialize};

use super::attr_dto::ColorDto;

#[derive(Clone, Copy, Serialize, Deserialize)]
pub(super) struct BorderDto {
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    visible: bool,
    /// Hundredths of a millimetre; left out for the table's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    weight: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    colour: Option<ColorDto>,
}

fn yes() -> bool {
    true
}

fn is_true(v: &bool) -> bool {
    *v
}

impl From<Border> for BorderDto {
    fn from(b: Border) -> Self {
        Self {
            visible: b.visible,
            weight: b.weight.map(|w| w.0),
            colour: b.colour.map(Into::into),
        }
    }
}

impl From<BorderDto> for Border {
    fn from(d: BorderDto) -> Self {
        Self {
            visible: d.visible,
            weight: d.weight.map(Lineweight),
            colour: d.colour.map(Into::into),
        }
    }
}

/// The six borders of a kind of row, top first (see `loricad_core::CellBorders`).
pub(super) fn dto_of(cell: &CellBorders) -> Vec<BorderDto> {
    cell.iter().map(|b| (*b).into()).collect()
}

/// Six borders from a file; a short list leaves the rest plain.
pub(super) fn cell_of(dtos: &[BorderDto]) -> CellBorders {
    std::array::from_fn(|i| dtos.get(i).copied().map(Into::into).unwrap_or_default())
}

#[derive(Serialize, Deserialize)]
pub(super) struct TableBordersDto {
    /// The data, title and header rows' borders, in that order.
    cells: Vec<Vec<BorderDto>>,
    #[serde(default, skip_serializing_if = "is_false")]
    title_suppressed: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    header_suppressed: bool,
}

fn is_false(v: &bool) -> bool {
    !*v
}

impl From<&TableBorders> for TableBordersDto {
    fn from(b: &TableBorders) -> Self {
        Self {
            cells: b.cells.iter().map(dto_of).collect(),
            title_suppressed: b.title_suppressed,
            header_suppressed: b.header_suppressed,
        }
    }
}

impl From<&TableBordersDto> for Option<TableBorders> {
    fn from(d: &TableBordersDto) -> Self {
        let cells = std::array::from_fn(|i| d.cells.get(i).map(|c| cell_of(c)).unwrap_or_default());
        TableBorders::new(cells, d.title_suppressed, d.header_suppressed)
    }
}
