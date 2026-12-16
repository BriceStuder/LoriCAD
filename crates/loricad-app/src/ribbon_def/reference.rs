//! The contextual tab shown while a block is edited in place.

use loricad_ui::icons;
use loricad_ui::ribbon::{Column, Item, Panel, Tab};

use super::REFERENCE_EDITOR_TAB;

pub(super) fn reference_editor() -> Tab {
    Tab {
        title: REFERENCE_EDITOR_TAB,
        panels: vec![Panel {
            title: "Close",
            columns: vec![Column::Large(Item::new(
                "block.refclose",
                "Close Reference Edit",
                icons::BLOCK_CLOSE,
            ))],
            ..Default::default()
        }],
        contextual: true,
        collapse_first: vec![],
    }
}
