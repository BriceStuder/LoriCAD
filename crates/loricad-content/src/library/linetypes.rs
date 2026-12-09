//! Linetypes in the library (issue #324): the user's own, read from `.lin`
//! files and kept whole (text and shape elements too), as every kind of
//! definition is (see `shelf.rs`). This file says what a linetype is and
//! gives the shared code its linetype names.
//!
//! A library linetype never has a built-in name (CONTINUOUS, BYLAYER,
//! BYBLOCK or a stock one, see `loricad_core::linetype::is_built_in`): a
//! drawing could not tell which one a name means.

use loricad_core::linetype::{is_built_in, LinetypeDef, MAX_NAME_BYTES};

use super::db::Index;
use super::error::LibraryError;
use super::shelf::{Kind, Shelf, Shelved, Stored};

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
    fn description(&self) -> &str {
        &self.description
    }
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
