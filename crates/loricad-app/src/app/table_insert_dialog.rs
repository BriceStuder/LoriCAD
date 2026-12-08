//! The Insert Table dialog `TABLE` opens, laid out as AutoCAD's: the table
//! style and the way to insert on the left with a preview under them, and the
//! insertion behaviour, the number and size of columns and rows and the cell
//! styles on the right. Data links, data extraction and the cell styles are
//! shown dimmed: none of them is built (see `docs/parking_lot.md`).

use eframe::egui;
use loricad_commands::{Reply, Wants};
use loricad_core::table::{MAX_COLUMNS, MAX_ROWS};
use loricad_core::TableInsertDraft;
use loricad_ui::widgets;
use rust_i18n::t;

use super::LoriCADApp;

const WIDTH: f32 = 640.0;
const FIELD: f32 = 90.0;
const STYLE_BOX: f32 = 170.0;
const PREVIEW: egui::Vec2 = egui::vec2(260.0, 130.0);
/// The most grid lines the preview draws in each direction.
const PREVIEW_LINES: usize = 40;

impl LoriCADApp {
    pub(super) fn table_insert_window(&mut self, ctx: &egui::Context) {
        let wanted = self
            .state
            .waiting()
            .filter(|ask| ask.wants == Wants::TableInsertDialog)
            .map(|ask| ask.table_insert.clone());
        let Some(start) = wanted else {
            self.state.command_dialogs.table_insert = None;
            return;
        };
        if self.state.command_dialogs.table_insert.is_none() {
            self.state.command_dialogs.table_insert = start.map(|draft| *draft);
        }
        let Some(mut draft) = self.state.command_dialogs.table_insert.take() else {
            return;
        };
        let styles: Vec<String> = self
            .state
            .session()
            .document()
            .table_styles()
            .iter()
            .map(|s| s.name.clone())
            .collect();
        let theme = &self.theme;
        let (mut open, mut accepted, mut cancel, mut manager) = (true, false, false, false);
        let problem = draft.problem();

        widgets::dialog(ctx, theme, &t!("Insert Table"), &mut open, WIDTH, |ui| {
            ui.columns(2, |columns| {
                left(&mut columns[0], theme, &mut draft, &styles, &mut manager);
                right(&mut columns[1], theme, &mut draft);
            });
            ui.add_space(6.0);
            if let Some(why) = problem.as_ref() {
                ui.colored_label(ui.visuals().error_fg_color, why);
            }
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_enabled_ui(problem.is_none(), |ui| {
                        if widgets::primary_button(ui, theme, &t!("OK")).clicked() {
                            accepted = true;
                        }
                    });
                    cancel = widgets::secondary_button(ui, theme, &t!("Cancel")).clicked();
                });
            });
        });

        if manager {
            self.state.command_dialogs.table_styles = Some(Default::default());
        }
        if accepted && draft.problem().is_none() {
            self.state.command_dialogs.table_insert = None;
            self.state.reply(Reply::TableInsert(Box::new(draft)));
        } else if cancel || !open {
            self.state.command_dialogs.table_insert = None;
            self.state.cancel_command();
        } else {
            self.state.command_dialogs.table_insert = Some(draft);
        }
    }
}

fn left(
    ui: &mut egui::Ui,
    theme: &loricad_ui::Theme,
    draft: &mut TableInsertDraft,
    styles: &[String],
    manager: &mut bool,
) {
    widgets::group_box(ui, theme, &t!("Table style"), |ui| {
        ui.horizontal(|ui| {
            let shown = draft.style.clone();
            widgets::dropdown(ui, theme, "table_insert_style", &shown, STYLE_BOX, |ui| {
                for name in styles {
                    ui.selectable_value(&mut draft.style, name.clone(), name);
                }
            });
            *manager = widgets::secondary_button(ui, theme, "...")
                .on_hover_text(t!("Table Style Manager"))
                .clicked();
        });
    });
    widgets::group_box(ui, theme, &t!("Insert options"), |ui| {
        let mut empty = true;
        ui.radio_value(&mut empty, true, t!("Start from empty table"));
        ui.add_enabled_ui(false, |ui| {
            ui.radio_value(&mut empty, false, t!("From a data link"));
            ui.radio_value(
                &mut empty,
                false,
                t!("From object data in the drawing (Data Extraction)"),
            );
        });
    });
    widgets::group_box(ui, theme, &t!("Preview"), |ui| preview(ui, theme, draft));
}

fn right(ui: &mut egui::Ui, theme: &loricad_ui::Theme, draft: &mut TableInsertDraft) {
    widgets::group_box(ui, theme, &t!("Insertion behavior"), |ui| {
        ui.radio_value(&mut draft.window, false, t!("Specify insertion point"));
        ui.radio_value(&mut draft.window, true, t!("Specify window"));
    });
    widgets::group_box(ui, theme, &t!("Column & row settings"), |ui| {
        let sized = !draft.window;
        egui::Grid::new("table_insert_sizes")
            .num_columns(2)
            .spacing([10.0, 4.0])
            .show(ui, |ui| {
                ui.label(t!("Columns:"));
                ui.label(t!("Column width:"));
                ui.end_row();
                count(ui, theme, &mut draft.columns, MAX_COLUMNS);
                size(ui, theme, &mut draft.column_width, sized);
                ui.end_row();
                ui.label(t!("Rows:"));
                ui.label(t!("Row height:"));
                ui.end_row();
                count(ui, theme, &mut draft.rows, MAX_ROWS);
                size(ui, theme, &mut draft.row_height, sized);
                ui.end_row();
            });
    });
    widgets::group_box(ui, theme, &t!("Set cell styles"), |ui| {
        ui.add_enabled_ui(false, |ui| {
            egui::Grid::new("table_insert_cell_styles")
                .num_columns(2)
                .spacing([10.0, 4.0])
                .show(ui, |ui| {
                    for (label, value) in [
                        (t!("First row cell style:"), t!("Title")),
                        (t!("Second row cell style:"), t!("Header")),
                        (t!("All other row cell styles:"), t!("Data")),
                    ] {
                        ui.label(label);
                        widgets::dropdown(ui, theme, label_id(&value), &value, FIELD, |_| {});
                        ui.end_row();
                    }
                });
        });
    });
}

fn label_id(value: &str) -> String {
    format!("table_insert_cell_style_{value}")
}

/// A whole number field from 1 to `most`.
fn count(ui: &mut egui::Ui, theme: &loricad_ui::Theme, value: &mut usize, most: usize) {
    let mut typed = *value as f64;
    widgets::number_field_width(ui, theme, &mut typed, "", 1.0, FIELD);
    *value = (typed.round().max(1.0) as usize).min(most);
}

/// A size field; dimmed when a window gives the size.
fn size(ui: &mut egui::Ui, theme: &loricad_ui::Theme, value: &mut f64, enabled: bool) {
    ui.add_enabled_ui(enabled, |ui| {
        widgets::number_field_width(ui, theme, value, "", 0.1, FIELD);
    });
}

/// The grid the table will have, its cells in the proportions of the sizes
/// (square-ish when a window is going to give them), shrunk to fit.
fn preview(ui: &mut egui::Ui, theme: &loricad_ui::Theme, draft: &TableInsertDraft) {
    let (rect, _) = ui.allocate_exact_size(PREVIEW, egui::Sense::hover());
    let colours = &theme.colors;
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 2.0, colours.panel_raised);
    let (cell_w, cell_h) = if draft.window || !(draft.column_width > 0.0 && draft.row_height > 0.0)
    {
        (2.0, 1.0)
    } else {
        (draft.column_width, draft.row_height)
    };
    let (columns, rows) = (draft.columns.max(1), draft.rows.max(1));
    let (width, height) = (cell_w * columns as f64, cell_h * rows as f64);
    let room = rect.shrink(8.0);
    let scale = (room.width() as f64 / width).min(room.height() as f64 / height) as f32;
    let size = egui::vec2(width as f32 * scale, height as f32 * scale);
    let grid = egui::Rect::from_min_size(
        egui::pos2(
            rect.center().x - size.x / 2.0,
            rect.center().y - size.y / 2.0,
        ),
        size,
    );
    let stroke = egui::Stroke::new(1.0_f32, colours.text);
    let lines = |count: usize| count.min(PREVIEW_LINES);
    for i in 0..=lines(columns) {
        let x = grid.left() + size.x * i as f32 / lines(columns) as f32;
        painter.line_segment(
            [egui::pos2(x, grid.top()), egui::pos2(x, grid.bottom())],
            stroke,
        );
    }
    for i in 0..=lines(rows) {
        let y = grid.top() + size.y * i as f32 / lines(rows) as f32;
        painter.line_segment(
            [egui::pos2(grid.left(), y), egui::pos2(grid.right(), y)],
            stroke,
        );
    }
}
