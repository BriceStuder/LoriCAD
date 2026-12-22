//! The details of a folder of My blocks, the one clicked among the contents
//! or, while nothing is chosen, the one that is open: the layer its blocks go on (`loricad_content::library::FolderLayer`). It is
//! typed, or chosen from the drawing's layers. A name the drawing lacks is
//! made in it at once, white and continuous, and the button beside the field
//! shows the Layers panel, where its properties are changed; Update then
//! keeps them with the folder.

use eframe::egui;
use loricad_content::blocks_payload::folder;
use loricad_content::library::{layer_of, FolderLayer};
use loricad_core::{Document, Layer};
use loricad_ui::{icons, key, widgets, Theme};
use rust_i18n::t;

use super::actions::Action;
use super::chrome::icon_button;
use super::snapshot::{items_text, Snapshot};
use super::{Env, Place, Selected, Window};
use crate::blocks_palette::library_layer::named;

/// The widest the field and its buttons get.
const FIELD: f32 = 420.0;

/// Characters AutoCAD refuses in a layer name.
const REFUSED: &str = "<>/\\\":;?*|,=`";

/// The layer name being typed.
#[derive(Default)]
pub(super) struct Field {
    folder: String,
    text: String,
    /// The field has the keys, in the frame being drawn...
    pub(super) typing: bool,
    /// ...and had them in the last one.
    was_typing: bool,
    /// Give it the keys when it is next drawn.
    focus: bool,
}

impl Field {
    /// Starts a frame: the field has the keys only if it is drawn and says so.
    pub(super) fn next_frame(&mut self) {
        self.was_typing = std::mem::take(&mut self.typing);
    }

    pub(super) fn ask_focus(&mut self) {
        self.focus = true;
    }

    /// Shows `stored` for `path`, unless its name is being typed.
    fn follow(&mut self, path: &str, stored: &str) {
        if self.folder != path {
            self.folder = path.to_owned();
            self.text = stored.to_owned();
        } else if !self.was_typing && self.text != stored {
            self.text = stored.to_owned();
        }
    }
}

/// Why a typed name cannot be a new layer's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BadName {
    TooLong,
    /// It has one of the [`REFUSED`] characters.
    Signs,
}

impl BadName {
    fn text(self) -> String {
        match self {
            BadName::TooLong => t!("That layer name is too long.").into_owned(),
            BadName::Signs => t!(
                "A layer name cannot contain any of %{signs}",
                signs = REFUSED
            )
            .into_owned(),
        }
    }
}

fn check_name(name: &str) -> Result<(), BadName> {
    if name.len() > 255 {
        return Err(BadName::TooLong);
    }
    if name.chars().any(|c| c.is_control() || REFUSED.contains(c)) {
        return Err(BadName::Signs);
    }
    Ok(())
}

/// What naming `text` as the layer of folder `path` asks for: nothing when it
/// is `own` already, or why it cannot be done.
pub(super) fn named_layer(
    doc: &Document,
    path: &str,
    own: Option<&FolderLayer>,
    text: &str,
) -> Result<Option<Action>, BadName> {
    let (path, name) = (path.to_owned(), text.trim());
    if name.is_empty() {
        return Ok(own.map(|_| Action::SetFolderLayer(path, None)));
    }
    if own.is_some_and(|l| l.name.eq_ignore_ascii_case(name)) {
        return Ok(None);
    }
    check_name(name)?;
    Ok(Some(match named(doc, name) {
        Some(layer) => Action::SetFolderLayer(path, Some(FolderLayer::of(doc, layer))),
        None => Action::NewFolderLayer(path, name.to_owned()),
    }))
}

/// The drawing's layers a folder can be set to, by name: an external
/// reference's are its own.
fn offered(doc: &Document) -> Vec<&Layer> {
    let mut layers: Vec<&Layer> = doc
        .layers()
        .iter()
        .filter(|l| doc.xref_layer_owner(l.id).is_none())
        .collect();
    layers.sort_by_cached_key(|l| l.name.to_lowercase());
    layers
}

impl Window {
    /// The folder the details are of while no block is chosen: the one
    /// chosen among the contents, or else the one that is open.
    pub(super) fn folder_shown(&self, snap: &Snapshot) -> Option<String> {
        let Place::Mine(open) = &self.place else {
            return None;
        };
        if snap.searching || snap.problem.is_some() {
            return None;
        }
        let path = match &self.selected {
            Selected::Folder(path) if snap.subfolders.iter().any(|f| folder::same(f, path)) => path,
            _ => open,
        };
        (!path.is_empty()).then(|| path.clone())
    }

    pub(super) fn folder_details(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        env: &Env,
        path: &str,
        snap: &Snapshot,
        actions: &mut Vec<Action>,
    ) {
        let doc = env.document;
        let own = snap
            .folder_layers
            .iter()
            .find(|(p, _)| folder::same(p, path))
            .map(|(_, layer)| layer);
        let above = layer_of(&snap.folder_layers, folder::parent(path));
        let here = own
            .and_then(|l| named(doc, &l.name))
            .map(|l| FolderLayer::of(doc, l));
        let changed = match (own, &here) {
            (Some(own), Some(here)) => !own.same_as(here),
            _ => false,
        };
        self.folder_layer
            .follow(path, own.map_or("", |l| l.name.as_str()));

        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(folder::name(path))
                    .size(theme.font_size_heading)
                    .color(theme.colors.text),
            );
            ui.weak(match (&self.selected, snap.folder_items) {
                (Selected::Folder(_), Some(count)) => items_text(count),
                _ => snap.count_text(self),
            });
        });
        let mut asked = Ok(None);
        ui.horizontal(|ui| {
            ui.label(t!("Insertion layer")).on_hover_text(t!(
                "Used while Library layer is ticked in the Blocks palette"
            ));
            let size = egui::vec2(ui.available_width().min(FIELD), 24.0);
            ui.allocate_ui(size, |ui| {
                let field = widgets::field_row(ui, &mut self.folder_layer.text, |ui| {
                    // Right to left: the last one added is next to the field.
                    let tip = key!("Show the Layers panel");
                    if icon_button(ui, theme, icons::LAYER_PROPERTIES, false, true, tip).clicked() {
                        actions.push(Action::ShowLayers);
                    }
                    if changed {
                        let update = ui.button(t!("Update")).on_hover_text(t!(
                            "Keep the drawing's colour, linetype and lineweight with the folder"
                        ));
                        if update.clicked() {
                            let layer = here.clone();
                            actions.push(Action::SetFolderLayer(path.to_owned(), layer));
                        }
                    }
                    let none = match above {
                        Some((_, layer)) => t!("Inherited: %{name}", name = layer.name),
                        None => t!("None (current layer)"),
                    };
                    let (chosen, open) = layer_list(ui, theme, doc, &none, own);
                    self.unit_menu |= open;
                    if let Some(name) = chosen {
                        asked = named_layer(doc, path, own, &name);
                    }
                });
                if std::mem::take(&mut self.folder_layer.focus) {
                    field.request_focus();
                }
                self.folder_layer.typing = field.has_focus();
                if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    asked = named_layer(doc, path, own, &self.folder_layer.text);
                }
            });
        });
        match asked {
            Ok(action) => actions.extend(action),
            Err(problem) => self.status = problem.text(),
        }
        let note = match (own, above) {
            (Some(_), _) if here.is_none() => {
                t!("Not in this drawing: it is made when a block is inserted.")
            }
            (Some(_), _) if changed => t!("Its properties are not the same in this drawing."),
            (Some(_), _) => "".into(),
            (None, Some((from, layer))) => t!(
                "Set on the folder %{folder}: %{name}.",
                folder = from,
                name = layer.name
            ),
            (None, None) => t!("The blocks go on the current layer."),
        };
        ui.weak(note);
        ui.weak(t!(
            "Choose a block to see its details. Double-click a block to insert it."
        ));
    }
}

/// The arrow that opens the list of layers: `none` first, then the drawing's.
/// Returns the name chosen this frame (`""` for `none`), and whether the list
/// is open (Escape then closes it).
fn layer_list(
    ui: &mut egui::Ui,
    theme: &Theme,
    doc: &Document,
    none: &str,
    own: Option<&FolderLayer>,
) -> (Option<String>, bool) {
    let tip = key!("Layers of the drawing");
    let arrow = icon_button(ui, theme, icons::DROPDOWN_ARROW, false, true, tip);
    let mut chosen = None;
    // Not on any click: the list scrolls, and a click on its bar must not close it.
    let close = egui::PopupCloseBehavior::CloseOnClickOutside;
    let popup = egui::Popup::from_toggle_button_response(&arrow)
        .id(egui::Id::unique("content_manager_layer_menu"))
        .close_behavior(close);
    let id = popup.get_id();
    popup.show(|ui| {
        ui.set_min_width(170.0);
        egui::ScrollArea::vertical()
            .max_height(260.0)
            .show(ui, |ui| {
                if ui.selectable_label(own.is_none(), none).clicked() {
                    chosen = Some(String::new());
                    ui.close();
                }
                ui.separator();
                for layer in offered(doc) {
                    let on = own.is_some_and(|l| l.name.eq_ignore_ascii_case(&layer.name));
                    if ui.selectable_label(on, &layer.name).clicked() {
                        chosen = Some(layer.name.clone());
                        ui.close();
                    }
                }
            });
    });
    (chosen, egui::Popup::is_id_open(ui.ctx(), id))
}

#[cfg(test)]
#[path = "folder_layer_tests.rs"]
mod tests;
