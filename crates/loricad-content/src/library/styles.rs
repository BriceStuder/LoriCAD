//! Styles in the library (issue #324): text styles, and in time dimension,
//! multileader and table styles. A style is kept as a small drawing holding
//! it and whatever it uses (a dimension style's text style and arrow
//! blocks...), read and written by the one `.lcad` codec, so a kind of style
//! only says how to take its style out of a drawing (`StyleKind`). The row's
//! text is `{"name": ..., "description": ..., "drawing": {...}}`.
//!
//! A kind of style has no built-in ones: Standard is in every drawing, and a
//! user's own Standard may be kept in the library like any other style.

use std::marker::PhantomData;
use std::sync::Arc;

use loricad_core::Document;
use loricad_files::{FileFormat, NativeFormat};
use serde_json::{json, Value};

use super::db::Index;
use super::error::LibraryError;
use super::shelf::{Kind, Shelf, Stored};

/// The longest style name, in characters (a DXF table name's limit).
pub const MAX_STYLE_NAME: usize = 255;

/// Characters a style name cannot have (AutoCAD's list for table names).
const NOT_IN_NAME: &[char] = &[
    '<', '>', '/', '\\', '"', ':', ';', '?', '*', '|', ',', '=', '`',
];

/// What a kind of style has of its own.
pub trait StyleKind: 'static {
    /// The library's tables for the kind.
    const KIND: Kind;
    /// The drawing's styles of the kind, by name, in its order.
    fn names(doc: &Document) -> Vec<String>;
    /// A drawing holding the style `name` (any case) of `doc` and what it
    /// uses, in `doc`'s units.
    fn extract(doc: &Document, name: &str) -> Option<Document>;
    /// Renames the drawing's style `from` (any case) to `to`.
    fn rename(doc: &mut Document, from: &str, to: &str);
    /// Whether style `a` of `da` and style `b` of `db` are the same but for
    /// their names and ids.
    fn same(da: &Document, a: &str, db: &Document, b: &str) -> bool;
    #[doc(hidden)]
    fn shelf(index: &Index) -> &Shelf<Styled<Self>>
    where
        Self: Sized;
}

/// A style of kind `K`, kept in a drawing of its own.
pub struct Styled<K> {
    name: String,
    description: String,
    metric: bool,
    drawing: Arc<Document>,
    kind: PhantomData<fn() -> K>,
}

impl<K: StyleKind> Styled<K> {
    /// The style `name` (any case) of `doc`, with what it uses.
    pub fn from_drawing(doc: &Document, name: &str, description: &str) -> Option<Self> {
        let name = K::names(doc)
            .into_iter()
            .find(|n| n.eq_ignore_ascii_case(name))?;
        let drawing = K::extract(doc, &name)?;
        Some(Self {
            name,
            description: description.to_owned(),
            metric: doc.units().metric(),
            drawing: Arc::new(drawing),
            kind: PhantomData,
        })
    }

    /// The drawing that holds the style under its name.
    pub fn drawing(&self) -> &Document {
        &self.drawing
    }

    /// Whether `self` and `other` are the same style but for their names.
    pub fn same(&self, other: &Self) -> bool {
        K::same(&self.drawing, &self.name, &other.drawing, &other.name)
    }
}

impl<K> Clone for Styled<K> {
    fn clone(&self) -> Self {
        Self {
            name: self.name.clone(),
            description: self.description.clone(),
            metric: self.metric,
            drawing: Arc::clone(&self.drawing),
            kind: PhantomData,
        }
    }
}

impl<K> std::fmt::Debug for Styled<K> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Styled")
            .field("name", &self.name)
            .field("description", &self.description)
            .field("metric", &self.metric)
            .finish_non_exhaustive()
    }
}

impl<K: StyleKind> PartialEq for Styled<K> {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
            && self.description == other.description
            && self.metric == other.metric
            && self.same(other)
    }
}

impl<K: StyleKind> Stored for Styled<K> {
    const KIND: Kind = K::KIND;
    const MAX_NAME: usize = MAX_STYLE_NAME;

    fn name(&self) -> &str {
        &self.name
    }
    fn set_name(&mut self, name: String) {
        K::rename(Arc::make_mut(&mut self.drawing), &self.name, &name);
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
        // A drawing the codec cannot write is kept as nothing: the row
        // will not read back, and the library says so.
        let drawing = NativeFormat
            .write(&self.drawing)
            .ok()
            .and_then(|e| serde_json::from_slice::<Value>(&e.bytes).ok())
            .unwrap_or(Value::Null);
        let row = json!({
            "name": self.name,
            "description": self.description,
            "drawing": drawing,
        });
        row.to_string()
    }
    fn from_text(text: &str, metric: bool) -> Option<Self> {
        let row: Value = serde_json::from_str(text).ok()?;
        let name = row.get("name")?.as_str()?.to_owned();
        let description = row.get("description")?.as_str()?.to_owned();
        let bytes = serde_json::to_vec(row.get("drawing")?).ok()?;
        let drawing = NativeFormat.read(&bytes).ok()?.document;
        if !K::names(&drawing).contains(&name) {
            return None;
        }
        Some(Self {
            name,
            description,
            metric,
            drawing: Arc::new(drawing),
            kind: PhantomData,
        })
    }
    fn check_name(name: &str) -> Result<(), LibraryError> {
        check_style_name(name)
    }
    fn is_built_in(_name: &str) -> bool {
        false
    }
    fn description(&self) -> &str {
        &self.description
    }
    fn shelf(index: &Index) -> &Shelf<Self> {
        K::shelf(index)
    }
}

/// Why `name` cannot be a library style's, if it cannot.
pub fn check_style_name(name: &str) -> Result<(), LibraryError> {
    let name = name.trim();
    let bad = |why: &str| Err(LibraryError::InvalidName(format!("\"{name}\" {why}")));
    if name.is_empty() {
        return Err(LibraryError::InvalidName("A style needs a name.".into()));
    }
    if name.chars().count() > MAX_STYLE_NAME {
        return bad("is too long.");
    }
    if name
        .chars()
        .any(|c| c.is_control() || NOT_IN_NAME.contains(&c))
    {
        return bad("has a character a style name cannot have.");
    }
    Ok(())
}
