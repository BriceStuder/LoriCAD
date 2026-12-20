//! Changing a kind of definition of the library (patterns, linetypes):
//! renaming, describing, the unit, favourites, Recent, folders and the
//! Trash. See `shelf.rs`; each kind's file gives these its own names.

use rusqlite::params;

use super::capture::NameTaken;
use super::error::LibraryError;
use super::shelf::{add, add_folder, free_name, key, trash, write, Added, Shelved, Stored};
use super::state::MAX_RECENTS;
use super::Library;
use crate::blocks_payload::folder;

impl Library {
    pub fn live<D: Stored>(&self) -> &[Shelved<D>] {
        &D::shelf(&self.index).live
    }

    /// The definitions in the Trash, most recently deleted first.
    pub fn trash_of<D: Stored>(&self) -> &[Shelved<D>] {
        &D::shelf(&self.index).trash
    }

    /// The favourites' names in lower case, built-in or not, in the order
    /// they were made favourites.
    pub fn favourites_of<D: Stored>(&self) -> &[String] {
        &D::shelf(&self.index).favourites
    }

    /// The names of the ones last used, in lower case, the last first.
    pub fn recents_of<D: Stored>(&self) -> &[String] {
        &D::shelf(&self.index).recents
    }

    pub fn is_favourite<D: Stored>(&self, name: &str) -> bool {
        self.favourites_of::<D>().contains(&key(name))
    }

    /// The folders made, and those live definitions are in, by name.
    pub fn folders_of<D: Stored>(&self) -> Vec<String> {
        let shelf = D::shelf(&self.index);
        let mut all = shelf.folders.clone();
        for p in &shelf.live {
            if !p.folder.is_empty() && !all.iter().any(|f| folder::same(f, &p.folder)) {
                all.push(p.folder.clone());
            }
        }
        all.sort_by_cached_key(|f| f.to_lowercase());
        all
    }

    /// The live definitions directly in `path` (`""` for the top).
    pub fn shelved_in<D: Stored>(&self, path: &str) -> Vec<Shelved<D>> {
        self.live::<D>()
            .iter()
            .filter(|p| folder::same(&p.folder, path))
            .cloned()
            .collect()
    }

    /// Adds `defs`, read from a file whose sizes are millimetres when
    /// `metric`, to `folder` (see `shelf::add`).
    pub fn add_shelved<D: Stored>(
        &mut self,
        defs: &[D],
        folder: &str,
        metric: bool,
        if_taken: NameTaken,
        now: u64,
    ) -> Result<Added, LibraryError> {
        folder::check_path(folder, folder::MAX_LIBRARY_DEPTH)?;
        self.edit(false, |tx, _| add(tx, defs, folder, metric, if_taken, now))
    }

    /// A definition, live or in the Trash.
    pub fn shelved<D: Stored>(&self, id: i64) -> Option<Shelved<D>> {
        let shelf = D::shelf(&self.index);
        shelf
            .live
            .iter()
            .chain(&shelf.trash)
            .find(|p| p.id == id)
            .cloned()
    }

    /// The live definition called `name` (any case).
    pub fn find_live<D: Stored>(&self, name: &str) -> Option<D> {
        let wanted = key(name);
        self.live::<D>()
            .iter()
            .find(|p| key(p.definition.name()) == wanted)
            .map(|p| p.definition.clone())
    }

    /// Changes a live definition with `change`, keeping its id.
    fn change<D: Stored>(
        &mut self,
        id: i64,
        change: impl FnOnce(&mut D),
    ) -> Result<(), LibraryError> {
        let mut def = self
            .live::<D>()
            .iter()
            .find(|p| p.id == id)
            .ok_or(LibraryError::NotFound)?
            .definition
            .clone();
        change(&mut def);
        self.edit(false, |tx, _| write(tx, id, &def))
    }

    /// Renames a live definition; refused when another one has the name.
    pub fn rename_shelved<D: Stored>(&mut self, id: i64, name: &str) -> Result<(), LibraryError> {
        let name = name.trim().to_owned();
        D::check_name(&name)?;
        let old = self.shelved::<D>(id).ok_or(LibraryError::NotFound)?;
        if self
            .live::<D>()
            .iter()
            .any(|p| p.id != id && key(p.definition.name()) == key(&name))
        {
            return Err(LibraryError::NameTaken(name));
        }
        let renamed = name.clone();
        self.change::<D>(id, |def| def.set_name(renamed))?;
        self.edit(false, |tx, _| {
            for table in [D::KIND.favourites, D::KIND.recents] {
                tx.execute(
                    &format!("UPDATE {table} SET name_key = ?2 WHERE name_key = ?1"),
                    params![key(old.definition.name()), key(&name)],
                )?;
            }
            Ok(())
        })
    }

    pub fn describe_shelved<D: Stored>(&mut self, id: i64, text: &str) -> Result<(), LibraryError> {
        let text = text.trim().replace(['\r', '\n'], " ");
        self.change::<D>(id, |def| def.set_description(text))
    }

    /// Says whether the definition's sizes are millimetres (or inches).
    pub fn set_shelved_metric<D: Stored>(
        &mut self,
        id: i64,
        metric: bool,
    ) -> Result<(), LibraryError> {
        self.change::<D>(id, |def| def.set_metric(metric))
    }

    pub fn move_shelved<D: Stored>(&mut self, id: i64, to: &str) -> Result<(), LibraryError> {
        self.move_all_shelved::<D>(&[id], to)
    }

    /// Puts several definitions in folder `to`, all or (on an error) none.
    pub fn move_all_shelved<D: Stored>(
        &mut self,
        ids: &[i64],
        to: &str,
    ) -> Result<(), LibraryError> {
        folder::check_path(to, folder::MAX_LIBRARY_DEPTH)?;
        if ids.iter().any(|id| self.shelved::<D>(*id).is_none()) {
            return Err(LibraryError::NotFound);
        }
        let sql = format!("UPDATE {} SET folder = ?2 WHERE id = ?1", D::KIND.items);
        self.edit(false, |tx, _| {
            for id in ids {
                tx.execute(&sql, params![id, to])?;
            }
            add_folder::<D>(tx, to)
        })
    }

    /// Makes `name` (a built-in or a library one) a favourite or not.
    pub fn set_shelved_favourite<D: Stored>(
        &mut self,
        name: &str,
        on: bool,
    ) -> Result<(), LibraryError> {
        self.set_shelved_favourites::<D>(&[name.to_owned()], on)
    }

    /// Makes several names favourites, or not, all or (on an error) none.
    pub fn set_shelved_favourites<D: Stored>(
        &mut self,
        names: &[String],
        on: bool,
    ) -> Result<(), LibraryError> {
        let known = |n: &String| D::is_built_in(n) || self.find_live::<D>(n).is_some();
        if on && !names.iter().all(known) {
            return Err(LibraryError::NotFound);
        }
        let table = D::KIND.favourites;
        let sql = if on {
            format!("INSERT OR IGNORE INTO {table} (name_key) VALUES (?1)")
        } else {
            format!("DELETE FROM {table} WHERE name_key = ?1")
        };
        self.edit(false, |tx, _| {
            for name in names {
                tx.execute(&sql, params![key(name)])?;
            }
            Ok(())
        })
    }

    /// Notes that `name` (a built-in or a library one) was just used: it goes
    /// to the front of Recent. An unknown name changes nothing.
    pub fn touch_shelved<D: Stored>(&mut self, name: &str) -> Result<(), LibraryError> {
        let k = key(name);
        if !D::is_built_in(name) && self.find_live::<D>(name).is_none() {
            return Err(LibraryError::NotFound);
        }
        if D::shelf(&self.index).recents.first() == Some(&k) {
            return Ok(());
        }
        let table = D::KIND.recents;
        self.edit(false, |tx, index| {
            let mut list = vec![k.clone()];
            list.extend(D::shelf(index).recents.iter().filter(|r| **r != k).cloned());
            list.truncate(MAX_RECENTS);
            tx.execute(&format!("DELETE FROM {table}"), [])?;
            for (position, name) in list.iter().enumerate() {
                tx.execute(
                    &format!("INSERT INTO {table} (position, name_key) VALUES (?1, ?2)"),
                    params![position as i64, name],
                )?;
            }
            Ok(())
        })
    }

    /// Sends a live definition to the Trash.
    pub fn delete_shelved<D: Stored>(&mut self, id: i64, now: u64) -> Result<(), LibraryError> {
        self.delete_all_shelved::<D>(&[id], now)
    }

    /// Sends several live definitions to the Trash, all or (on an error)
    /// none.
    pub fn delete_all_shelved<D: Stored>(
        &mut self,
        ids: &[i64],
        now: u64,
    ) -> Result<(), LibraryError> {
        self.edit(false, |tx, index| {
            for id in ids {
                let mut live = D::shelf(index).live.iter();
                let p = live.find(|p| p.id == *id).ok_or(LibraryError::NotFound)?;
                trash::<D>(tx, p.id, p.definition.name(), now)?;
            }
            Ok(())
        })
    }

    /// Puts a definition of the Trash back in its folder, under a new name
    /// when a live one has taken its own. Returns the name it has.
    pub fn restore_shelved<D: Stored>(&mut self, id: i64) -> Result<String, LibraryError> {
        let names = self.restore_all_shelved::<D>(&[id])?;
        names.into_iter().next().ok_or(LibraryError::NotFound)
    }

    /// Puts several definitions of the Trash back, all or (on an error)
    /// none. Returns the names they have.
    pub fn restore_all_shelved<D: Stored>(
        &mut self,
        ids: &[i64],
    ) -> Result<Vec<String>, LibraryError> {
        let sql = format!("UPDATE {} SET deleted = 0 WHERE id = ?1", D::KIND.items);
        self.edit(false, |tx, index| {
            let mut names = Vec::with_capacity(ids.len());
            for id in ids {
                let mut gone = D::shelf(index).trash.iter();
                let p = gone.find(|p| p.id == *id).ok_or(LibraryError::NotFound)?;
                let name = free_name::<D>(tx, p.definition.name())?;
                let mut def = p.definition.clone();
                def.set_name(name.clone());
                write(tx, *id, &def)?;
                tx.execute(&sql, params![id])?;
                add_folder::<D>(tx, &p.folder)?;
                names.push(name);
            }
            Ok(names)
        })
    }

    /// Removes the definitions of the Trash for good; returns how many.
    pub fn empty_shelved_trash<D: Stored>(&mut self) -> Result<usize, LibraryError> {
        let sql = format!("DELETE FROM {} WHERE deleted > 0", D::KIND.items);
        self.edit(false, |tx, _| Ok(tx.execute(&sql, [])?))
    }

    pub fn create_shelved_folder<D: Stored>(&mut self, path: &str) -> Result<(), LibraryError> {
        if path.is_empty() {
            return Err(LibraryError::Folder(folder::FolderError::BadName(
                String::new(),
            )));
        }
        folder::check_path(path, folder::MAX_LIBRARY_DEPTH)?;
        self.edit(false, |tx, _| add_folder::<D>(tx, path))
    }

    /// Renames or moves a folder with what it holds.
    pub fn rename_shelved_folder<D: Stored>(
        &mut self,
        from: &str,
        to: &str,
    ) -> Result<(), LibraryError> {
        folder::check_path(to, folder::MAX_LIBRARY_DEPTH)?;
        let before = self.folders_of::<D>();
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
        let kind = D::KIND;
        self.edit(false, |tx, index| {
            let shelf = D::shelf(index);
            for p in shelf.live.iter().chain(&shelf.trash) {
                if let Some(path) = folder::reroot(&p.folder, from, to) {
                    tx.execute(
                        &format!("UPDATE {} SET folder = ?2 WHERE id = ?1", kind.items),
                        params![p.id, path],
                    )?;
                }
            }
            for made in &before {
                if let Some(path) = folder::reroot(made, from, to) {
                    tx.execute(
                        &format!("DELETE FROM {} WHERE path = ?1", kind.folders),
                        params![made],
                    )?;
                    add_folder::<D>(tx, &path)?;
                }
            }
            add_folder::<D>(tx, to)
        })
    }

    /// Sends the definitions of a folder, and of the folders inside it, to
    /// the Trash and removes the folders.
    pub fn delete_shelved_folder<D: Stored>(
        &mut self,
        path: &str,
        now: u64,
    ) -> Result<(), LibraryError> {
        let folders = self.folders_of::<D>();
        if path.is_empty() || !folders.iter().any(|f| folder::same(f, path)) {
            return Err(LibraryError::NotFound);
        }
        self.edit(false, |tx, index| {
            for p in &D::shelf(index).live {
                if folder::is_within(&p.folder, path) {
                    trash::<D>(tx, p.id, p.definition.name(), now)?;
                }
            }
            for made in folders.iter().filter(|f| folder::is_within(f, path)) {
                tx.execute(
                    &format!("DELETE FROM {} WHERE path = ?1", D::KIND.folders),
                    params![made],
                )?;
            }
            Ok(())
        })
    }
}
