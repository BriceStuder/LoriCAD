//! Hatch patterns in the Content Manager (issue #324): their own part of the
//! tree (My patterns and its folders, Built-in, Favourites, Recent, Trash), their
//! pictures or list in the contents pane, their details, and the import of a
//! `.pat` file. A double-click starts HATCH with the pattern.
//!
//! A pattern is not brought into a drawing as a block is: a hatch carries its
//! own pattern lines, so the library only makes a pattern known to HATCH (see
//! `hatch_memory::pattern_def`).

use loricad_content::library::{fold, Library};
use loricad_core::hatch::{builtin, PatternDef};

use loricad_ui::key;
use rust_i18n::t;

use super::Env;

mod drawing;
mod import;
mod import_window;
mod pane;
mod run;
pub(super) mod tree;

pub use drawing::{selected_pattern_names, Drawn};
pub use import::PatternDraft;
pub use run::PatternAction;

/// Where in the patterns' part of the tree the window is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PatternPlace {
    /// My patterns, in this folder (`""` for the top).
    Mine(String),
    /// The patterns the open drawing's hatches use.
    Drawing,
    BuiltIn,
    Favourites,
    /// The patterns last used to hatch.
    Recent,
    Trash,
}

impl PatternPlace {
    /// The heading of the contents pane.
    fn title(&self) -> String {
        match self {
            Self::Mine(path) if path.is_empty() => t!("My patterns").into_owned(),
            Self::Mine(path) => format!("{} / {}", t!("My patterns"), path.replace('/', " / ")),
            Self::Drawing => t!("Patterns of this drawing").into_owned(),
            Self::BuiltIn => t!("Built-in patterns").into_owned(),
            Self::Favourites => t!("Favourite patterns").into_owned(),
            Self::Recent => t!("Patterns used recently").into_owned(),
            Self::Trash => t!("Patterns in the Trash").into_owned(),
        }
    }

    /// What the contents pane says when the place is empty (an English key).
    fn empty_text(&self) -> &'static str {
        match self {
            Self::Favourites => key!("No favourites yet: pick a pattern and choose Favourite."),
            Self::Recent => key!("No pattern used yet: the patterns you hatch with come here."),
            Self::Trash => key!("The Trash is empty."),
            Self::Drawing => key!("No hatch of this drawing has a pattern. Hatch with HATCH."),
            _ => key!("Nothing here yet. Add patterns from a .pat file with Import."),
        }
    }
}

/// A pattern the user picked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Chosen {
    Library(i64),
    /// A built-in pattern, by name.
    BuiltIn(String),
    Trashed(i64),
    /// A pattern of the open drawing, by name.
    Drawing(String),
}

/// A name being typed.
#[derive(Clone, Debug)]
pub enum PatternEditing {
    NewFolder { parent: String, text: String },
    RenameFolder { path: String, text: String },
    Rename { id: i64, text: String },
}

/// What the window keeps of patterns between frames.
#[derive(Default)]
pub struct PatternState {
    pub chosen: Option<Chosen>,
    pub editing: Option<PatternEditing>,
    pub import: Option<PatternDraft>,
    /// The description being typed, and the pattern it is for.
    pub description: Option<(i64, String)>,
    /// The import window draws every pattern at its real size, a coarse one
    /// included (else it is drawn smaller to show a few repeats).
    pub true_size: bool,
    /// Patterns of the drawing to add whose name is taken (built in when
    /// the flag says so): the first waits for the user's answer.
    pub waiting: Vec<(String, bool)>,
}

/// One pattern to show.
#[derive(Clone, Debug)]
pub struct Item {
    pub chosen: Chosen,
    pub def: PatternDef,
    pub favourite: bool,
    /// A pattern of the drawing: how many hatches use it, and whether the
    /// library or the built-in patterns have it.
    pub drawn: Option<Drawn>,
}

/// What the patterns' part of the window shows in one frame.
#[derive(Default)]
pub struct PatternSnap {
    pub problem: Option<String>,
    pub folders: Vec<String>,
    /// The folders directly in the place shown (My patterns only).
    pub subfolders: Vec<String>,
    pub items: Vec<Item>,
    pub chosen: Option<Item>,
    pub favourites: usize,
    pub trash: usize,
}

fn library_item(p: &loricad_content::library::PatternInfo, lib: &Library) -> Item {
    let chosen = if p.deleted == 0 {
        Chosen::Library(p.id)
    } else {
        Chosen::Trashed(p.id)
    };
    Item {
        chosen,
        def: p.definition.clone(),
        favourite: p.deleted == 0 && lib.is_favourite_pattern(p.name()),
        drawn: None,
    }
}

/// The built-in or live library pattern `name` (any case), as a list of
/// names (favourites, recents) holds it.
fn named_item(name: &str, lib: &Library) -> Option<Item> {
    match builtin().find(name) {
        Some(def) => Some(built_in_item(def, Some(lib))),
        None => lib
            .patterns()
            .iter()
            .find(|p| p.name().eq_ignore_ascii_case(name))
            .map(|p| library_item(p, lib)),
    }
}

fn built_in_item(def: &PatternDef, lib: Option<&Library>) -> Item {
    Item {
        chosen: Chosen::BuiltIn(def.name.clone()),
        def: def.clone(),
        favourite: lib.is_some_and(|l| l.is_favourite_pattern(&def.name)),
        drawn: None,
    }
}

/// Whether the name or description of `def` has every one of the search's
/// words.
fn matches(def: &PatternDef, words: &[String]) -> bool {
    let text = fold(&format!("{} {}", def.name, def.description));
    words.iter().all(|w| text.contains(w.as_str()))
}

impl PatternSnap {
    pub fn take(place: &PatternPlace, state: &PatternState, search: &str, env: &Env) -> Self {
        let words: Vec<String> = fold(search).split_whitespace().map(str::to_owned).collect();
        let read = env.library.with(|lib| {
            let mut snap = PatternSnap {
                folders: lib.pattern_folders(),
                favourites: lib.pattern_favourites().len(),
                trash: lib.pattern_trash().len(),
                ..PatternSnap::default()
            };
            snap.items = match place {
                PatternPlace::Mine(path) => {
                    snap.subfolders = snap
                        .folders
                        .iter()
                        .filter(|f| {
                            loricad_content::blocks_payload::folder::same(
                                loricad_content::blocks_payload::folder::parent(f),
                                path,
                            )
                        })
                        .cloned()
                        .collect();
                    lib.patterns_in(path)
                        .iter()
                        .map(|p| library_item(p, lib))
                        .collect()
                }
                PatternPlace::Drawing => drawing::items(env.document, Some(lib)),
                PatternPlace::BuiltIn => builtin()
                    .patterns
                    .iter()
                    .map(|d| built_in_item(d, Some(lib)))
                    .collect(),
                PatternPlace::Favourites => lib
                    .pattern_favourites()
                    .iter()
                    .filter_map(|name| named_item(name, lib))
                    .collect(),
                PatternPlace::Recent => lib
                    .pattern_recents()
                    .iter()
                    .filter_map(|name| named_item(name, lib))
                    .collect(),
                PatternPlace::Trash => lib
                    .pattern_trash()
                    .iter()
                    .map(|p| library_item(p, lib))
                    .collect(),
            };
            snap.chosen = match &state.chosen {
                Some(Chosen::Library(id) | Chosen::Trashed(id)) => {
                    lib.pattern(*id).map(|p| library_item(&p, lib))
                }
                Some(Chosen::BuiltIn(name)) => {
                    builtin().find(name).map(|d| built_in_item(d, Some(lib)))
                }
                Some(Chosen::Drawing(name)) => drawing::item(env.document, Some(lib), name),
                None => None,
            };
            snap
        });
        let mut snap = read.unwrap_or_else(|error| {
            // Without a library the built-in patterns can still be shown.
            let mut snap = PatternSnap {
                problem: Some(error.to_string()),
                ..PatternSnap::default()
            };
            if *place == PatternPlace::BuiltIn {
                snap.items = builtin()
                    .patterns
                    .iter()
                    .map(|d| built_in_item(d, None))
                    .collect();
            }
            if *place == PatternPlace::Drawing {
                snap.items = drawing::items(env.document, None);
            }
            match &state.chosen {
                Some(Chosen::BuiltIn(name)) => {
                    snap.chosen = builtin().find(name).map(|d| built_in_item(d, None));
                }
                Some(Chosen::Drawing(name)) => {
                    snap.chosen = drawing::item(env.document, None, name)
                }
                _ => {}
            }
            snap
        });
        snap.items.retain(|i| matches(&i.def, &words));
        snap
    }
}

#[cfg(test)]
mod tests;
