//! Changing the library's hatch patterns: renaming, describing, the unit,
//! favourites, Recent, folders and the Trash. See `patterns.rs`.

use rusqlite::params;

use loricad_core::hatch::{is_built_in, PatternDef};

use super::error::LibraryError;
use super::patterns::{add_folder, check_pattern_name, free_name, key, trash, write};
use super::state::MAX_RECENTS;
use super::Library;
use crate::blocks_payload::folder;

impl Library {
    /// Changes a live pattern with `change`, keeping its id.
    fn change_pattern(
        &mut self,
        id: i64,
        change: impl FnOnce(&mut PatternDef),
    ) -> Result<(), LibraryError> {
        let mut def = self
            .patterns()
            .iter()
            .find(|p| p.id == id)
            .ok_or(LibraryError::NotFound)?
            .definition
            .clone();
        change(&mut def);
        self.edit(false, |tx, _| write(tx, id, &def))
    }

    /// Renames a live pattern; refused when another one has the name.
    pub fn rename_pattern(&mut self, id: i64, name: &str) -> Result<(), LibraryError> {
        let name = name.trim().to_owned();
        check_pattern_name(&name)?;
        let old = self.pattern(id).ok_or(LibraryError::NotFound)?;
        if self
            .patterns()
            .iter()
            .any(|p| p.id != id && key(p.name()) == key(&name))
        {
            return Err(LibraryError::NameTaken(name));
        }
        let renamed = name.clone();
        self.change_pattern(id, |def| def.name = renamed)?;
        self.edit(false, |tx, _| {
            for table in ["pattern_favourites", "pattern_recents"] {
                tx.execute(
                    &format!("UPDATE {table} SET name_key = ?2 WHERE name_key = ?1"),
                    params![key(old.name()), key(&name)],
                )?;
            }
            Ok(())
        })
    }

    pub fn set_pattern_description(&mut self, id: i64, text: &str) -> Result<(), LibraryError> {
        let text = text.trim().replace(['\r', '\n'], " ");
        self.change_pattern(id, |def| def.description = text)
    }

    /// Says whether the pattern's sizes are millimetres (or inches).
    pub fn set_pattern_metric(&mut self, id: i64, metric: bool) -> Result<(), LibraryError> {
        self.change_pattern(id, |def| def.metric = metric)
    }

    pub fn move_pattern(&mut self, id: i64, to: &str) -> Result<(), LibraryError> {
        folder::check_path(to, folder::MAX_LIBRARY_DEPTH)?;
        self.pattern(id).ok_or(LibraryError::NotFound)?;
        self.edit(false, |tx, _| {
            tx.execute(
                "UPDATE patterns SET folder = ?2 WHERE id = ?1",
                params![id, to],
            )?;
            add_folder(tx, to)
        })
    }

    /// Makes `name` (a built-in or a library pattern) a favourite or not.
    pub fn set_pattern_favourite(&mut self, name: &str, on: bool) -> Result<(), LibraryError> {
        let k = key(name);
        if on && !is_built_in(name) && self.find_pattern(name).is_none() {
            return Err(LibraryError::NotFound);
        }
        self.edit(false, |tx, _| {
            if on {
                tx.execute(
                    "INSERT OR IGNORE INTO pattern_favourites (name_key) VALUES (?1)",
                    params![k],
                )?;
            } else {
                tx.execute(
                    "DELETE FROM pattern_favourites WHERE name_key = ?1",
                    params![k],
                )?;
            }
            Ok(())
        })
    }

    /// Notes that `name` (a built-in or a library pattern) was just used to
    /// hatch: it goes to the front of Recent. An unknown name changes nothing.
    pub fn touch_recent_pattern(&mut self, name: &str) -> Result<(), LibraryError> {
        let k = key(name);
        if !is_built_in(name) && self.find_pattern(name).is_none() {
            return Err(LibraryError::NotFound);
        }
        if self.index.patterns.recents.first() == Some(&k) {
            return Ok(());
        }
        self.edit(false, |tx, index| {
            let mut list = vec![k.clone()];
            list.extend(index.patterns.recents.iter().filter(|r| **r != k).cloned());
            list.truncate(MAX_RECENTS);
            tx.execute("DELETE FROM pattern_recents", [])?;
            for (position, name) in list.iter().enumerate() {
                tx.execute(
                    "INSERT INTO pattern_recents (position, name_key) VALUES (?1, ?2)",
                    params![position as i64, name],
                )?;
            }
            Ok(())
        })
    }

    /// Sends a live pattern to the Trash.
    pub fn delete_pattern(&mut self, id: i64, now: u64) -> Result<(), LibraryError> {
        let p = self
            .patterns()
            .iter()
            .find(|p| p.id == id)
            .cloned()
            .ok_or(LibraryError::NotFound)?;
        self.edit(false, |tx, _| trash(tx, &p, now))
    }

    /// Puts a pattern of the Trash back in its folder, under a new name when
    /// a live pattern has taken its own. Returns the name it has.
    pub fn restore_pattern(&mut self, id: i64) -> Result<String, LibraryError> {
        let p = self
            .pattern_trash()
            .iter()
            .find(|p| p.id == id)
            .cloned()
            .ok_or(LibraryError::NotFound)?;
        self.edit(false, |tx, _| {
            let name = free_name(tx, p.name())?;
            let def = PatternDef {
                name: name.clone(),
                ..p.definition.clone()
            };
            write(tx, id, &def)?;
            tx.execute("UPDATE patterns SET deleted = 0 WHERE id = ?1", params![id])?;
            add_folder(tx, &p.folder)?;
            Ok(name)
        })
    }

    /// Removes the patterns of the Trash for good; returns how many.
    pub fn empty_pattern_trash(&mut self) -> Result<usize, LibraryError> {
        self.edit(false, |tx, _| {
            Ok(tx.execute("DELETE FROM patterns WHERE deleted > 0", [])?)
        })
    }

    pub fn create_pattern_folder(&mut self, path: &str) -> Result<(), LibraryError> {
        if path.is_empty() {
            return Err(LibraryError::Folder(folder::FolderError::BadName(
                String::new(),
            )));
        }
        folder::check_path(path, folder::MAX_LIBRARY_DEPTH)?;
        self.edit(false, |tx, _| add_folder(tx, path))
    }

    /// Renames or moves a pattern folder with what it holds.
    pub fn rename_pattern_folder(&mut self, from: &str, to: &str) -> Result<(), LibraryError> {
        folder::check_path(to, folder::MAX_LIBRARY_DEPTH)?;
        let before = self.pattern_folders();
        if from.is_empty() || !before.iter().any(|f| folder::same(f, from)) {
            return Err(LibraryError::NotFound);
        }
        if to.is_empty() || (folder::is_within(to, from) && !folder::same(to, from)) {
            return Err(LibraryError::Refused(
                "A folder cannot go inside itself.".into(),
            ));
        }
        if !folder::same(from, to) && before.iter().any(|f| folder::same(f, to)) {
            return Err(LibraryError::Refused(format!(
                "There is already a folder {to}."
            )));
        }
        self.edit(false, |tx, index| {
            let all = index.patterns.live.iter().chain(&index.patterns.trash);
            for p in all {
                if let Some(path) = folder::reroot(&p.folder, from, to) {
                    tx.execute(
                        "UPDATE patterns SET folder = ?2 WHERE id = ?1",
                        params![p.id, path],
                    )?;
                }
            }
            for made in &before {
                if let Some(path) = folder::reroot(made, from, to) {
                    tx.execute("DELETE FROM pattern_folders WHERE path = ?1", params![made])?;
                    add_folder(tx, &path)?;
                }
            }
            add_folder(tx, to)
        })
    }

    /// Sends the patterns of a folder, and of the folders inside it, to the
    /// Trash and removes the folders.
    pub fn delete_pattern_folder(&mut self, path: &str, now: u64) -> Result<(), LibraryError> {
        let folders = self.pattern_folders();
        if path.is_empty() || !folders.iter().any(|f| folder::same(f, path)) {
            return Err(LibraryError::NotFound);
        }
        self.edit(false, |tx, index| {
            for p in &index.patterns.live {
                if folder::is_within(&p.folder, path) {
                    trash(tx, p, now)?;
                }
            }
            for made in folders.iter().filter(|f| folder::is_within(f, path)) {
                tx.execute("DELETE FROM pattern_folders WHERE path = ?1", params![made])?;
            }
            Ok(())
        })
    }
}
