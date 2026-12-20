//! Hatch patterns in the library (issue #324): the user's own patterns,
//! read from `.pat` files, kept beside the blocks in the same SQLite file.
//! They are kept as every kind of definition is (see `shelf.rs`); this file
//! says what a pattern is and gives the shared code its pattern names.
//!
//! A library pattern never has a built-in name (SOLID, USER or one of
//! `loricad_core::hatch::builtin`'s): the hatch would not know which to use.

use loricad_core::hatch::{is_built_in, PatternCatalog, PatternDef, MAX_NAME};

use super::capture::NameTaken;
use super::db::Index;
use super::error::LibraryError;
use super::shelf::{self, Kind, Shelf, Shelved, Stored};
use super::Library;

/// A pattern of the library.
pub type PatternInfo = Shelved<PatternDef>;
/// What a pattern import did.
pub type PatternImport = shelf::Added;

impl<D: Stored> Shelved<D> {
    pub fn name(&self) -> &str {
        self.definition.name()
    }
}

impl Stored for PatternDef {
    const KIND: Kind = Kind {
        items: "patterns",
        folders: "pattern_folders",
        favourites: "pattern_favourites",
        recents: "pattern_recents",
        noun: "pattern",
    };
    const MAX_NAME: usize = MAX_NAME;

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
        self.to_pat()
    }
    fn from_text(text: &str, metric: bool) -> Option<Self> {
        let mut def = PatternCatalog::parse(text).patterns.into_iter().next()?;
        def.metric = metric;
        Some(def)
    }
    fn check_name(name: &str) -> Result<(), LibraryError> {
        check_pattern_name(name)
    }
    fn is_built_in(name: &str) -> bool {
        is_built_in(name)
    }
    fn description(&self) -> &str {
        &self.description
    }
    fn shelf(index: &Index) -> &Shelf<Self> {
        &index.patterns
    }
}

/// Why `name` cannot be a library pattern's, if it cannot.
pub fn check_pattern_name(name: &str) -> Result<(), LibraryError> {
    let name = name.trim();
    let bad = |why: &str| Err(LibraryError::InvalidName(format!("\"{name}\" {why}")));
    if name.is_empty() {
        return Err(LibraryError::InvalidName("A pattern needs a name.".into()));
    }
    if name.chars().count() > MAX_NAME {
        return bad("is longer than 31 characters.");
    }
    if name
        .chars()
        .any(|c| c.is_whitespace() || matches!(c, ',' | ';' | '*'))
    {
        return bad("has a space, a comma, a semicolon or a star.");
    }
    if is_built_in(name) {
        return bad("is the name of a built-in pattern.");
    }
    Ok(())
}

impl Library {
    /// The live patterns, by name.
    pub fn patterns(&self) -> &[PatternInfo] {
        self.live::<PatternDef>()
    }

    /// The patterns in the Trash, most recently deleted first.
    pub fn pattern_trash(&self) -> &[PatternInfo] {
        &self.index.patterns.trash
    }

    pub fn pattern_folders(&self) -> Vec<String> {
        self.folders_of::<PatternDef>()
    }

    /// The live patterns directly in `path` (`""` for My patterns).
    pub fn patterns_in(&self, path: &str) -> Vec<PatternInfo> {
        self.shelved_in(path)
    }

    /// A pattern, live or in the Trash.
    pub fn pattern(&self, id: i64) -> Option<PatternInfo> {
        self.shelved(id)
    }

    /// The definition of the live pattern called `name` (any case).
    pub fn find_pattern(&self, name: &str) -> Option<PatternDef> {
        self.find_live(name)
    }

    /// The favourite patterns' names in lower case, built-in or not, in the
    /// order they were made favourites.
    pub fn pattern_favourites(&self) -> &[String] {
        &self.index.patterns.favourites
    }

    /// The names of the patterns last used to hatch, in lower case, the last
    /// one first.
    pub fn pattern_recents(&self) -> &[String] {
        &self.index.patterns.recents
    }

    pub fn is_favourite_pattern(&self, name: &str) -> bool {
        self.pattern_favourites().contains(&shelf::key(name))
    }

    /// Adds `patterns`, read from a `.pat` file whose sizes are millimetres
    /// when `metric`, to `folder`. A built-in name or a name that is not
    /// valid is left out; a name the library has is handled as `if_taken`
    /// says (Replace sends the old one to the Trash).
    pub fn add_patterns(
        &mut self,
        patterns: &[PatternDef],
        folder: &str,
        metric: bool,
        if_taken: NameTaken,
        now: u64,
    ) -> Result<PatternImport, LibraryError> {
        self.add_shelved(patterns, folder, metric, if_taken, now)
    }

    /// Renames a live pattern; refused when another one has the name.
    pub fn rename_pattern(&mut self, id: i64, name: &str) -> Result<(), LibraryError> {
        self.rename_shelved::<PatternDef>(id, name)
    }

    pub fn set_pattern_description(&mut self, id: i64, text: &str) -> Result<(), LibraryError> {
        self.describe_shelved::<PatternDef>(id, text)
    }

    /// Says whether the pattern's sizes are millimetres (or inches).
    pub fn set_pattern_metric(&mut self, id: i64, metric: bool) -> Result<(), LibraryError> {
        self.set_shelved_metric::<PatternDef>(id, metric)
    }

    pub fn move_pattern(&mut self, id: i64, to: &str) -> Result<(), LibraryError> {
        self.move_shelved::<PatternDef>(id, to)
    }

    /// Puts several patterns in folder `to`, all or (on an error) none; the
    /// calls below on several patterns do the same.
    pub fn move_patterns(&mut self, ids: &[i64], to: &str) -> Result<(), LibraryError> {
        self.move_all_shelved::<PatternDef>(ids, to)
    }

    /// Makes `name` (a built-in or a library pattern) a favourite or not.
    pub fn set_pattern_favourite(&mut self, name: &str, on: bool) -> Result<(), LibraryError> {
        self.set_shelved_favourite::<PatternDef>(name, on)
    }

    pub fn set_pattern_favourites(
        &mut self,
        names: &[String],
        on: bool,
    ) -> Result<(), LibraryError> {
        self.set_shelved_favourites::<PatternDef>(names, on)
    }

    /// Notes that `name` (a built-in or a library pattern) was just used to
    /// hatch: it goes to the front of Recent. An unknown name changes nothing.
    pub fn touch_recent_pattern(&mut self, name: &str) -> Result<(), LibraryError> {
        self.touch_shelved::<PatternDef>(name)
    }

    /// Sends a live pattern to the Trash.
    pub fn delete_pattern(&mut self, id: i64, now: u64) -> Result<(), LibraryError> {
        self.delete_shelved::<PatternDef>(id, now)
    }

    pub fn delete_patterns(&mut self, ids: &[i64], now: u64) -> Result<(), LibraryError> {
        self.delete_all_shelved::<PatternDef>(ids, now)
    }

    /// Puts a pattern of the Trash back in its folder, under a new name when
    /// a live pattern has taken its own. Returns the name it has.
    pub fn restore_pattern(&mut self, id: i64) -> Result<String, LibraryError> {
        self.restore_shelved::<PatternDef>(id)
    }

    /// Returns the names the patterns have.
    pub fn restore_patterns(&mut self, ids: &[i64]) -> Result<Vec<String>, LibraryError> {
        self.restore_all_shelved::<PatternDef>(ids)
    }

    /// Removes the patterns of the Trash for good; returns how many.
    pub fn empty_pattern_trash(&mut self) -> Result<usize, LibraryError> {
        self.empty_shelved_trash::<PatternDef>()
    }

    pub fn create_pattern_folder(&mut self, path: &str) -> Result<(), LibraryError> {
        self.create_shelved_folder::<PatternDef>(path)
    }

    /// Renames or moves a pattern folder with what it holds.
    pub fn rename_pattern_folder(&mut self, from: &str, to: &str) -> Result<(), LibraryError> {
        self.rename_shelved_folder::<PatternDef>(from, to)
    }

    /// Sends the patterns of a folder, and of the folders inside it, to the
    /// Trash and removes the folders.
    pub fn delete_pattern_folder(&mut self, path: &str, now: u64) -> Result<(), LibraryError> {
        self.delete_shelved_folder::<PatternDef>(path, now)
    }
}
