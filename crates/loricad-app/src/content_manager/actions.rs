//! What clicks in the window ask for, and carrying them out on the library.

use loricad_content::blocks_payload::folder;
use loricad_content::blocks_payload::BlockUuid;
use loricad_content::library::{
    CaptureRequest, DimStyles, FolderLayer, Library, LibraryError, MLeaderStyles, NameTaken,
    TableStyles, TextStyles,
};
use loricad_core::{BlockId, Document};

use super::patterns::PatternPlace;
use super::picks::{added_text, moved_text, restored_text, trashed_text, Picks};
use super::shelf::ShelfPlace;
use super::{Editing, Env, Place, Request, Selected, Window};
use crate::content_library::now;
use rust_i18n::t;

/// How a block of the drawing is added when the library has its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Taken {
    Cancel,
    KeepBoth,
    Replace,
}

#[derive(Clone, Debug)]
pub enum Action {
    Go(Place),
    Back,
    Forward,
    Up,
    Select(Selected),
    /// Choose several: the one the details show, and all of them.
    Pick(Selected, Picks<Selected>),
    Insert(BlockUuid),
    /// Insert a block of the open drawing, by name (INSERT).
    InsertDrawing(String),
    /// Write a block to a file of its own (the app asks where).
    Export(crate::block_export::Exported),
    /// Run LIBADD in the command line.
    AddObjects,
    ImportFile,
    ImportFolder,
    RunImport,
    CancelImport,
    AddFromDrawing(String, Taken),
    /// Add several blocks of the drawing, by name.
    AddAllFromDrawing(Vec<String>),
    DropOffer,
    Edit(Option<Editing>),
    RenameBlock(BlockUuid, String),
    /// Rename a block of the drawing, which the app does.
    RenameDrawingBlock(BlockId, String),
    /// Put blocks of the drawing in another unit, which the app does.
    SetDrawingBlockUnits(Vec<BlockId>, loricad_core::InsertUnits),
    SetDescription(BlockUuid, String),
    SetTags(BlockUuid, Vec<String>),
    /// Put blocks of the library in another unit.
    SetUnits(Vec<BlockUuid>, loricad_core::InsertUnits),
    Move(Vec<BlockUuid>, String),
    Favourite(Vec<BlockUuid>, bool),
    Delete(Vec<BlockUuid>),
    NewFolder(String),
    RenameFolder(String, String),
    DeleteFolder(String),
    /// Show a folder with the field for its layer ready to type in.
    EditFolderLayer(String),
    /// Set a folder's layer, or leave it to the folders above it.
    SetFolderLayer(String, Option<FolderLayer>),
    /// Set a folder's layer to a new one, which the app adds to the drawing.
    NewFolderLayer(String, String),
    /// Show the Layers panel.
    ShowLayers,
    Restore(Vec<u64>),
    EmptyTrash,
    /// Something done to a hatch pattern.
    Pattern(super::patterns::PatternAction),
    /// Something done to a linetype.
    Linetype(super::shelf::ShelfAction),
    /// Something done to a text style.
    TextStyle(super::shelf::ShelfAction),
    /// Something done to a dimension style.
    DimStyle(super::shelf::ShelfAction),
    /// Something done to a multileader style.
    MLeaderStyle(super::shelf::ShelfAction),
    /// Something done to a table style.
    TableStyle(super::shelf::ShelfAction),
}

impl Window {
    /// Carries out `actions` in order and returns what the app has to start.
    pub(super) fn apply(&mut self, actions: Vec<Action>, env: &Env) -> Vec<Request> {
        let mut requests = Vec::new();
        for action in actions {
            match action {
                Action::Go(place) => self.go(place),
                Action::Back => {
                    if let Some(previous) = self.back.pop() {
                        let here = std::mem::replace(&mut self.place, previous);
                        self.forward.push(here);
                        self.choose(Selected::Nothing, Picks::default());
                    }
                }
                Action::Forward => {
                    if let Some(next) = self.forward.pop() {
                        let here = std::mem::replace(&mut self.place, next);
                        self.back.push(here);
                        self.choose(Selected::Nothing, Picks::default());
                    }
                }
                Action::Up => match &self.place {
                    Place::Mine(path) => {
                        let up = folder::parent(path).to_owned();
                        self.go(Place::Mine(up));
                    }
                    Place::Patterns(PatternPlace::Mine(path)) => {
                        let up = folder::parent(path).to_owned();
                        self.go(Place::Patterns(PatternPlace::Mine(up)));
                    }
                    other => {
                        if let Some(ShelfPlace::Mine(path)) = other.shelf() {
                            let up = ShelfPlace::Mine(folder::parent(path).to_owned());
                            if let Some(up) = other.with_shelf(up) {
                                self.go(up);
                            }
                        }
                    }
                },
                Action::Pattern(action) => requests.extend(self.pattern_action(action, env)),
                Action::Linetype(action) => {
                    requests.extend(self.shelf_action::<super::Linetypes>(action, env))
                }
                Action::TextStyle(action) => {
                    requests.extend(self.shelf_action::<TextStyles>(action, env))
                }
                Action::DimStyle(action) => {
                    requests.extend(self.shelf_action::<DimStyles>(action, env))
                }
                Action::MLeaderStyle(action) => {
                    requests.extend(self.shelf_action::<MLeaderStyles>(action, env))
                }
                Action::TableStyle(action) => {
                    requests.extend(self.shelf_action::<TableStyles>(action, env))
                }
                Action::Select(selected) => self.choose(selected, Picks::default()),
                Action::Pick(selected, picks) => self.choose(selected, picks),
                Action::Insert(id) => requests.push(Request::Insert(id)),
                Action::InsertDrawing(name) => requests.push(Request::InsertDrawingBlock(name)),
                Action::AddObjects => requests.push(Request::AddObjects),
                Action::Export(which) => requests.push(Request::Export(which)),
                Action::ImportFile => requests.push(Request::PickImport { folder: false }),
                Action::ImportFolder => requests.push(Request::PickImport { folder: true }),
                Action::RenameDrawingBlock(id, name) => {
                    requests.push(Request::RenameDrawingBlock(id, name))
                }
                Action::SetDrawingBlockUnits(ids, unit) => {
                    requests.push(Request::SetDrawingBlockUnits(ids, unit))
                }
                Action::RunImport => self.run_import(env),
                Action::CancelImport => self.import = None,
                Action::DropOffer => {
                    if !self.taken.is_empty() {
                        self.taken.remove(0);
                    }
                }
                Action::Edit(editing) => self.editing = editing,
                Action::EditFolderLayer(path) => {
                    self.go(Place::Mine(path));
                    self.search.clear();
                    self.filter = super::filter::Filter::default();
                    self.folder_layer.ask_focus();
                }
                Action::NewFolderLayer(path, name) => {
                    let set = Action::SetFolderLayer(path, Some(FolderLayer::plain(&name)));
                    if self.change_library(set, env) {
                        requests.push(Request::AddLayer(name));
                    }
                }
                Action::ShowLayers => requests.push(Request::ShowLayers),
                other => {
                    self.change_library(other, env);
                }
            }
        }
        requests
    }

    /// Makes `selected` the item the details show, with `picks` the others
    /// chosen. A block's name field belongs to the block it was opened on.
    pub(super) fn choose(&mut self, selected: Selected, picks: Picks<Selected>) {
        let renaming = matches!(
            self.editing,
            Some(Editing::RenameBlock { .. } | Editing::RenameDrawingBlock { .. })
        );
        if renaming && (selected != self.selected || picks.many()) {
            self.editing = None;
        }
        self.selected = selected;
        self.picks = picks;
    }

    /// The actions that change what the library holds. A failure is said in
    /// the status line and leaves the library as it was. Returns whether it
    /// was done.
    fn change_library(&mut self, action: Action, env: &Env) -> bool {
        let result = env.library.with(|lib| self.run(lib, action, env));
        let done = matches!(result, Ok(Ok(_)));
        self.status = match result {
            Ok(Ok(said)) => said,
            Ok(Err(error)) | Err(error) => crate::content_library::error_text(&error),
        };
        done
    }

    fn run(
        &mut self,
        lib: &mut Library,
        action: Action,
        env: &Env,
    ) -> Result<String, LibraryError> {
        // Any other change drops the questions about taken names.
        match &action {
            Action::AddFromDrawing(name, _) => self.taken.retain(|n| n != name),
            _ => self.taken.clear(),
        }
        Ok(match action {
            Action::RenameBlock(id, name) => {
                lib.rename_block(id, &name)?;
                self.editing = None;
                t!("Renamed to \"%{name}\".", name = name.trim()).into_owned()
            }
            Action::SetDescription(id, text) => {
                lib.set_description(id, &text)?;
                t!("Description saved.").into_owned()
            }
            Action::SetTags(id, tags) => {
                lib.set_tags(id, tags)?;
                t!("Tags saved.").into_owned()
            }
            Action::SetUnits(ids, unit) => {
                lib.set_units(&ids, unit)?;
                let first = ids.first().and_then(|id| lib.block(*id));
                let name = first.as_ref().map_or("", |b| b.name.as_str());
                super::unit_menu::library_text(ids.len(), name, unit)
            }
            Action::Move(ids, to) => {
                lib.move_blocks(&ids, &to)?;
                if ids.len() > 1 {
                    self.choose(Selected::Nothing, Picks::default());
                }
                let one = t!("Moved to My blocks.").into_owned();
                moved_text(ids.len(), &to, &t!("My blocks"), one)
            }
            Action::Favourite(ids, on) => {
                lib.set_favourites(&ids, on)?;
                String::new()
            }
            Action::Delete(ids) => {
                let first = ids.first().and_then(|id| lib.block(*id));
                lib.delete_blocks(&ids, now())?;
                self.choose(Selected::Nothing, Picks::default());
                trashed_text(ids.len(), first.as_ref().map_or("", |b| b.name.as_str()))
            }
            Action::NewFolder(path) => {
                lib.create_folder(&path)?;
                self.editing = None;
                t!("Folder %{path} made.", path = path).into_owned()
            }
            Action::RenameFolder(from, to) => {
                lib.rename_folder(&from, &to)?;
                self.editing = None;
                if let Place::Mine(here) = &self.place {
                    if let Some(moved) = folder::reroot(here, &from, &to) {
                        self.place = Place::Mine(moved);
                    }
                }
                if let Selected::Folder(chosen) = &self.selected {
                    if let Some(moved) = folder::reroot(chosen, &from, &to) {
                        self.selected = Selected::Folder(moved);
                    }
                }
                t!("Folder renamed to %{path}.", path = to).into_owned()
            }
            Action::DeleteFolder(path) => {
                lib.delete_folder(&path, now())?;
                if let Place::Mine(here) = &self.place {
                    if folder::is_within(here, &path) {
                        self.place = Place::Mine(folder::parent(&path).to_owned());
                    }
                }
                self.selected = Selected::Nothing;
                t!("Folder %{path} moved to the Trash.", path = path).into_owned()
            }
            Action::SetFolderLayer(path, layer) => {
                lib.set_folder_layer(&path, layer.as_ref())?;
                let said = match layer {
                    Some(layer) => t!(
                        "The blocks of %{folder} go on layer %{name}.",
                        folder = path,
                        name = layer.name
                    ),
                    None => t!(
                        "The folder %{folder} has no layer of its own.",
                        folder = path
                    ),
                };
                said.into_owned()
            }
            Action::Restore(ids) => {
                let done = lib.restore_all(&ids, NameTaken::KeepBoth, now())?;
                let one = match done.as_slice() {
                    [one] => Selected::Block(one.id),
                    _ => Selected::Nothing,
                };
                self.choose(one, Picks::default());
                restored_text(done.len(), done.first().map_or("", |d| d.name.as_str()))
            }
            Action::EmptyTrash => {
                let n = lib.empty_trash()?;
                self.selected = Selected::Nothing;
                if n == 1 {
                    t!("%{count} item removed for good.", count = n).into_owned()
                } else {
                    t!("%{count} items removed for good.", count = n).into_owned()
                }
            }
            Action::AddFromDrawing(name, how) => {
                let source = env.document.extract(&[]);
                let added = self.add_from_drawing(lib, (env, &source), &name, how)?;
                added.unwrap_or_default()
            }
            Action::AddAllFromDrawing(names) => {
                let source = env.document.extract(&[]);
                let (mut done, mut left) = (Vec::new(), Vec::new());
                for name in &names {
                    match self.add_from_drawing(lib, (env, &source), name, Taken::Cancel) {
                        Ok(added) => done.extend(added),
                        Err(error) => {
                            let why = crate::content_library::error_text(&error);
                            left.push(format!("{name}: {why}"));
                        }
                    }
                }
                added_text(done, left)
            }
            _ => String::new(),
        })
    }

    /// Adds block `name` of the drawing, of which `source` is a copy to take
    /// it from. Returns what to say, or `None` when the name is taken and the
    /// user is asked first.
    fn add_from_drawing(
        &mut self,
        lib: &mut Library,
        (env, source): (&Env, &Document),
        name: &str,
        how: Taken,
    ) -> Result<Option<String>, LibraryError> {
        let Some(block) = env.document.block_named(name) else {
            return Err(LibraryError::NotFound);
        };
        let request = CaptureRequest {
            if_name_taken: match how {
                Taken::Cancel => NameTaken::Cancel,
                Taken::KeepBoth => NameTaken::KeepBoth,
                Taken::Replace => NameTaken::Replace,
            },
            ..CaptureRequest::default()
        };
        match lib.capture(source, block.id, &request, now()) {
            Ok(done) => {
                let said = t!("\"%{name}\" added to the library.", name = done.name);
                Ok(Some(said.into_owned()))
            }
            Err(LibraryError::NameTaken(_)) => {
                self.taken.push(name.to_owned());
                Ok(None)
            }
            Err(other) => Err(other),
        }
    }
}
