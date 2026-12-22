//! The unit of the blocks chosen, of the drawing or the library, in their details, with a pencil
//! beside it that opens the list of units: choosing one puts the blocks in
//! that unit, as the same list in their right-click menu does. And the unit
//! an import puts the blocks in.

use eframe::egui;
use loricad_content::blocks_payload::BlockUuid;
use loricad_core::{BlockId, InsertUnits};
use loricad_ui::{icons, Theme};

use super::actions::Action;
use super::chrome::icon_button;
use super::picks::library_ids;
use super::snapshot::Snapshot;
use super::Selected;
use crate::block_rename::UnitChange;
use loricad_ui::{i18n::tr, key};
use rust_i18n::t;

/// What the unit shows as, beside a block's name.
pub(super) fn unit_text(unit: InsertUnits) -> String {
    if unit == InsertUnits::UNITLESS {
        t!("unitless").into_owned()
    } else {
        tr(unit.label()).into_owned()
    }
}

/// The unit all of `units` are; `None` when they differ.
fn common_unit(mut units: impl Iterator<Item = InsertUnits>) -> Option<InsertUnits> {
    let first = units.next()?;
    units.all(|u| u == first).then_some(first)
}

/// Not on any click: the list scrolls, and a click on its bar must not close it.
const CLOSE: egui::PopupCloseBehavior = egui::PopupCloseBehavior::CloseOnClickOutside;

/// The list of units, with `unit` lit. Returns the one clicked.
fn unit_list(ui: &mut egui::Ui, unit: Option<InsertUnits>) -> Option<InsertUnits> {
    let mut chosen = None;
    ui.set_min_width(170.0);
    egui::ScrollArea::vertical()
        .max_height(260.0)
        .show(ui, |ui| {
            for choice in InsertUnits::all() {
                let lit = unit == Some(choice);
                if ui.selectable_label(lit, unit_text(choice)).clicked() {
                    chosen = Some(choice);
                    ui.close();
                }
            }
        });
    chosen
}

/// "Change unit" in a right-click menu, opening the list of units.
fn unit_submenu(ui: &mut egui::Ui, unit: Option<InsertUnits>) -> Option<InsertUnits> {
    let config = egui::containers::menu::MenuConfig::new().close_behavior(CLOSE);
    let (_, list) = egui::containers::menu::SubMenuButton::new(t!("Change unit"))
        .config(config)
        .ui(ui, |ui| unit_list(ui, unit));
    list.and_then(|list| list.inner)
}

/// The unit (`None` when the blocks have several), then its pencil and list.
/// Returns the unit chosen this frame, and whether the list is open (keys
/// then belong to it: Escape closes it).
pub(super) fn unit_with_pencil(
    ui: &mut egui::Ui,
    theme: &Theme,
    unit: Option<InsertUnits>,
) -> (Option<InsertUnits>, bool) {
    ui.weak(unit.map_or_else(|| t!("Varies").into_owned(), unit_text));
    let tip = key!("Change the block's unit");
    let pencil = icon_button(ui, theme, icons::CONTENT_RENAME, false, true, tip);
    let popup = egui::Popup::from_toggle_button_response(&pencil)
        .id(egui::Id::unique("content_manager_unit_menu"))
        .close_behavior(CLOSE);
    let id = popup.get_id();
    let chosen = popup.show(|ui| unit_list(ui, unit));
    let chosen = chosen.and_then(|list| list.inner);
    (chosen, egui::Popup::is_id_open(ui.ctx(), id))
}

/// The blocks a unit is chosen for, all of the drawing or all of the library.
pub(super) enum Blocks {
    Drawing(Vec<BlockId>),
    Library(Vec<BlockUuid>),
}

impl Blocks {
    /// The blocks among `chosen` and the unit they share; `None` when there
    /// are none (what is chosen is in the Trash).
    pub(super) fn among(
        snap: &Snapshot,
        chosen: &[Selected],
    ) -> Option<(Self, Option<InsertUnits>)> {
        let drawn = snap.drawing_blocks(chosen);
        if !drawn.is_empty() {
            let ids = drawn.iter().map(|b| b.id).collect();
            let unit = common_unit(drawn.iter().map(|b| b.unit));
            return Some((Self::Drawing(ids), unit));
        }
        let ids = library_ids(chosen);
        let kept = || snap.shown.iter().filter(|b| ids.contains(&b.id));
        let unit = common_unit(kept().map(|b| b.unit));
        let ids: Vec<BlockUuid> = kept().map(|b| b.id).collect();
        (!ids.is_empty()).then_some((Self::Library(ids), unit))
    }

    /// The action that puts them in `unit`.
    pub(super) fn put_in(self, unit: InsertUnits) -> Action {
        match self {
            Self::Drawing(ids) => Action::SetDrawingBlockUnits(ids, unit),
            Self::Library(ids) => Action::SetUnits(ids, unit),
        }
    }
}

/// "Change unit" in the right-click menu of the blocks `chosen`.
pub(super) fn change_unit_menu(
    ui: &mut egui::Ui,
    snap: &Snapshot,
    chosen: &[Selected],
    actions: &mut Vec<Action>,
) {
    let Some((blocks, unit)) = Blocks::among(snap, chosen) else {
        return;
    };
    if let Some(unit) = unit_submenu(ui, unit) {
        actions.push(blocks.put_in(unit));
        ui.close();
    }
}

/// What is said once `count` blocks of the library are in `unit`; `name` is
/// the one block's when there is only one.
pub(super) fn library_text(count: usize, name: &str, unit: InsertUnits) -> String {
    let unit = unit_text(unit);
    if count > 1 {
        t!(
            "Unit of %{count} blocks: %{unit}.",
            count = count,
            unit = unit
        )
        .into_owned()
    } else {
        t!("Unit of \"%{name}\": %{unit}.", name = name, unit = unit).into_owned()
    }
}

/// What is said of the drawing's blocks `changed`, now in `unit`.
fn changed_text(changed: &[String], unit: InsertUnits) -> String {
    let unit = unit_text(unit);
    match changed {
        [name] => t!(
            "Unit of \"%{name}\": %{unit}. The blocks already placed keep their size.",
            name = name,
            unit = unit
        ),
        _ => t!(
            "Unit of %{count} blocks: %{unit}. The blocks already placed keep their size.",
            count = changed.len(),
            unit = unit
        ),
    }
    .into_owned()
}

impl super::Window {
    /// Takes the app's answer to [`super::Request::SetDrawingBlockUnits`]:
    /// what it did, and the drawing's revisions before and after. No picture
    /// shows a unit, so the pictures are kept.
    pub fn drawing_units_changed(
        &mut self,
        result: Result<UnitChange, String>,
        unit: InsertUnits,
        revisions: (u64, u64),
    ) {
        let done = match result {
            Ok(done) if done.changed.is_empty() => return,
            Ok(done) => done,
            Err(why) => {
                self.status = tr(&why).into_owned();
                return;
            }
        };
        self.thumbs.drawing_unchanged(revisions);
        let mut said = vec![changed_text(&done.changed, unit)];
        match done.xrefs {
            0 => {}
            1 => said.push(t!("1 external reference left as it was.").into_owned()),
            n => {
                let text = t!("%{count} external references left as they were.", count = n);
                said.push(text.into_owned());
            }
        }
        if !done.refused.is_empty() {
            let names = done.refused.join(", ");
            said.push(t!("Could not be changed: %{blocks}.", blocks = names).into_owned());
        }
        self.status = said.join(" ");
    }
}

/// The unit the blocks are put in: the file's, or one chosen for a file
/// whose unit is missing or wrong.
pub(super) fn unit_choice(ui: &mut egui::Ui, draft: &mut super::import::ImportDraft) {
    let kept = match draft.file_unit() {
        Some(unit) => t!("As in the file (%{unit})", unit = unit_text(unit)),
        None => t!("As in the file (each block its own)"),
    };
    let shown = draft.unit.map_or_else(|| kept.to_string(), unit_text);
    egui::ComboBox::from_id_salt("cm_block_import_unit")
        .selected_text(shown)
        .height(260.0)
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut draft.unit, None, kept);
            for choice in InsertUnits::all() {
                ui.selectable_value(&mut draft.unit, Some(choice), unit_text(choice));
            }
        });
}
