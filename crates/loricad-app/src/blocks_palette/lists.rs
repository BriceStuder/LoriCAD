//! What each tab of the palette lists, worked out from the drawing and the
//! library without drawing anything, so it can be tested.

use loricad_content::library::{fold, layer_of, BlockInfo, FolderLayer};
use std::collections::HashMap;
use std::sync::Arc;

use loricad_core::{BlockDef, BlockId, Document};

use super::recent::RecentBlock;

/// One thumbnail: a block of the drawing, or one of the library.
#[derive(Clone, Debug, PartialEq)]
pub enum Tile {
    Drawing {
        id: BlockId,
        name: String,
        /// As for a library block, when the library has one of this name.
        layer: Option<String>,
    },
    Library {
        info: BlockInfo,
        /// The drawing has a block of this name already.
        in_drawing: bool,
        /// The layer it goes on (see [`with_layers`]); `None` is the current one.
        layer: Option<String>,
    },
}

impl Tile {
    pub fn name(&self) -> &str {
        match self {
            Tile::Drawing { name, .. } => name,
            Tile::Library { info, .. } => &info.name,
        }
    }

    /// Whether the tile has every word of `filter` in its name, description
    /// or tags, accents and case aside.
    pub fn matches(&self, filter: &str) -> bool {
        let text = match self {
            Tile::Drawing { name, .. } => fold(name),
            Tile::Library { info, .. } => fold(&format!(
                "{} {} {}",
                info.name,
                info.description,
                info.tags.join(" ")
            )),
        };
        fold(filter)
            .split_whitespace()
            .all(|word| text.contains(word))
    }
}

/// The tiles that match `filter`, in the order given.
pub fn filtered(tiles: Vec<Tile>, filter: &str) -> Vec<Tile> {
    tiles.into_iter().filter(|t| t.matches(filter)).collect()
}

/// Notes on each block the layer its folder in the library says, for when
/// Library layer is ticked. A block of the drawing is looked for by name
/// among `library`, the library's blocks.
pub fn with_layers(
    mut tiles: Vec<Tile>,
    library: &[BlockInfo],
    layers: &[(String, FolderLayer)],
) -> Vec<Tile> {
    if layers.is_empty() {
        return tiles;
    }
    let folders: HashMap<String, &str> = library
        .iter()
        .map(|b| (b.name.to_lowercase(), b.folder.as_str()))
        .collect();
    let named = |folder: &str| layer_of(layers, folder).map(|(_, l)| l.name.clone());
    for tile in &mut tiles {
        match tile {
            Tile::Library { info, layer, .. } => *layer = named(&info.folder),
            Tile::Drawing { name, layer, .. } => {
                *layer = folders.get(&name.to_lowercase()).and_then(|f| named(f));
            }
        }
    }
    tiles
}

/// The layer all of `tiles` go on, when every one has the same.
pub fn common_layer(tiles: &[Tile]) -> Option<String> {
    let mut names = tiles.iter().map(|tile| match tile {
        Tile::Library { layer, .. } | Tile::Drawing { layer, .. } => layer.as_deref(),
    });
    let first = names.next()??;
    names
        .all(|name| name.is_some_and(|n| n.eq_ignore_ascii_case(first)))
        .then(|| first.to_owned())
}

/// Whether `doc` has a block called `name`, case aside.
fn drawing_has(doc: &Document, name: &str) -> bool {
    drawing_block(doc, name).is_some()
}

/// The block of `doc` called `name`, unless it is an attached xref: an xref
/// is shown in the External References palette, never as a block.
fn drawing_block<'a>(doc: &'a Document, name: &str) -> Option<&'a Arc<BlockDef>> {
    doc.block_named(name).filter(|b| !doc.is_xref_block(b.id))
}

fn library_tile(info: BlockInfo, doc: &Document) -> Tile {
    let in_drawing = drawing_has(doc, &info.name);
    Tile::Library {
        info,
        in_drawing,
        layer: None,
    }
}

/// The named blocks of `doc` (not the anonymous `*` ones, nor the attached
/// xrefs), by name, accents and case aside.
pub fn drawing_tiles(doc: &Document) -> Vec<Tile> {
    let mut blocks: Vec<_> = doc
        .blocks()
        .iter()
        .filter(|b| !b.name.starts_with('*') && !doc.is_xref_block(b.id))
        .collect();
    blocks.sort_by_cached_key(|b| fold(&b.name));
    blocks
        .into_iter()
        .map(|b| Tile::Drawing {
            id: b.id,
            name: b.name.clone(),
            layer: None,
        })
        .collect()
}

/// The library blocks `infos`, each marked when the drawing has it.
pub fn library_tiles(infos: Vec<BlockInfo>, doc: &Document) -> Vec<Tile> {
    infos.into_iter().map(|i| library_tile(i, doc)).collect()
}

/// The Recent tab: the blocks last inserted, newest first, each once by
/// name. A drawing's block shows only when the open drawing has it; one the
/// library also has (by name) shows as the library's.
pub fn recent_tiles(recents: &[RecentBlock], library: &[BlockInfo], doc: &Document) -> Vec<Tile> {
    let mut tiles: Vec<Tile> = Vec::new();
    for recent in recents {
        let tile = match recent {
            RecentBlock::Library(id) => library
                .iter()
                .find(|b| b.id == *id)
                .map(|b| library_tile(b.clone(), doc)),
            RecentBlock::Drawing(name) => {
                match library.iter().find(|b| b.name.eq_ignore_ascii_case(name)) {
                    Some(b) => Some(library_tile(b.clone(), doc)),
                    None => drawing_block(doc, name).map(|b| Tile::Drawing {
                        id: b.id,
                        name: b.name.clone(),
                        layer: None,
                    }),
                }
            }
        };
        if let Some(tile) = tile {
            if !tiles
                .iter()
                .any(|t| t.name().eq_ignore_ascii_case(tile.name()))
            {
                tiles.push(tile);
            }
        }
    }
    tiles
}

/// Whether `folder` is `within` or inside it, case aside.
fn is_within(folder: &str, within: &str) -> bool {
    let (folder, within) = (folder.to_lowercase(), within.to_lowercase());
    folder == within || folder.starts_with(&format!("{within}/"))
}

/// The Library tab's list: "" (the blocks at the top of the library, shown
/// as My blocks) and then each top folder, with how many blocks each holds
/// at any depth.
pub fn shelves(blocks: &[BlockInfo], folders: &[String]) -> Vec<(String, usize)> {
    let mut list = vec![(
        String::new(),
        blocks.iter().filter(|b| b.folder.is_empty()).count(),
    )];
    for folder in folders.iter().filter(|f| !f.contains('/')) {
        let count = blocks
            .iter()
            .filter(|b| is_within(&b.folder, folder))
            .count();
        list.push((folder.clone(), count));
    }
    list
}

/// The folders directly inside top folder `shelf`, by their own names (the
/// chips under the list). None for the top of the library.
pub fn chips(folders: &[String], shelf: &str) -> Vec<String> {
    if shelf.is_empty() {
        return Vec::new();
    }
    folders
        .iter()
        .filter_map(|f| {
            let (parent, name) = f.rsplit_once('/')?;
            parent.eq_ignore_ascii_case(shelf).then(|| name.to_owned())
        })
        .collect()
}

/// The blocks a shelf shows: those at the top of the library for `""`;
/// otherwise those of the folder, or of chip `chip` inside it, at any depth.
pub fn on_shelf(blocks: &[BlockInfo], shelf: &str, chip: Option<&str>) -> Vec<BlockInfo> {
    blocks
        .iter()
        .filter(|b| match (shelf.is_empty(), chip) {
            (true, _) => b.folder.is_empty(),
            (false, None) => is_within(&b.folder, shelf),
            (false, Some(chip)) => is_within(&b.folder, &format!("{shelf}/{chip}")),
        })
        .cloned()
        .collect()
}

/// `shelf` if the library still has it at the top, else the top of the
/// library.
pub fn shelf_or_top(shelves: &[(String, usize)], shelf: &str) -> String {
    shelves
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(shelf))
        .map_or_else(String::new, |(name, _)| name.clone())
}
