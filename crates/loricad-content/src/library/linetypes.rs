//! Linetypes in the library (issue #324): the user's own, read from `.lin`
//! files and kept whole (text and shape elements too), as every kind of
//! definition is (see `shelf.rs`). This file says what a linetype is and
//! gives the shared code its linetype names.
//!
//! A library linetype never has a built-in name (CONTINUOUS, BYLAYER,
//! BYBLOCK or a stock one, see `loricad_core::linetype::is_built_in`): a
//! drawing could not tell which one a name means.

use loricad_core::linetype::{is_built_in, LinetypeDef, MAX_NAME_BYTES};

use super::capture::NameTaken;
use super::db::Index;
use super::error::LibraryError;
use super::shelf::{self, Kind, OnShelf, Shelf, Shelved, Stored};
use super::Library;

/// A linetype of the library.
pub type LinetypeInfo = Shelved<LinetypeDef>;

/// Characters a linetype name cannot have (AutoCAD's list, and the comma
/// and star a `.lin` header gives a meaning to).
const NOT_IN_NAME: &[char] = &[
    '<', '>', '/', '\\', '"', ':', ';', '?', '*', '|', ',', '=', '`',
];

impl Stored for LinetypeDef {
    const KIND: Kind = Kind {
        items: "linetypes",
        folders: "linetype_folders",
        favourites: "linetype_favourites",
        recents: "linetype_recents",
        noun: "linetype",
    };
    const MAX_NAME: usize = MAX_NAME_BYTES;

    fn name(&self) -> &str {
        &self.name
    }
    fn set_name(&mut self, name: String) {
        self.name = name;
    }
    fn set_description(&mut self, text: String) {
        self.description = text;
    }
    fn metric(&self) -> bool {
        self.metric
    }
    fn set_metric(&mut self, metric: bool) {
        self.metric = metric;
    }
    fn to_text(&self) -> String {
        self.to_lin()
    }
    fn from_text(text: &str, metric: bool) -> Option<Self> {
        LinetypeDef::parse(text, metric)
    }
    fn check_name(name: &str) -> Result<(), LibraryError> {
        check_linetype_name(name)
    }
    fn is_built_in(name: &str) -> bool {
        is_built_in(name)
    }
}

impl OnShelf for LinetypeDef {
    fn shelf(index: &Index) -> &Shelf<Self> {
        &index.linetypes
    }
}

/// Why `name` cannot be a library linetype's, if it cannot.
pub fn check_linetype_name(name: &str) -> Result<(), LibraryError> {
    let name = name.trim();
    let bad = |why: &str| Err(LibraryError::InvalidName(format!("\"{name}\" {why}")));
    if name.is_empty() {
        return Err(LibraryError::InvalidName("A linetype needs a name.".into()));
    }
    if name.len() > MAX_NAME_BYTES {
        return bad("is too long.");
    }
    if name
        .chars()
        .any(|c| c.is_control() || NOT_IN_NAME.contains(&c))
    {
        return bad("has a character a linetype name cannot have.");
    }
    if is_built_in(name) {
        return bad("is the name of a built-in linetype.");
    }
    Ok(())
}

impl Library {
    /// The live linetypes, by name.
    pub fn linetypes(&self) -> &[LinetypeInfo] {
        self.live::<LinetypeDef>()
    }

    /// The linetypes in the Trash, most recently deleted first.
    pub fn linetype_trash(&self) -> &[LinetypeInfo] {
        &self.index.linetypes.trash
    }

    pub fn linetype_folders(&self) -> Vec<String> {
        self.folders_of::<LinetypeDef>()
    }

    /// The live linetypes directly in `path` (`""` for My linetypes).
    pub fn linetypes_in(&self, path: &str) -> Vec<LinetypeInfo> {
        self.shelved_in(path)
    }

    /// A linetype, live or in the Trash.
    pub fn linetype(&self, id: i64) -> Option<LinetypeInfo> {
        self.shelved(id)
    }

    /// The definition of the live linetype called `name` (any case).
    pub fn find_linetype(&self, name: &str) -> Option<LinetypeDef> {
        self.find_live(name)
    }

    /// The favourite linetypes' names in lower case, built-in or not, in the
    /// order they were made favourites.
    pub fn linetype_favourites(&self) -> &[String] {
        &self.index.linetypes.favourites
    }

    /// The names of the linetypes last loaded, in lower case, the last first.
    pub fn linetype_recents(&self) -> &[String] {
        &self.index.linetypes.recents
    }

    pub fn is_favourite_linetype(&self, name: &str) -> bool {
        self.linetype_favourites().contains(&shelf::key(name))
    }

    /// Adds `linetypes`, read from a `.lin` file whose lengths are
    /// millimetres when `metric`, to `folder`. A built-in name or a name
    /// that is not valid is left out; a name the library has is handled as
    /// `if_taken` says (Replace sends the old one to the Trash).
    pub fn add_linetypes(
        &mut self,
        linetypes: &[LinetypeDef],
        folder: &str,
        metric: bool,
        if_taken: NameTaken,
        now: u64,
    ) -> Result<shelf::Added, LibraryError> {
        self.add_shelved(linetypes, folder, metric, if_taken, now)
    }

    /// Renames a live linetype; refused when another one has the name.
    pub fn rename_linetype(&mut self, id: i64, name: &str) -> Result<(), LibraryError> {
        self.rename_shelved::<LinetypeDef>(id, name)
    }

    pub fn set_linetype_description(&mut self, id: i64, text: &str) -> Result<(), LibraryError> {
        self.describe_shelved::<LinetypeDef>(id, text)
    }

    /// Says whether the linetype's lengths are millimetres (or inches).
    pub fn set_linetype_metric(&mut self, id: i64, metric: bool) -> Result<(), LibraryError> {
        self.set_shelved_metric::<LinetypeDef>(id, metric)
    }

    pub fn move_linetype(&mut self, id: i64, to: &str) -> Result<(), LibraryError> {
        self.move_shelved::<LinetypeDef>(id, to)
    }

    /// Makes `name` (a built-in or a library linetype) a favourite or not.
    pub fn set_linetype_favourite(&mut self, name: &str, on: bool) -> Result<(), LibraryError> {
        self.set_shelved_favourite::<LinetypeDef>(name, on)
    }

    /// Notes that `name` (a built-in or a library linetype) was just loaded
    /// into a drawing: it goes to the front of Recent.
    pub fn touch_recent_linetype(&mut self, name: &str) -> Result<(), LibraryError> {
        self.touch_shelved::<LinetypeDef>(name)
    }

    /// Sends a live linetype to the Trash.
    pub fn delete_linetype(&mut self, id: i64, now: u64) -> Result<(), LibraryError> {
        self.delete_shelved::<LinetypeDef>(id, now)
    }

    /// Puts a linetype of the Trash back in its folder, under a new name when
    /// a live one has taken its own. Returns the name it has.
    pub fn restore_linetype(&mut self, id: i64) -> Result<String, LibraryError> {
        self.restore_shelved::<LinetypeDef>(id)
    }

    /// Removes the linetypes of the Trash for good; returns how many.
    pub fn empty_linetype_trash(&mut self) -> Result<usize, LibraryError> {
        self.empty_shelved_trash::<LinetypeDef>()
    }

    pub fn create_linetype_folder(&mut self, path: &str) -> Result<(), LibraryError> {
        self.create_shelved_folder::<LinetypeDef>(path)
    }

    /// Renames or moves a linetype folder with what it holds.
    pub fn rename_linetype_folder(&mut self, from: &str, to: &str) -> Result<(), LibraryError> {
        self.rename_shelved_folder::<LinetypeDef>(from, to)
    }

    /// Sends the linetypes of a folder, and of the folders inside it, to the
    /// Trash and removes the folders.
    pub fn delete_linetype_folder(&mut self, path: &str, now: u64) -> Result<(), LibraryError> {
        self.delete_shelved_folder::<LinetypeDef>(path, now)
    }
}
