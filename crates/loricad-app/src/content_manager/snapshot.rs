//! What the window shows in one frame, read from the library and the drawing
//! once, so drawing the window never touches either.

use loricad_content::library::{fold, BlockInfo, FolderLayers, Library, Query, TrashRecord};
use loricad_core::BlockId;

use super::{Env, Place, Selected, Window};
use rust_i18n::t;

/// A block of the open drawing.
pub struct DrawingBlock {
    pub id: BlockId,
    pub name: String,
    pub references: usize,
    /// The library has a block of this name already.
    pub in_library: bool,
    pub unit: loricad_core::InsertUnits,
    pub dynamic: bool,
    pub has_attributes: bool,
}

#[derive(Default)]
pub struct Snapshot {
    /// Why the library cannot be shown (no folder, damaged files).
    pub problem: Option<String>,
    /// Every folder of My blocks.
    pub folders: Vec<String>,
    /// The layers set on them.
    pub folder_layers: FolderLayers,
    /// The folders directly in the place shown (My blocks only).
    pub subfolders: Vec<String>,
    /// The blocks to list: those of the place, or the search's.
    pub shown: Vec<BlockInfo>,
    pub trash: Vec<TrashRecord>,
    pub drawing: Vec<DrawingBlock>,
    pub favourites: usize,
    pub recents: usize,
    pub selected: Option<BlockInfo>,
    /// How many folders and blocks the folder chosen holds directly.
    pub folder_items: Option<usize>,
    /// Tells pictures of the library's blocks whether they are stale.
    pub stamp: u64,
    /// What is listed is the whole library's search or filter result (only
    /// in My blocks; the other places are narrowed in place).
    pub searching: bool,
    /// The search words or a filter narrow what is listed, wherever it is.
    pub narrowed: bool,
    /// Blocks in the Trash, before any search narrows the list.
    pub trash_total: usize,
    /// The units the library's blocks are in.
    pub units: Vec<loricad_core::InsertUnits>,
}

/// The search's words, folded for matching.
fn words_of(text: &str) -> Vec<String> {
    fold(text).split_whitespace().map(str::to_owned).collect()
}

/// Whether `name` has every one of `words` (all of them when there are none).
fn has_words(name: &str, words: &[String]) -> bool {
    let name = fold(name);
    words.iter().all(|w| name.contains(w.as_str()))
}

/// `list` kept to the blocks the search and filters let through.
fn narrow(lib: &Library, list: Vec<BlockInfo>, narrowed: bool, query: &Query) -> Vec<BlockInfo> {
    if !narrowed {
        return list;
    }
    let hits: Vec<_> = lib.search(query).into_iter().map(|b| b.id).collect();
    list.into_iter().filter(|b| hits.contains(&b.id)).collect()
}

impl Snapshot {
    pub fn take(win: &Window, env: &Env) -> Snapshot {
        let narrowed = !win.search.trim().is_empty() || win.filter.active();
        let mut snap = Snapshot {
            // My blocks searches the whole library; the other places only
            // narrow what they hold.
            searching: narrowed && matches!(win.place, Place::Mine(_)),
            narrowed,
            drawing: Vec::new(),
            ..Snapshot::default()
        };
        let place = win.place.clone();
        let selected = win.selected.clone();
        let query = win.filter.query(&win.search);
        let searching = snap.searching;
        let words = words_of(&win.search);
        let read = env.library.with(|lib| {
            let mut s = Snapshot::default();
            s.folders = lib.folders();
            s.folder_layers = lib.folder_layers().to_vec();
            s.trash = lib.trash_items();
            s.favourites = lib.favourites().len();
            s.recents = lib.recents().len();
            s.shown = if searching {
                lib.search(&query)
            } else {
                match &place {
                    Place::Mine(folder) => {
                        s.subfolders = lib.subfolders(folder);
                        lib.blocks_in(folder)
                    }
                    Place::Favourites => narrow(lib, lib.favourites(), narrowed, &query),
                    Place::Recent => narrow(lib, lib.recents(), narrowed, &query),
                    Place::Drawing
                    | Place::Trash
                    | Place::Patterns(_)
                    | Place::Linetypes(_)
                    | Place::TextStyles(_)
                    | Place::DimStyles(_)
                    | Place::MLeaderStyles(_)
                    | Place::TableStyles(_) => Vec::new(),
                }
            };
            match &selected {
                Selected::Block(id) => s.selected = lib.block(*id),
                Selected::Folder(path) => {
                    let count = lib.subfolders(path).len() + lib.blocks_in(path).len();
                    s.folder_items = Some(count);
                }
                _ => {}
            }
            let all = lib.blocks();
            let names: Vec<String> = all.iter().map(|b| b.name.clone()).collect();
            for b in &all {
                if !s.units.iter().any(|u| u.code() == b.unit.code()) {
                    s.units.push(b.unit);
                }
            }
            (s, names)
        });
        match read {
            Ok((read, names)) => {
                snap.units = read.units;
                snap.folders = read.folders;
                snap.folder_layers = read.folder_layers;
                snap.subfolders = read.subfolders;
                snap.shown = read.shown;
                snap.trash_total = read.trash.len();
                snap.trash = read
                    .trash
                    .into_iter()
                    .filter(|t| has_words(&t.name, &words))
                    .collect();
                snap.favourites = read.favourites;
                snap.recents = read.recents;
                snap.selected = read.selected;
                snap.folder_items = read.folder_items;
                snap.drawing = env
                    .document
                    .blocks()
                    .iter()
                    .filter(|b| has_words(&b.name, &words))
                    .map(|b| DrawingBlock {
                        id: b.id,
                        name: b.name.clone(),
                        references: env.document.block_references(b.id).len(),
                        in_library: names.iter().any(|n| n.eq_ignore_ascii_case(&b.name)),
                        unit: b.unit,
                        dynamic: b.is_dynamic(),
                        has_attributes: b.entities.iter().any(|e| {
                            matches!(e.entity, loricad_core::Entity::AttributeDefinition(_))
                        }),
                    })
                    .collect();
                snap.drawing
                    .sort_by_cached_key(|b| (b.name.to_lowercase(), b.name.clone()));
            }
            Err(error) => snap.problem = Some(crate::content_library::error_text(&error)),
        }
        snap.stamp = env.library.stamp();
        snap
    }

    /// The drawing's blocks among `chosen`.
    pub fn drawing_blocks(&self, chosen: &[Selected]) -> Vec<&DrawingBlock> {
        let blocks = self.drawing.iter();
        blocks
            .filter(|b| {
                chosen
                    .iter()
                    .any(|c| matches!(c, Selected::Drawing(name) if *name == b.name))
            })
            .collect()
    }

    /// "12 blocks" under the contents.
    pub fn count_text(&self, win: &Window) -> String {
        let count = match (&win.place, self.searching) {
            (_, true) => self.shown.len(),
            (Place::Mine(_), _) => self.shown.len() + self.subfolders.len(),
            (Place::Favourites | Place::Recent, _) => self.shown.len(),
            (Place::Drawing, _) => self.drawing.len(),
            (Place::Trash, _) => self.trash.len(),
            (
                Place::Patterns(_)
                | Place::Linetypes(_)
                | Place::TextStyles(_)
                | Place::DimStyles(_)
                | Place::MLeaderStyles(_)
                | Place::TableStyles(_),
                _,
            ) => 0,
        };
        items_text(count)
    }
}

pub(super) fn items_text(count: usize) -> String {
    if count == 1 {
        t!("1 item").into_owned()
    } else {
        t!("%{count} items", count = count).into_owned()
    }
}
