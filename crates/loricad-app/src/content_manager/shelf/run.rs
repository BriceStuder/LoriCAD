//! What clicks on a kind's definitions ask for, and carrying it out on the
//! library.

use loricad_content::blocks_payload::folder;
use loricad_content::library::{Library, LibraryError};

use super::super::picks::{moved_text, restored_text, trashed_text, Picks};
use super::super::{Env, Request, Window};
use super::{fill, Chosen, ShelfEditing, ShelfKind, ShelfPlace};
use crate::content_library::now;
use loricad_ui::i18n::tr;
use rust_i18n::t;

#[derive(Clone, Debug)]
pub enum ShelfAction {
    Choose(Option<Chosen>),
    /// Choose several: the one the details show, and all of them.
    Pick(Option<Chosen>, Picks<Chosen>),
    /// Do with the definition of this name what a double-click does; the
    /// flag says the user agreed to replace the drawing's own.
    Use(String, bool),
    /// Forget the question about replacing the drawing's own.
    DropOffer,
    /// A double-click on one of the drawing's: it is there already.
    InDrawing(String),
    /// Add the drawing's definition of this name to the top of My ...; with
    /// what to do if the name is taken, once the user has said.
    AddFromDrawing(String, Option<super::super::import::ImportTaken>),
    /// Add several of the drawing's definitions, by name.
    AddAllFromDrawing(Vec<String>),
    /// Leave out the first definition waiting to be added.
    DropWaiting,
    Edit(Option<ShelfEditing>),
    Rename(i64, String),
    Describe(i64, String),
    SetMetric(i64, bool),
    /// Make definitions, built-in or not, favourites or not, by name.
    Favourite(Vec<String>, bool),
    Move(Vec<i64>, String),
    Delete(Vec<i64>),
    Restore(Vec<i64>),
    EmptyTrash,
    NewFolder(String),
    RenameFolder(String, String),
    DeleteFolder(String),
    /// Ask for a file to import.
    PickFile,
    /// Open the kind's own manager.
    OpenManager,
    RunImport,
    CancelImport,
}

impl Window {
    /// Carries out an action on kind `K`; returns what the app has to do.
    pub(in crate::content_manager) fn shelf_action<K: ShelfKind>(
        &mut self,
        action: ShelfAction,
        env: &Env,
    ) -> Option<Request> {
        let state = K::state(self);
        match action {
            ShelfAction::Choose(chosen) => state.pick(chosen, Picks::default()),
            ShelfAction::Pick(chosen, picks) => state.pick(chosen, picks),
            ShelfAction::Use(name, replace) => {
                state.offer = None;
                return Some(K::use_it(name, replace));
            }
            ShelfAction::DropOffer => state.offer = None,
            ShelfAction::InDrawing(name) => {
                self.status = t!("The drawing already has \"%{name}\".", name = name).into();
            }
            ShelfAction::AddFromDrawing(name, how) => {
                self.add_shelf_from_drawing::<K>(env, &[name], how)
            }
            ShelfAction::AddAllFromDrawing(names) => {
                self.add_shelf_from_drawing::<K>(env, &names, None)
            }
            ShelfAction::DropWaiting => {
                if !state.waiting.is_empty() {
                    state.waiting.remove(0);
                }
            }
            ShelfAction::Edit(editing) => state.editing = editing,
            ShelfAction::PickFile => return K::pick_file(),
            ShelfAction::OpenManager => return K::MANAGER.map(|(id, _)| Request::Run(id)),
            ShelfAction::RunImport => self.run_shelf_import::<K>(env),
            ShelfAction::CancelImport => state.import = None,
            other => {
                let result = env.library.with(|lib| self.change_shelf::<K>(lib, other));
                self.status = match result {
                    Ok(Ok(said)) => said,
                    Ok(Err(error)) | Err(error) => crate::content_library::error_text(&error),
                };
            }
        }
        None
    }

    fn change_shelf<K: ShelfKind>(
        &mut self,
        lib: &mut Library,
        action: ShelfAction,
    ) -> Result<String, LibraryError> {
        type D<K> = <K as ShelfKind>::Def;
        let here = K::unwrap(&self.place).cloned();
        let state = K::state(self);
        let said = match action {
            ShelfAction::Rename(id, name) => {
                lib.rename_shelved::<D<K>>(id, &name)?;
                state.editing = None;
                t!("Renamed to \"%{name}\".", name = name.trim()).into_owned()
            }
            ShelfAction::Describe(id, text) => {
                lib.describe_shelved::<D<K>>(id, &text)?;
                state.description = None;
                t!("Description saved.").into_owned()
            }
            ShelfAction::SetMetric(id, metric) => {
                lib.set_shelved_metric::<D<K>>(id, metric)?;
                String::new()
            }
            ShelfAction::Favourite(names, on) => {
                lib.set_shelved_favourites::<D<K>>(&names, on)?;
                String::new()
            }
            ShelfAction::Move(ids, to) => {
                lib.move_all_shelved::<D<K>>(&ids, &to)?;
                if ids.len() > 1 {
                    state.pick(None, Picks::default());
                }
                let one = fill(K::WORDS.moved_to_mine, &[]);
                moved_text(ids.len(), &to, &tr(K::WORDS.mine), one)
            }
            ShelfAction::Delete(ids) => {
                let first = ids.first().and_then(|id| lib.shelved::<D<K>>(*id));
                lib.delete_all_shelved::<D<K>>(&ids, now())?;
                state.pick(None, Picks::default());
                trashed_text(ids.len(), first.as_ref().map_or("", |p| p.name()))
            }
            ShelfAction::Restore(ids) => {
                let names = lib.restore_all_shelved::<D<K>>(&ids)?;
                let one = match ids.as_slice() {
                    [id] => Some(Chosen::Library(*id)),
                    _ => None,
                };
                state.pick(one, Picks::default());
                restored_text(names.len(), names.first().map_or("", String::as_str))
            }
            ShelfAction::EmptyTrash => {
                let n = lib.empty_shelved_trash::<D<K>>()?;
                state.chosen = None;
                t!("%{count} removed for good.", count = n).into_owned()
            }
            ShelfAction::NewFolder(path) => {
                lib.create_shelved_folder::<D<K>>(&path)?;
                state.editing = None;
                t!("Folder %{path} made.", path = path).into_owned()
            }
            ShelfAction::RenameFolder(from, to) => {
                lib.rename_shelved_folder::<D<K>>(&from, &to)?;
                state.editing = None;
                if let Some(ShelfPlace::Mine(here)) = &here {
                    if let Some(moved) = folder::reroot(here, &from, &to) {
                        self.place = K::wrap(ShelfPlace::Mine(moved));
                    }
                }
                t!("Folder renamed to %{path}.", path = to).into_owned()
            }
            ShelfAction::DeleteFolder(path) => {
                lib.delete_shelved_folder::<D<K>>(&path, now())?;
                state.chosen = None;
                if let Some(ShelfPlace::Mine(here)) = &here {
                    if folder::is_within(here, &path) {
                        let up = folder::parent(&path).to_owned();
                        self.place = K::wrap(ShelfPlace::Mine(up));
                    }
                }
                t!("Folder %{path} moved to the Trash.", path = path).into_owned()
            }
            _ => String::new(),
        };
        Ok(said)
    }
}
