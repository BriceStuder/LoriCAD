//! The block's name at the top of the Properties panel's Geometry section,
//! read only, when every object shown is a block reference. References to
//! different blocks read "Varies".

use eframe::egui::{Align2, FontId, Ui};
use loricad_core::Entity;
use loricad_ui::i18n::tr;
use loricad_ui::Theme;
use rust_i18n::t;

use crate::attr_rows::VARIES;
use crate::properties_ui::row_frame;

/// The name the references share: `None` when an entity is not a block
/// reference, `Some(None)` when the references insert different blocks.
pub fn shared_name<'a>(entities: &[&'a Entity]) -> Option<Option<&'a str>> {
    let mut names = entities.iter().map(|e| match e {
        Entity::Insert(i) => Some(i.block.name.as_str()),
        _ => None,
    });
    let first = names.next()??;
    let mut same = true;
    for name in names {
        same &= name? == first;
    }
    Some(same.then_some(first))
}

/// Draws the row when every entity shown is a block reference.
pub fn show(ui: &mut Ui, theme: &Theme, entities: &[&Entity]) {
    let Some(name) = shared_name(entities) else {
        return;
    };
    let (_, cell) = row_frame(ui, theme, &t!("Name"));
    let varies = tr(VARIES);
    ui.painter().text(
        cell.left_center() + eframe::egui::vec2(8.0, 0.0),
        Align2::LEFT_CENTER,
        name.unwrap_or(&varies),
        FontId::proportional(theme.font_size_body),
        theme.colors.text_weak,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use loricad_core::block::BlockDef;
    use loricad_core::{BlockId, Insert, Point};
    use std::sync::Arc;

    fn insert(name: &str) -> Entity {
        let def = Arc::new(BlockDef {
            id: BlockId(1),
            name: name.to_owned(),
            base: Point::new(0.0, 0.0),
            description: String::new(),
            unit: Default::default(),
            entities: Vec::new(),
            dynamic: None,
        });
        Entity::Insert(Box::new(Insert::new(def, Point::new(0.0, 0.0))))
    }

    #[test]
    fn references_to_one_block_share_its_name() {
        let (a, b) = (insert("Door"), insert("Door"));
        assert_eq!(shared_name(&[&a, &b]), Some(Some("Door")));
    }

    #[test]
    fn references_to_different_blocks_vary() {
        let (a, b) = (insert("Door"), insert("Window"));
        assert_eq!(shared_name(&[&a, &b]), Some(None));
    }

    #[test]
    fn no_row_when_something_else_is_shown() {
        let a = insert("Door");
        let line = Entity::Line {
            start: Point::new(0.0, 0.0),
            end: Point::new(1.0, 0.0),
        };
        assert_eq!(shared_name(&[&a, &line]), None);
        assert_eq!(shared_name(&[]), None);
    }
}
