//! What the library's kinds of definition share (issue #324): hatch patterns
//! and linetypes are each kept the same way, so the code that reads and
//! changes them is written once, here and in `shelf_edits.rs`.
//!
//! A definition is a row holding its text (a `.pat` or `.lin` entry), its
//! folder and whether its sizes are millimetres. Its folders are its kind's
//! own, not the blocks'. A deleted one stays in its row with the time it was
//! deleted, so the Trash is the deleted rows, and only live ones must have
//! different names. Favourites and Recent are kept by name, so a built-in
//! definition can be one too. The tables are made when a library is opened,
//! so a library made before them simply gains them.

use rusqlite::{params, Connection, Transaction};

use super::db::Index;
use super::error::LibraryError;
use crate::blocks_payload::folder;

/// The tables a kind of definition is kept in.
pub struct Kind {
    pub items: &'static str,
    pub folders: &'static str,
    pub favourites: &'static str,
    pub recents: &'static str,
    /// What one is called in a message ("pattern").
    pub noun: &'static str,
}

impl Kind {
    fn schema(&self) -> String {
        let Kind {
            items,
            folders,
            favourites,
            recents,
            ..
        } = self;
        format!(
            "CREATE TABLE IF NOT EXISTS {items} (
                id         INTEGER PRIMARY KEY,
                name_key   TEXT NOT NULL,
                folder     TEXT NOT NULL,
                metric     INTEGER NOT NULL,
                deleted    INTEGER NOT NULL DEFAULT 0,
                definition TEXT NOT NULL
            );
            CREATE UNIQUE INDEX IF NOT EXISTS {items}_live_name ON {items} (name_key) WHERE deleted = 0;
            CREATE TABLE IF NOT EXISTS {folders} (path TEXT PRIMARY KEY);
            CREATE TABLE IF NOT EXISTS {favourites} (
                position INTEGER PRIMARY KEY,
                name_key TEXT NOT NULL UNIQUE
            );
            CREATE TABLE IF NOT EXISTS {recents} (
                position INTEGER PRIMARY KEY,
                name_key TEXT NOT NULL UNIQUE
            );"
        )
    }
}

/// A kind of definition the library keeps.
pub trait Stored: Clone + 'static {
    const KIND: Kind;
    /// The longest name, in characters.
    const MAX_NAME: usize;

    fn name(&self) -> &str;
    fn set_name(&mut self, name: String);
    fn set_description(&mut self, text: String);
    fn metric(&self) -> bool;
    fn set_metric(&mut self, metric: bool);
    /// The text kept in the row.
    fn to_text(&self) -> String;
    /// The definition the row's text and unit make.
    fn from_text(text: &str, metric: bool) -> Option<Self>;
    /// Why `name` (trimmed) cannot be a library one's, if it cannot.
    fn check_name(name: &str) -> Result<(), LibraryError>;
    /// Whether `name` is one of the app's own, which a favourite or Recent
    /// may be without being in the library.
    fn is_built_in(name: &str) -> bool;
    fn description(&self) -> &str;
    /// Where in the library's index the kind is kept.
    #[doc(hidden)]
    fn shelf(index: &Index) -> &Shelf<Self>;
}

/// A definition of the library.
#[derive(Clone, Debug, PartialEq)]
pub struct Shelved<D> {
    pub id: i64,
    /// Its name, description, pattern and unit.
    pub definition: D,
    pub folder: String,
    /// When it went to the Trash (seconds since 1970); 0 while it is live.
    pub deleted: u64,
}

/// What the library holds of one kind, read again after each change.
#[derive(Debug)]
pub struct Shelf<D> {
    /// Live ones, by name.
    pub(crate) live: Vec<Shelved<D>>,
    /// Deleted ones, most recently deleted first.
    pub(crate) trash: Vec<Shelved<D>>,
    pub(crate) folders: Vec<String>,
    /// Names, in the order they were made favourites.
    pub(crate) favourites: Vec<String>,
    /// Names, the one last used first.
    pub(crate) recents: Vec<String>,
}

impl<D> Default for Shelf<D> {
    fn default() -> Self {
        Self {
            live: Vec::new(),
            trash: Vec::new(),
            folders: Vec::new(),
            favourites: Vec::new(),
            recents: Vec::new(),
        }
    }
}

/// What an import did.
#[derive(Debug, Default, PartialEq)]
pub struct Added {
    /// The names given to the definitions added.
    pub added: Vec<String>,
    /// The ones left out, and why.
    pub skipped: Vec<(String, String)>,
}

/// Makes a kind's tables when they are not there.
pub(super) fn ensure<D: Stored>(conn: &Connection) -> Result<(), LibraryError> {
    conn.execute_batch(&D::KIND.schema())?;
    Ok(())
}

pub(super) fn key(name: &str) -> String {
    name.trim().to_lowercase()
}

fn names(conn: &Connection, sql: &str) -> Result<Vec<String>, LibraryError> {
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Reads a kind's definitions, folders, favourites and Recent.
pub(super) fn load<D: Stored>(conn: &Connection) -> Result<Shelf<D>, LibraryError> {
    let kind = D::KIND;
    let mut shelf = Shelf::default();
    let mut stmt = conn.prepare(&format!(
        "SELECT id, folder, metric, deleted, definition FROM {}",
        kind.items
    ))?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, bool>(2)?,
            r.get::<_, i64>(3)?,
            r.get::<_, String>(4)?,
        ))
    })?;
    for row in rows {
        let (id, folder, metric, deleted, text) = row?;
        let Some(definition) = D::from_text(&text, metric) else {
            return Err(LibraryError::Corrupt(format!(
                "{} {id} cannot be read",
                kind.noun
            )));
        };
        let item = Shelved {
            id,
            definition,
            folder,
            deleted: u64::try_from(deleted).unwrap_or(0),
        };
        if item.deleted == 0 {
            shelf.live.push(item);
        } else {
            shelf.trash.push(item);
        }
    }
    shelf.live.sort_by_cached_key(|p| key(p.definition.name()));
    shelf.trash.sort_by_key(|p| std::cmp::Reverse(p.deleted));
    shelf.folders = names(conn, &format!("SELECT path FROM {}", kind.folders))?;
    let ordered = |table: &str| format!("SELECT name_key FROM {table} ORDER BY position");
    shelf.favourites = names(conn, &ordered(kind.favourites))?;
    shelf.recents = names(conn, &ordered(kind.recents))?;
    Ok(shelf)
}

pub(super) fn live_id<D: Stored>(
    tx: &Transaction,
    name: &str,
) -> Result<Option<i64>, LibraryError> {
    match tx.query_row(
        &format!(
            "SELECT id FROM {} WHERE name_key = ?1 AND deleted = 0",
            D::KIND.items
        ),
        params![key(name)],
        |r| r.get(0),
    ) {
        Ok(id) => Ok(Some(id)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(other) => Err(other.into()),
    }
}

/// `name`, or `name_2`, `name_3`... the first that no live one has and
/// that is not built in,
/// shortened to stay within the kind's longest name.
pub(super) fn free_name<D: Stored>(tx: &Transaction, name: &str) -> Result<String, LibraryError> {
    if live_id::<D>(tx, name)?.is_none() && !D::is_built_in(name) {
        return Ok(name.to_owned());
    }
    for n in 2..1000 {
        let tail = format!("_{n}");
        let head: String = name.chars().take(D::MAX_NAME - tail.len()).collect();
        let candidate = format!("{head}{tail}");
        if live_id::<D>(tx, &candidate)?.is_none() && !D::is_built_in(&candidate) {
            return Ok(candidate);
        }
    }
    Err(LibraryError::NameTaken(name.to_owned()))
}

pub(super) fn add_folder<D: Stored>(tx: &Transaction, path: &str) -> Result<(), LibraryError> {
    for above in folder::with_ancestors(path) {
        tx.execute(
            &format!(
                "INSERT OR IGNORE INTO {} (path) VALUES (?1)",
                D::KIND.folders
            ),
            params![above],
        )?;
    }
    Ok(())
}

pub(super) fn write<D: Stored>(tx: &Transaction, id: i64, def: &D) -> Result<(), LibraryError> {
    let changed = tx.execute(
        &format!(
            "UPDATE {} SET name_key = ?2, metric = ?3, definition = ?4 WHERE id = ?1",
            D::KIND.items
        ),
        params![id, key(def.name()), def.metric(), def.to_text()],
    )?;
    if changed == 0 {
        return Err(LibraryError::NotFound);
    }
    Ok(())
}

/// Sends the row `id` to the Trash, taking `name` off the favourites and
/// Recent.
pub(super) fn trash<D: Stored>(
    tx: &Transaction,
    id: i64,
    name: &str,
    now: u64,
) -> Result<(), LibraryError> {
    let kind = D::KIND;
    tx.execute(
        &format!("UPDATE {} SET deleted = ?2 WHERE id = ?1", kind.items),
        params![id, now.max(1) as i64],
    )?;
    for table in [kind.favourites, kind.recents] {
        tx.execute(
            &format!("DELETE FROM {table} WHERE name_key = ?1"),
            params![key(name)],
        )?;
    }
    Ok(())
}

/// Adds `defs` (read from a file whose sizes are millimetres when `metric`)
/// to `folder`, inside an edit. A name that is not valid is left out; a name
/// the library has is handled as `if_taken` says (Replace sends the old one
/// to the Trash).
pub(super) fn add<D: Stored>(
    tx: &Transaction,
    defs: &[D],
    folder: &str,
    metric: bool,
    if_taken: super::NameTaken,
    now: u64,
) -> Result<Added, LibraryError> {
    use super::NameTaken;
    let mut report = Added::default();
    for def in defs {
        let name = def.name().trim();
        // A built-in name is taken for good: kept under a new name when
        // asked to.
        let renamed;
        let name = if D::is_built_in(name) && if_taken == NameTaken::KeepBoth {
            renamed = free_name::<D>(tx, name)?;
            renamed.as_str()
        } else {
            name
        };
        if let Err(why) = D::check_name(name) {
            report.skipped.push((name.to_owned(), why.to_string()));
            continue;
        }
        let name = match (live_id::<D>(tx, name)?, if_taken) {
            (None, _) => name.to_owned(),
            (Some(_), NameTaken::Cancel) => {
                let why = format!("the library has a {} of this name", D::KIND.noun);
                report.skipped.push((name.to_owned(), why));
                continue;
            }
            (Some(_), NameTaken::KeepBoth) => free_name::<D>(tx, name)?,
            (Some(old), NameTaken::Replace) => {
                trash::<D>(tx, old, name, now)?;
                name.to_owned()
            }
        };
        let mut def = def.clone();
        def.set_name(name.clone());
        def.set_metric(metric);
        tx.execute(
            &format!(
                "INSERT INTO {} (name_key, folder, metric, definition) VALUES (?1, ?2, ?3, ?4)",
                D::KIND.items
            ),
            params![key(&name), folder, metric, def.to_text()],
        )?;
        report.added.push(name);
    }
    add_folder::<D>(tx, folder)?;
    Ok(report)
}
