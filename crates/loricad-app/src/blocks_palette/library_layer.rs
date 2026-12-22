//! The layer a library block, or the drawing's block of the same name, goes
//! on when Library layer is ticked: the one its folder (or the nearest above
//! it) is set to in the Content Manager, made with the properties kept there
//! when the drawing lacks it. A layer the drawing has is used as it is. The
//! current layer never changes.

use loricad_commands::{AddLayer, Cancelled, Editor, SetLinetypes, Transaction, Wording};
use loricad_content::blocks_payload::BlockUuid;
use loricad_content::library::{layer_of, FolderLayer};
use loricad_core::{Document, Layer, LayerId, LinetypeId, Lineweight};
use loricad_ui::key;

use crate::content_library::LibraryHandle;

/// The layer the folder of library block `id` says, if one does.
pub fn of_block(library: &LibraryHandle, id: BlockUuid) -> Option<FolderLayer> {
    let found = library.with(|lib| {
        let block = lib.block(id)?;
        layer_of(lib.folder_layers(), &block.folder).map(|(_, layer)| layer.clone())
    });
    found.ok().flatten()
}

/// The layer for the drawing's block called `name`: that of the library
/// block of the same name, case aside (the library has at most one). The
/// drawing does not keep where its blocks came from.
pub fn of_name(library: &LibraryHandle, name: &str) -> Option<FolderLayer> {
    let key = name.to_lowercase();
    let found = library.with(|lib| {
        let layers = lib.folder_layers();
        if layers.is_empty() {
            return None;
        }
        let blocks = lib.blocks();
        let block = blocks.iter().find(|b| b.name.to_lowercase() == key)?;
        layer_of(layers, &block.folder).map(|(_, layer)| layer.clone())
    });
    found.ok().flatten()
}

/// The layer of `doc` called `name`, case aside.
pub fn named<'a>(doc: &'a Document, name: &str) -> Option<&'a Layer> {
    doc.layers()
        .iter()
        .find(|l| l.name.eq_ignore_ascii_case(name))
}

/// The drawing's layer of that name, or a new one made as `layer` says, in
/// the undo step under way.
pub fn layer_in(tx: &mut Transaction, layer: &FolderLayer) -> LayerId {
    if let Some(found) = named(tx.document(), &layer.name) {
        return found.id;
    }
    let linetype = linetype_in(tx, layer);
    let id = tx.allocate_layer_id();
    tx.perform(AddLayer::new(Layer {
        color: layer.color(),
        linetype,
        lineweight: Lineweight(layer.lineweight),
        ..Layer::new(id, layer.name.as_str())
    }));
    id
}

/// The drawing's linetype of the name `layer` wants, loaded if it is
/// missing; Continuous when it cannot be.
fn linetype_in(tx: &mut Transaction, layer: &FolderLayer) -> LinetypeId {
    let Some(wanted) = &layer.linetype else {
        return LinetypeId::CONTINUOUS;
    };
    let doc = tx.document();
    if let Some(record) = doc.linetypes().named(&wanted.name) {
        return record.id;
    }
    let elements = wanted.elements(doc.units().metric());
    let (mut table, scale) = (doc.linetypes().clone(), doc.linetype_scale());
    match table.add(&wanted.name, &wanted.description, elements) {
        Ok(id) => {
            tx.perform(SetLinetypes::new(table, scale));
            id
        }
        Err(_) => LinetypeId::CONTINUOUS,
    }
}

/// Says so when a block was just placed on a layer that is not shown, as it
/// would otherwise seem not to have been placed.
pub fn say_if_hidden(ed: &Editor, layer: Option<&FolderLayer>) -> Result<(), Cancelled> {
    let Some(layer) = layer else {
        return Ok(());
    };
    let name = layer.name.clone();
    let hidden = ed.read(move |doc| named(doc, &name).is_some_and(|l| !l.is_visible()))?;
    if hidden {
        ed.say(Wording::new(
            key!("The block is on layer %{name}, which is off or frozen: it is not shown."),
            &[("name", &layer.name)],
        ));
    }
    Ok(())
}
