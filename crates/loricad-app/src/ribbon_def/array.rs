//! The contextual Array tab, shown after the usual tabs while one associative
//! array is selected whole, as AutoCAD 2020's: panels for its items and its
//! rows (and, for a polar or path array, its properties), each field a slot the
//! app draws (`array_tab_ui.rs`). It never takes the focus, as the Layout tab
//! does not (see the module notes in `ribbon_def.rs`): selecting an array is
//! often done to move or copy it, and the tab is there, accented, when wanted.
//! What is not built is Edit Source, Replace Item, Reset Array and Base Point
//! (`docs/parking_lot.md`).

use loricad_core::array_props::ArrayKind;
use loricad_ui::icons;
use loricad_ui::ribbon::{Column, Item, Panel, Ribbon, Tab};

/// The title of the contextual tab shown while an array is selected.
pub const ARRAY_TAB: &str = "Array";

/// The slots of the first panel, one for each kind of array.
pub const COLUMNS: &str = "array.columns";
pub const RING_ITEMS: &str = "array.ring_items";
pub const PATH_ITEMS: &str = "array.path_items";
/// The slot of the rows.
pub const ROWS: &str = "array.rows";
/// The slot of the switches of a polar or path array.
pub const SWITCHES: &str = "array.switches";

const ITEMS_W: f32 = 168.0;
const ROWS_W: f32 = 168.0;
const SWITCHES_W: f32 = 132.0;

fn first(kind: ArrayKind) -> (&'static str, &'static str) {
    match kind {
        ArrayKind::Rectangular => ("Columns", COLUMNS),
        ArrayKind::Polar => ("Items", RING_ITEMS),
        ArrayKind::Path => ("Items", PATH_ITEMS),
    }
}

pub(super) fn array(kind: ArrayKind) -> Tab {
    let slot = |id, width| Column::Slot { id, width };
    let (title, id) = first(kind);
    let mut panels = vec![
        Panel {
            title,
            columns: vec![slot(id, ITEMS_W)],
            ..Default::default()
        },
        Panel {
            title: "Rows",
            columns: vec![slot(ROWS, ROWS_W)],
            ..Default::default()
        },
    ];
    if kind != ArrayKind::Rectangular {
        panels.push(Panel {
            title: "Properties",
            columns: vec![slot(SWITCHES, SWITCHES_W)],
            ..Default::default()
        });
    }
    panels.push(Panel {
        title: "Options",
        columns: vec![
            Column::Large(Item::new(
                "array.edit_source",
                "Edit Source",
                icons::BLOCK_EDIT,
            )),
            Column::Large(Item::new(
                "array.replace_item",
                "Replace Item",
                icons::EDIT_PASTE_BLOCK,
            )),
            Column::Large(Item::new("array.reset", "Reset Array", icons::BLOCK_RESET)),
        ],
        ..Default::default()
    });
    Tab {
        title: ARRAY_TAB,
        panels,
        contextual: true,
        collapse_first: vec!["Properties"],
    }
}

/// The Array tab of every kind, for what a ribbon file may name.
pub(crate) fn all() -> Vec<Tab> {
    [ArrayKind::Rectangular, ArrayKind::Polar, ArrayKind::Path]
        .map(array)
        .into()
}

/// The one Array tab the ribbon editor shows for the three, which share a
/// title.
pub(crate) fn standing_for_all() -> Tab {
    array(ArrayKind::Polar)
}

/// `ribbon` with the Array tab for `kind` last.
pub fn with_array_tab(mut ribbon: Ribbon, kind: ArrayKind) -> Ribbon {
    ribbon.tabs.push(array(kind));
    ribbon
}

/// The kind of array `ribbon`'s Array tab was made for, if it has one.
pub fn array_tab_kind(ribbon: &Ribbon) -> Option<ArrayKind> {
    let tab = ribbon.tabs.iter().find(|t| t.title == ARRAY_TAB)?;
    match tab.panels.first()?.columns.first()? {
        Column::Slot { id, .. } if *id == COLUMNS => Some(ArrayKind::Rectangular),
        Column::Slot { id, .. } if *id == RING_ITEMS => Some(ArrayKind::Polar),
        Column::Slot { id, .. } if *id == PATH_ITEMS => Some(ArrayKind::Path),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tab_tells_the_kind_it_was_made_for() {
        for kind in [ArrayKind::Rectangular, ArrayKind::Polar, ArrayKind::Path] {
            let ribbon = with_array_tab(Ribbon { tabs: vec![] }, kind);
            assert_eq!(array_tab_kind(&ribbon), Some(kind));
        }
        assert_eq!(array_tab_kind(&Ribbon { tabs: vec![] }), None);
    }

    #[test]
    fn only_polar_and_path_arrays_have_a_properties_panel() {
        assert_eq!(array(ArrayKind::Rectangular).panels.len(), 3);
        assert_eq!(array(ArrayKind::Polar).panels.len(), 4);
        assert_eq!(array(ArrayKind::Path).panels.len(), 4);
    }
}
