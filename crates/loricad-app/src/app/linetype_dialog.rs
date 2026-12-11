//! The Linetype Manager (LINETYPE): the drawing's linetypes with a picture and
//! description of each, Load from the stock library or a `.lin` file (see
//! `load`), Delete (never one in
//! use) and the global scale factor. It edits a draft of the table and
//! `LTSCALE`; OK commits them as one undo step, Cancel / Escape / X drop it.

use eframe::egui::{self, Align2, FontId, Sense};
use loricad_core::{LinetypeId, LinetypeTable};
use loricad_ui::{widgets, Theme};

use super::LoriCADApp;
use crate::linetype_ui;

mod load;

use load::LoadState;
use rust_i18n::t;

const WIDTH: f32 = 580.0;
const LOAD_WIDTH: f32 = 560.0;
const LIST_HEIGHT: f32 = 260.0;
const ROW_HEIGHT: f32 = 24.0;
/// Where the picture and the description start in a row.
const SAMPLE_AT: f32 = 190.0;
const DESCRIPTION_AT: f32 = SAMPLE_AT + linetype_ui::SAMPLE_WIDTH + 12.0;

/// The working copy the dialog edits.
pub(in crate::app) struct Draft {
    table: LinetypeTable,
    scale: f64,
    selected: Option<LinetypeId>,
    /// While Load is open: what it offers and what is ticked.
    load: Option<LoadState>,
}

#[derive(Clone, Copy)]
enum Choice {
    Ok,
    Cancel,
    Load,
    Delete(LinetypeId),
    LoadOk,
    LoadCancel,
    /// Offer a `.lin` file's definitions.
    LoadFile,
    /// Offer the stock library again.
    LoadStock,
    /// Offer the user's Content Manager library.
    LoadLibrary,
}

impl LoriCADApp {
    /// The window opened by `format.linetype`.
    pub(super) fn linetype_window(&mut self, ctx: &egui::Context) {
        if !self.state.command_dialogs.linetypes {
            self.linetype_draft = None;
            return;
        }
        let mut draft = self.linetype_draft.take().unwrap_or_else(|| {
            let document = &self.state.session().document();
            Draft {
                table: document.linetypes().clone(),
                scale: document.linetype_scale(),
                selected: None,
                load: None,
            }
        });
        let (mut open, mut choice) = (true, None);
        let loading = draft.load.is_some();
        let document = &self.state.session().document();
        widgets::dialog(
            ctx,
            &self.theme,
            &t!("Linetype Manager"),
            &mut open,
            WIDTH,
            |ui| {
                let theme = &self.theme;
                ui.add_enabled_ui(!loading, |ui| {
                widgets::group_box(ui, theme, &t!("Linetypes"), |ui| list(ui, theme, &mut draft));
                ui.add_space(6.0);
                widgets::group_box(ui, theme, &t!("Details"), |ui| {
                    ui.horizontal(|ui| {
                        widgets::field_label(ui, theme, &t!("Global scale factor:"));
                        widgets::number_field(ui, theme, &mut draft.scale, "", 0.05);
                    });
                });
                draft.scale = draft.scale.max(1e-6);
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if widgets::primary_button(ui, theme, &t!("OK")).clicked() {
                        choice = Some(Choice::Ok);
                    }
                    if widgets::secondary_button(ui, theme, &t!("Cancel")).clicked() {
                        choice = Some(Choice::Cancel);
                    }
                    if widgets::secondary_button(ui, theme, &t!("Load...")).clicked() {
                        choice = Some(Choice::Load);
                    }
                    let deletable = draft
                        .selected
                        .and_then(|id| draft.table.get(id))
                        .filter(|r| !r.id.is_special() && !document.linetype_in_use(r.id))
                        .map(|r| r.id);
                    let button = ui.add_enabled_ui(deletable.is_some(), |ui| {
                        widgets::secondary_button(ui, theme, &t!("Delete"))
                    });
                    if let Some(id) = deletable.filter(|_| button.inner.clicked()) {
                        choice = Some(Choice::Delete(id));
                    }
                    if deletable.is_none() && draft.selected.is_some() {
                        button.response.on_hover_text(
                            t!("A linetype that is in use, or one of the three built in, cannot be deleted"),
                        );
                    }
                });
            });
            },
        );
        if loading {
            choice = self.load_window(ctx, &mut draft).or(choice);
        } else if !open {
            choice = Some(Choice::Cancel);
        }
        match choice {
            Some(Choice::Ok) => {
                self.state.set_linetypes(draft.table, draft.scale);
                self.state.command_dialogs.linetypes = false;
            }
            Some(Choice::Cancel) => self.state.command_dialogs.linetypes = false,
            Some(Choice::Load | Choice::LoadStock) => {
                draft.load = Some(LoadState::stock(self.drawing_is_metric()));
                self.linetype_draft = Some(draft);
            }
            Some(Choice::LoadLibrary) => {
                let live = self.state.library_linetypes();
                draft.load = Some(LoadState::library(live, self.drawing_is_metric()));
                self.linetype_draft = Some(draft);
            }
            Some(Choice::Delete(id)) => {
                let _ = draft.table.remove(id);
                draft.selected = None;
                self.linetype_draft = Some(draft);
            }
            Some(Choice::LoadOk) => {
                if let Some(load) = draft.load.take() {
                    for name in load.recent() {
                        self.state.touch_recent_linetype(&name);
                    }
                    self.state.message = load.apply(&mut draft);
                }
                self.linetype_draft = Some(draft);
            }
            Some(Choice::LoadFile) => {
                load::choose_lin_file(&mut self.state, &mut draft);
                self.linetype_draft = Some(draft);
            }
            Some(Choice::LoadCancel) => {
                draft.load = None;
                self.linetype_draft = Some(draft);
            }
            None => self.linetype_draft = Some(draft),
        }
    }
}

/// The list of linetypes: name, picture and description, one selected.
fn list(ui: &mut egui::Ui, theme: &Theme, draft: &mut Draft) {
    egui::ScrollArea::vertical()
        .max_height(LIST_HEIGHT)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            let records: Vec<_> = draft
                .table
                .records()
                .iter()
                .filter(|r| r.id != LinetypeId::BYLAYER && r.id != LinetypeId::BYBLOCK)
                .cloned()
                .collect();
            for record in records {
                let (rect, response) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), ROW_HEIGHT),
                    Sense::click(),
                );
                if response.clicked() {
                    draft.selected = Some(record.id);
                }
                if draft.selected == Some(record.id) {
                    ui.painter().rect_filled(rect, 2.0, theme.colors.accent);
                } else if response.hovered() {
                    ui.painter().rect_filled(rect, 2.0, theme.colors.hover);
                }
                paint_row(ui, theme, rect, &record.name, &record.description, None);
                paint_sample(ui, theme, rect, &record.elements);
            }
        });
}

/// A row's texts: the name, the description and an optional mark before it.
fn paint_row(
    ui: &egui::Ui,
    theme: &Theme,
    rect: egui::Rect,
    name: &str,
    description: &str,
    mark: Option<&str>,
) {
    let painter = ui.painter().with_clip_rect(rect);
    // The description stops short of the mark at the right.
    let text_painter = if mark.is_some() {
        ui.painter()
            .with_clip_rect(rect.with_max_x(rect.right() - 96.0))
    } else {
        painter.clone()
    };
    let font = FontId::proportional(theme.font_size_body);
    let left = rect.left() + 8.0;
    painter.text(
        egui::pos2(left, rect.center().y),
        Align2::LEFT_CENTER,
        name,
        font.clone(),
        theme.colors.text,
    );
    text_painter.text(
        egui::pos2(rect.left() + DESCRIPTION_AT, rect.center().y),
        Align2::LEFT_CENTER,
        description,
        font.clone(),
        theme.colors.text_weak,
    );
    if let Some(mark) = mark {
        painter.text(
            egui::pos2(rect.right() - 8.0, rect.center().y),
            Align2::RIGHT_CENTER,
            mark,
            font,
            theme.colors.text_weak,
        );
    }
}

fn paint_sample(
    ui: &egui::Ui,
    theme: &Theme,
    rect: egui::Rect,
    elements: &[loricad_core::StrokeElement],
) {
    let area = egui::Rect::from_min_size(
        egui::pos2(rect.left() + SAMPLE_AT, rect.top()),
        egui::vec2(linetype_ui::SAMPLE_WIDTH, rect.height()),
    );
    linetype_ui::paint_sample(ui.painter(), area, elements, theme.colors.text);
}

impl LoriCADApp {
    /// The drawing's `MEASUREMENT`: whether stock and library linetypes are
    /// offered in millimetres.
    fn drawing_is_metric(&self) -> bool {
        self.state.session().document().units().metric()
    }

    /// For the width tests: the manager with its Load window up.
    #[cfg(test)]
    pub(in crate::app) fn open_linetype_load(&mut self) {
        let document = self.state.session().document();
        let draft = Draft {
            table: document.linetypes().clone(),
            scale: document.linetype_scale(),
            selected: None,
            load: Some(LoadState::stock(document.units().metric())),
        };
        self.state.command_dialogs.linetypes = true;
        self.linetype_draft = Some(draft);
    }
}
