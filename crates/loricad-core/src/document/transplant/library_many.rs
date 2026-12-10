//! Bringing several blocks of another drawing at once, with nothing placed:
//! the named blocks of a drawing that has nothing in model space. One merge
//! brings them all, so a block two of them nest is brought once.

use std::collections::HashMap;
use std::sync::Arc;

use super::library::blocks_below;
use super::{BlockClash, BringError, Brought, Document, Merge};
use crate::block::{BlockDef, BlockId};
use crate::{Entity, EntityId};

impl Document {
    /// Copies blocks `roots` of `src` into this drawing, with the blocks they
    /// nest, as [`Document::bring_block`] copies one. Returns the target's
    /// block for each root, in order, and what was done (its `block` is the
    /// first root's), for [`Document::unbring`] and [`Document::rebring`].
    /// On an error the drawing is as it was.
    pub fn bring_blocks(
        &mut self,
        src: &Document,
        roots: &[BlockId],
        choices: &HashMap<BlockId, BlockClash>,
    ) -> Result<(Vec<Arc<BlockDef>>, Brought), BringError> {
        let defs = roots
            .iter()
            .map(|id| src.block(*id).cloned().ok_or(BringError::NoSuchBlock))
            .collect::<Result<Vec<_>, _>>()?;
        if defs.is_empty() {
            return Err(BringError::NoSuchBlock);
        }
        let before = self.tables();
        let mut merge = Merge {
            dst: self,
            src,
            layers: HashMap::new(),
            text_styles: HashMap::new(),
            linetypes: HashMap::new(),
            warnings: Vec::new(),
            blocks: HashMap::new(),
            choices: Some(choices),
            replaced: Vec::new(),
            refused: None,
        };
        let brought: Vec<Arc<BlockDef>> = defs.iter().map(|d| merge.block(d)).collect();
        let mut seen = std::collections::HashSet::new();
        let blocks = defs
            .iter()
            .flat_map(blocks_below)
            .filter(|d| seen.insert(d.id))
            .filter_map(|d| merge.blocks.get(&d.id).map(|b| (d.id, b.clone())))
            .collect();
        let (warnings, old, refused) = (merge.warnings, merge.replaced, merge.refused);
        if let Some(why) = refused {
            self.replace_many(old);
            self.restore_tables(&before);
            return Err(BringError::Refused(why));
        }
        let new: Vec<(EntityId, Entity)> = old
            .iter()
            .filter_map(|(id, _)| self.object(*id).map(|o| (*id, o.entity.clone())))
            .collect();
        let first = brought[0].clone();
        Ok((
            brought,
            Brought {
                block: first,
                blocks,
                warnings,
                rebound: new.len(),
                after: self.tables(),
                before,
                old,
                new,
            },
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Arc;

    use crate::block::{BlockEntity, BlockObjectId, Insert};
    use crate::layer::Attributes;
    use crate::{BlockDef, BlockId, Document, Entity, Point};

    fn make(doc: &mut Document, name: &str, nested: Option<&Arc<BlockDef>>) -> BlockId {
        let layer = Attributes::on_layer(doc.current_layer);
        let mut entities = vec![BlockEntity::new(
            BlockObjectId(0),
            Entity::Circle {
                center: Point::new(0.0, 0.0),
                radius: 1.0,
            },
            layer.clone(),
        )];
        if let Some(n) = nested {
            entities.push(BlockEntity::new(
                BlockObjectId(1),
                Entity::Insert(Box::new(Insert::new(n.clone(), Point::new(1.0, 1.0)))),
                layer,
            ));
        }
        let def = Arc::new(BlockDef {
            unit: Default::default(),
            id: doc.allocate_block_id(),
            name: name.to_owned(),
            base: Point::new(0.0, 0.0),
            description: String::new(),
            entities,
            dynamic: None,
        });
        doc.push_block(def.clone());
        def.id
    }

    /// A drawing with `bolt`, and `plate` and `frame` that both nest it.
    fn source() -> (Document, BlockId, BlockId) {
        let mut src = Document::default();
        let bolt = make(&mut src, "bolt", None);
        let bolt = src.block(bolt).cloned();
        let plate = make(&mut src, "plate", bolt.as_ref());
        let frame = make(&mut src, "frame", bolt.as_ref());
        (src, plate, frame)
    }

    #[test]
    fn two_blocks_that_nest_the_same_one_bring_it_once_and_undo_takes_all_back() {
        let (src, plate, frame) = source();
        let mut doc = Document::default();
        let count = doc.blocks().len();
        let (roots, brought) = doc
            .bring_blocks(&src, &[plate, frame], &HashMap::new())
            .unwrap();
        let names: Vec<_> = roots.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["plate", "frame"]);
        assert!(doc.block_named("bolt").is_some());
        assert!(doc.block_named("bolt_2").is_none());
        assert_eq!(doc.blocks().len(), count + 3);
        doc.unbring(&brought);
        assert_eq!(doc.blocks().len(), count);
        doc.rebring(&brought);
        assert_eq!(doc.blocks().len(), count + 3);
    }

    #[test]
    fn no_block_is_refused() {
        let mut doc = Document::default();
        let src = Document::default();
        assert!(doc.bring_blocks(&src, &[], &HashMap::new()).is_err());
    }
}
