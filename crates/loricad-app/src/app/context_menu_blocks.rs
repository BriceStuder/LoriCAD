//! The block rows of the right-click menu, as AutoCAD offers them when what is
//! selected is a block reference: Reset Block (a dynamic block only), Block
//! Editor and Edit Block In-place.

use loricad_core::Entity;
use loricad_ui::icons;
use rust_i18n::t;

use super::{Action, Kind, LoriCADApp, Row};

/// What the selection holds of blocks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Blocks {
    /// At least one block reference is selected.
    pub any: bool,
    /// At least one of them is a dynamic block.
    pub dynamic: bool,
}

/// The rows for `blocks`, ending with a rule when there are any.
pub(super) fn rows(blocks: Blocks) -> Vec<Row> {
    if !blocks.any {
        return Vec::new();
    }
    let mut rows = Vec::new();
    if blocks.dynamic {
        rows.push(Row::run(
            Some(icons::BLOCK_RESET),
            t!("Reset Block"),
            "block.reset",
        ));
    }
    rows.push(Row::run(
        Some(icons::BLOCK_EDIT),
        t!("Block Editor"),
        "block.edit",
    ));
    // Not built yet: editing the block where it stands, in the drawing.
    rows.push(Row::soon(None, t!("Edit Block In-place")));
    rows.push(Row::rule());
    rows
}

impl LoriCADApp {
    /// The block rows for the selection, then Add Pattern to Library when
    /// it holds a patterned hatch; none in the Block Editor itself.
    pub(super) fn block_rows(&self) -> Vec<Row> {
        if self.state.in_block_editor() {
            return Vec::new();
        }
        let document = self.state.session().document();
        let patterns = crate::content_manager::patterns::selected_pattern_names(
            document,
            self.state.selection(),
        );
        let mut blocks = Blocks::default();
        for id in self.state.selection() {
            if let Some(Entity::Insert(insert)) = document.get(*id) {
                blocks.any = true;
                blocks.dynamic |= insert.block.is_dynamic();
            }
        }
        let mut rows = rows(blocks);
        if !patterns.is_empty() {
            rows.push(Row::new(
                None,
                t!("Add Pattern to Library"),
                Kind::Item(Action::AddPatterns),
            ));
            rows.push(Row::rule());
        }
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::context_menu::Kind;

    fn labels(blocks: Blocks) -> Vec<String> {
        rows(blocks).into_iter().map(|r| r.label).collect()
    }

    #[test]
    fn a_selection_without_a_block_reference_adds_nothing() {
        assert!(rows(Blocks::default()).is_empty());
        // A dynamic flag alone means nothing without a reference.
        assert!(rows(Blocks {
            any: false,
            dynamic: true
        })
        .is_empty());
    }

    #[test]
    fn a_block_gets_the_editor_and_a_dynamic_one_also_reset() {
        let plain = Blocks {
            any: true,
            dynamic: false,
        };
        assert_eq!(labels(plain)[..2], ["Block Editor", "Edit Block In-place"]);
        let dynamic = Blocks {
            any: true,
            dynamic: true,
        };
        assert_eq!(
            labels(dynamic)[..3],
            ["Reset Block", "Block Editor", "Edit Block In-place"]
        );
        // Editing in place is greyed, and the group ends with a rule.
        let all = rows(dynamic);
        assert!(matches!(all[2].kind, Kind::Soon));
        assert!(matches!(all.last().map(|r| &r.kind), Some(Kind::Rule)));
    }
}
