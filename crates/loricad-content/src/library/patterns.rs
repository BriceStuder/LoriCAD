//! Hatch patterns in the library (issue #324): the user's own patterns,
//! read from `.pat` files, kept beside the blocks in the same SQLite file.
//!
//! A pattern is a row holding its `.pat` text, its folder and whether its
//! sizes are millimetres. Its folders are its own (`pattern_folders`), not
//! the blocks'. A deleted pattern stays in its row with the time it was
//! deleted, so the Trash is the deleted rows, and only live patterns must
//! have different names. Favourites and the patterns last used (Recent) are
//! kept by name, so a built-in pattern can be one too. The tables are made when a library is opened, so a library
//! made before them simply gains them.
//!
//! A library pattern never has a built-in name (SOLID, USER or one of
//! `loricad_core::hatch::builtin`'s): the hatch would not know which to use.

use rusqlite::{params, Connection, Transaction};

use loricad_core::hatch::{is_built_in, PatternCatalog, PatternDef, MAX_NAME};

use super::capture::NameTaken;
use super::error::LibraryError;
use super::Library;
use crate::blocks_payload::folder;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS patterns (
    id         INTEGER PRIMARY KEY,
    name_key   TEXT NOT NULL,
    folder     TEXT NOT NULL,
    metric     INTEGER NOT NULL,
    deleted    INTEGER NOT NULL DEFAULT 0,
    definition TEXT NOT NULL
);
CREATE UNIQUE INDEX IF NOT EXISTS patterns_live_name ON patterns (name_key) WHERE deleted = 0;
CREATE TABLE IF NOT EXISTS pattern_folders (path TEXT PRIMARY KEY);
CREATE TABLE IF NOT EXISTS pattern_favourites (
    position INTEGER PRIMARY KEY,
    name_key TEXT NOT NULL UNIQUE
);
CREATE TABLE IF NOT EXISTS pattern_recents (
    position INTEGER PRIMARY KEY,
    name_key TEXT NOT NULL UNIQUE
);
";

/// A pattern of the library.
#[derive(Clone, Debug, PartialEq)]
pub struct PatternInfo {
    pub id: i64,
    /// Its name, description, lines and unit.
    pub definition: PatternDef,
    pub folder: String,
    /// When it went to the Trash (seconds since 1970); 0 while it is live.
    pub deleted: u64,
}

impl PatternInfo {
    pub fn name(&self) -> &str {
        &self.definition.name
    }
}

/// What the library holds of patterns, read again after each change.
#[derive(Debug, Default)]
pub(crate) struct PatternIndex {
    /// Live patterns, by name.
    pub live: Vec<PatternInfo>,
    /// Deleted ones, most recently deleted first.
    pub trash: Vec<PatternInfo>,
    pub folders: Vec<String>,
    /// Names, in the order they were made favourites.
    pub favourites: Vec<String>,
    /// Names, the one last used to hatch first.
    pub recents: Vec<String>,
}

/// What an import did.
#[derive(Debug, Default, PartialEq)]
pub struct PatternImport {
    /// The names given to the patterns added.
    pub added: Vec<String>,
    /// The patterns left out, and why.
    pub skipped: Vec<(String, String)>,
}

/// Makes the tables when they are not there.
pub(super) fn ensure(conn: &Connection) -> Result<(), LibraryError> {
    conn.execute_batch(SCHEMA)?;
    Ok(())
}

pub(super) fn key(name: &str) -> String {
    name.trim().to_lowercase()
}

/// Reads the patterns, their folders and the favourites.
pub(super) fn load(conn: &Connection) -> Result<PatternIndex, LibraryError> {
    let mut index = PatternIndex::default();
    let mut stmt = conn.prepare("SELECT id, folder, metric, deleted, definition FROM patterns")?;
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
        let Some(mut definition) = PatternCatalog::parse(&text).patterns.into_iter().next() else {
            return Err(LibraryError::Corrupt(format!(
                "pattern {id} cannot be read"
            )));
        };
        definition.metric = metric;
        let info = PatternInfo {
            id,
            definition,
            folder,
            deleted: u64::try_from(deleted).unwrap_or(0),
        };
        if info.deleted == 0 {
            index.live.push(info);
        } else {
            index.trash.push(info);
        }
    }
    index.live.sort_by_cached_key(|p| key(p.name()));
    index.trash.sort_by_key(|p| std::cmp::Reverse(p.deleted));
    let mut stmt = conn.prepare("SELECT path FROM pattern_folders")?;
    index.folders = stmt
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<Result<_, _>>()?;
    let mut stmt = conn.prepare("SELECT name_key FROM pattern_favourites ORDER BY position")?;
    index.favourites = stmt
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<Result<_, _>>()?;
    let mut stmt = conn.prepare("SELECT name_key FROM pattern_recents ORDER BY position")?;
    index.recents = stmt
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<Result<_, _>>()?;
    Ok(index)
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

pub(super) fn live_id(tx: &Transaction, name: &str) -> Result<Option<i64>, LibraryError> {
    match tx.query_row(
        "SELECT id FROM patterns WHERE name_key = ?1 AND deleted = 0",
        params![key(name)],
        |r| r.get(0),
    ) {
        Ok(id) => Ok(Some(id)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(other) => Err(other.into()),
    }
}

/// `name`, or `name_2`, `name_3`... the first that no live pattern has and
/// that is not built in, shortened to stay within 31 characters.
pub(super) fn free_name(tx: &Transaction, name: &str) -> Result<String, LibraryError> {
    if live_id(tx, name)?.is_none() && !is_built_in(name) {
        return Ok(name.to_owned());
    }
    for n in 2..1000 {
        let tail = format!("_{n}");
        let head: String = name.chars().take(MAX_NAME - tail.len()).collect();
        let candidate = format!("{head}{tail}");
        if live_id(tx, &candidate)?.is_none() && !is_built_in(&candidate) {
            return Ok(candidate);
        }
    }
    Err(LibraryError::NameTaken(name.to_owned()))
}

pub(super) fn add_folder(tx: &Transaction, path: &str) -> Result<(), LibraryError> {
    for above in folder::with_ancestors(path) {
        tx.execute(
            "INSERT OR IGNORE INTO pattern_folders (path) VALUES (?1)",
            params![above],
        )?;
    }
    Ok(())
}

pub(super) fn write(tx: &Transaction, id: i64, def: &PatternDef) -> Result<(), LibraryError> {
    let changed = tx.execute(
        "UPDATE patterns SET name_key = ?2, metric = ?3, definition = ?4 WHERE id = ?1",
        params![id, key(&def.name), def.metric, def.to_pat()],
    )?;
    if changed == 0 {
        return Err(LibraryError::NotFound);
    }
    Ok(())
}

pub(super) fn trash(tx: &Transaction, p: &PatternInfo, now: u64) -> Result<(), LibraryError> {
    tx.execute(
        "UPDATE patterns SET deleted = ?2 WHERE id = ?1",
        params![p.id, now.max(1) as i64],
    )?;
    for table in ["pattern_favourites", "pattern_recents"] {
        tx.execute(
            &format!("DELETE FROM {table} WHERE name_key = ?1"),
            params![key(p.name())],
        )?;
    }
    Ok(())
}

impl Library {
    /// The live patterns, by name.
    pub fn patterns(&self) -> &[PatternInfo] {
        &self.index.patterns.live
    }

    /// The patterns in the Trash, most recently deleted first.
    pub fn pattern_trash(&self) -> &[PatternInfo] {
        &self.index.patterns.trash
    }

    pub fn pattern_folders(&self) -> Vec<String> {
        let mut all = self.index.patterns.folders.clone();
        for p in &self.index.patterns.live {
            if !p.folder.is_empty() && !all.iter().any(|f| folder::same(f, &p.folder)) {
                all.push(p.folder.clone());
            }
        }
        all.sort_by_cached_key(|f| f.to_lowercase());
        all
    }

    /// The live patterns directly in `path` (`""` for My patterns).
    pub fn patterns_in(&self, path: &str) -> Vec<PatternInfo> {
        self.patterns()
            .iter()
            .filter(|p| folder::same(&p.folder, path))
            .cloned()
            .collect()
    }

    /// A pattern, live or in the Trash.
    pub fn pattern(&self, id: i64) -> Option<PatternInfo> {
        let p = &self.index.patterns;
        p.live.iter().chain(&p.trash).find(|p| p.id == id).cloned()
    }

    /// The definition of the live pattern called `name` (any case).
    pub fn find_pattern(&self, name: &str) -> Option<PatternDef> {
        let wanted = key(name);
        self.patterns()
            .iter()
            .find(|p| key(p.name()) == wanted)
            .map(|p| p.definition.clone())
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
        self.pattern_favourites().contains(&key(name))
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
        folder::check_path(folder, folder::MAX_LIBRARY_DEPTH)?;
        self.edit(false, |tx, index| {
            let mut report = PatternImport::default();
            for def in patterns {
                let name = def.name.trim();
                // A built-in name is taken for good: kept under a new name
                // when asked to.
                let renamed;
                let name = if is_built_in(name) && if_taken == NameTaken::KeepBoth {
                    renamed = free_name(tx, name)?;
                    renamed.as_str()
                } else {
                    name
                };
                if let Err(why) = check_pattern_name(name) {
                    report.skipped.push((name.to_owned(), why.to_string()));
                    continue;
                }
                let name = match (live_id(tx, name)?, if_taken) {
                    (None, _) => name.to_owned(),
                    (Some(_), NameTaken::Cancel) => {
                        let why = "the library has a pattern of this name".to_owned();
                        report.skipped.push((name.to_owned(), why));
                        continue;
                    }
                    (Some(_), NameTaken::KeepBoth) => free_name(tx, name)?,
                    (Some(old), NameTaken::Replace) => {
                        if let Some(old) = index.patterns.live.iter().find(|p| p.id == old) {
                            trash(tx, old, now)?;
                        } else {
                            // Added earlier in this same import.
                            tx.execute(
                                "UPDATE patterns SET deleted = ?2 WHERE id = ?1",
                                params![old, now.max(1) as i64],
                            )?;
                        }
                        name.to_owned()
                    }
                };
                let def = PatternDef {
                    name: name.clone(),
                    metric,
                    ..def.clone()
                };
                tx.execute(
                    "INSERT INTO patterns (name_key, folder, metric, definition) \
                     VALUES (?1, ?2, ?3, ?4)",
                    params![key(&name), folder, metric, def.to_pat()],
                )?;
                report.added.push(name);
            }
            add_folder(tx, folder)?;
            Ok(report)
        })
    }
}
