//! The edits that delete purged items from a drawing, one action for each
//! table or set of objects involved.

use loricad_commands::{
    Action, RemoveEntities, RemoveLayer, SetBlocks, SetDimStyles, SetLinetypes, SetMLeaderStyles,
    SetTextStyles, SetXrefs,
};
use loricad_core::purge::Item;
use loricad_core::{BlockId, Document};

/// The edits that delete `items` from `doc`, worked out from it.
pub(crate) fn delete_actions(doc: &Document, items: &[Item]) -> Vec<Box<dyn Action>> {
    let has = |f: &dyn Fn(&Item) -> bool| items.iter().any(f);
    let mut actions: Vec<Box<dyn Action>> = Vec::new();
    let xrefs: Vec<BlockId> = items
        .iter()
        .filter_map(|i| match i {
            Item::Xref(id) => Some(*id),
            _ => None,
        })
        .collect();
    let gone = |id: BlockId| items.contains(&Item::Block(id)) || xrefs.contains(&id);
    if !xrefs.is_empty() {
        actions.push(Box::new(SetXrefs::new("Purge", kept_xrefs(doc, &xrefs))));
    }
    if has(&|i| matches!(i, Item::Block(_) | Item::Xref(_))) {
        let kept = doc
            .blocks()
            .iter()
            .filter(|b| !gone(b.id))
            .cloned()
            .collect();
        actions.push(Box::new(SetBlocks::new("Purge", kept)));
    }
    for layer in freed_xref_layers(doc, &xrefs, &gone) {
        actions.push(Box::new(RemoveLayer::new(layer)));
    }
    if has(&|i| matches!(i, Item::DimStyle(_))) {
        let kept = doc
            .dim_styles()
            .iter()
            .filter(|s| !items.contains(&Item::DimStyle(s.name.clone())))
            .cloned()
            .collect();
        let current = doc.dim_style().clone();
        actions.push(Box::new(SetDimStyles::new(
            "Purge",
            kept,
            current,
            Vec::new(),
        )));
    }
    for item in items {
        if let Item::Layer(id) = item {
            actions.push(Box::new(RemoveLayer::new(*id)));
        }
    }
    if has(&|i| matches!(i, Item::Linetype(_))) {
        let mut table = doc.linetypes().clone();
        for item in items {
            if let Item::Linetype(id) = item {
                // Special records are never offered; ignore a refusal.
                let _ = table.remove(*id);
            }
        }
        actions.push(Box::new(SetLinetypes::new(table, doc.linetype_scale())));
    }
    if has(&|i| matches!(i, Item::MLeaderStyle(_))) {
        let kept = doc
            .mleader_styles()
            .iter()
            .filter(|s| !items.contains(&Item::MLeaderStyle(s.name.clone())))
            .cloned()
            .collect();
        let (current, next) = (doc.current_mleader_style(), doc.next_mleader_style_id());
        actions.push(Box::new(SetMLeaderStyles::new(
            "Purge",
            kept,
            current,
            next,
            Vec::new(),
        )));
    }
    if has(&|i| matches!(i, Item::TextStyle(_))) {
        let kept = doc
            .text_styles()
            .iter()
            .filter(|s| !items.contains(&Item::TextStyle(s.id)))
            .cloned()
            .collect();
        let (current, next) = (doc.current_text_style(), doc.next_text_style_id());
        actions.push(Box::new(SetTextStyles::new(kept, current, next)));
    }
    let mut objects = Vec::new();
    for item in items {
        if let Item::ZeroLength(ids) | Item::EmptyText(ids) = item {
            objects.extend(ids.iter().copied());
        }
    }
    if !objects.is_empty() {
        actions.push(Box::new(RemoveEntities::new(objects)));
    }
    actions
}

/// The external reference records that stay once `xrefs` go.
fn kept_xrefs(doc: &Document, xrefs: &[BlockId]) -> Vec<loricad_core::XrefDef> {
    let mut kept = doc.xrefs().to_vec();
    kept.retain(|x| !xrefs.contains(&x.block));
    kept
}

/// The layers bound to the purged `xrefs` that nothing else uses once they
/// and the blocks `gone` are deleted, as Detach removes them. Worked out on
/// a copy of the drawing.
fn freed_xref_layers(
    doc: &Document,
    xrefs: &[BlockId],
    gone: &dyn Fn(BlockId) -> bool,
) -> Vec<loricad_core::LayerId> {
    if xrefs.is_empty() {
        return Vec::new();
    }
    let bound: Vec<_> = doc
        .xrefs()
        .iter()
        .filter(|x| xrefs.contains(&x.block))
        .flat_map(|x| x.layers.iter().map(|l| l.layer))
        .collect();
    let mut after = doc.clone();
    let blocks = doc.blocks().iter().filter(|b| !gone(b.id)).cloned();
    SetXrefs::new("Purge", kept_xrefs(doc, xrefs)).apply(&mut after);
    SetBlocks::new("Purge", blocks.collect()).apply(&mut after);
    bound
        .into_iter()
        .filter(|l| after.layer_delete_blocker(*l).is_none())
        .collect()
}
