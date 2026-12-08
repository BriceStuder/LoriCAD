//! The cell styles of a table style, in the Table Style Manager's form: which
//! of the title and header rows show, and for each kind of row (data, title,
//! header) its fill and its six borders.

use eframe::egui;
use loricad_core::{border, Border, CellStyle, Color, Lineweight, RowKind, TableStyle};
use loricad_ui::widgets;
use rust_i18n::t;

use crate::colour_ui::{self, Pick};
use crate::layers_ui::weight_label;

const FIELD_WIDTH: f32 = 130.0;
const SCROLL_HEIGHT: f32 = 170.0;

/// The borders in the order of `loricad_core::border`, with their names.
fn edges() -> [(usize, String); 6] {
    [
        (border::TOP, t!("Top").into_owned()),
        (border::INSIDE_H, t!("Inside horizontal").into_owned()),
        (border::BOTTOM, t!("Bottom").into_owned()),
        (border::LEFT, t!("Left").into_owned()),
        (border::INSIDE_V, t!("Inside vertical").into_owned()),
        (border::RIGHT, t!("Right").into_owned()),
    ]
}

fn kind_name(kind: RowKind) -> String {
    match kind {
        RowKind::Data => t!("Data"),
        RowKind::Title => t!("Title"),
        RowKind::Header => t!("Header"),
    }
    .into_owned()
}

/// A colour that may be none (the table's own, shown as ByBlock).
fn colour_field(ui: &mut egui::Ui, theme: &loricad_ui::Theme, id: &str, value: &mut Option<Color>) {
    let (swatch, text) = match value {
        None => (None, "ByBlock".to_owned()),
        Some(color) => (Some(*color), colour_ui::name(*color)),
    };
    let size = egui::vec2(FIELD_WIDTH, 22.0);
    let picked = colour_ui::field(ui, theme, ui.scope_id().with(id), size, swatch, &text, true);
    match picked {
        Some(Pick::ByLayer | Pick::ByBlock) => *value = None,
        Some(Pick::Color(color)) => *value = Some(color),
        None => {}
    }
}

fn weight_field(ui: &mut egui::Ui, theme: &loricad_ui::Theme, id: &str, border: &mut Border) {
    let shown = border
        .weight
        .map_or_else(|| t!("ByBlock").into_owned(), weight_label);
    widgets::dropdown(ui, theme, id, &shown, FIELD_WIDTH, |ui| {
        ui.selectable_value(&mut border.weight, None, t!("ByBlock"));
        for &weight in Lineweight::STANDARD {
            ui.selectable_value(&mut border.weight, Some(weight), weight_label(weight));
        }
    });
}

/// The cell styles of `style`; `kind` is the one being shown.
pub(super) fn cell_styles(
    ui: &mut egui::Ui,
    theme: &loricad_ui::Theme,
    style: &mut TableStyle,
    kind: &mut RowKind,
) {
    egui::CollapsingHeader::new(t!("Cell styles"))
        .default_open(false)
        .show(ui, |ui| {
            // Tall as the borders are, the form must not push the buttons off
            // a small screen.
            egui::ScrollArea::vertical()
                .id_salt("table_style_cells")
                .max_height(SCROLL_HEIGHT)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (mut title, mut header) =
                            (!style.title_suppressed, !style.header_suppressed);
                        ui.checkbox(&mut title, t!("Title row"));
                        ui.checkbox(&mut header, t!("Header row"));
                        style.title_suppressed = !title;
                        style.header_suppressed = !header;
                    });
                    ui.horizontal(|ui| {
                        ui.label(t!("Cell style:"));
                        widgets::dropdown(
                            ui,
                            theme,
                            "table_style_cell",
                            &kind_name(*kind),
                            110.0,
                            |ui| {
                                for each in RowKind::ALL {
                                    ui.selectable_value(kind, each, kind_name(each));
                                }
                            },
                        );
                    });
                    let cell = &mut style.cells[kind.index()];
                    fill(ui, theme, cell);
                    borders(ui, theme, cell);
                });
        });
}

fn fill(ui: &mut egui::Ui, theme: &loricad_ui::Theme, cell: &mut CellStyle) {
    ui.horizontal(|ui| {
        let mut filled = cell.fill.is_some();
        if ui.checkbox(&mut filled, t!("Fill")).changed() {
            cell.fill = filled.then_some(Color::Foreground);
        }
        if let Some(colour) = &mut cell.fill {
            let mut picked = Some(*colour);
            colour_field(ui, theme, "table_style_fill", &mut picked);
            *colour = picked.unwrap_or(*colour);
        }
    });
}

fn borders(ui: &mut egui::Ui, theme: &loricad_ui::Theme, cell: &mut CellStyle) {
    egui::Grid::new("table_style_borders")
        .num_columns(4)
        .spacing([12.0, 4.0])
        .show(ui, |ui| {
            for heading in [t!("Border"), t!("Shown"), t!("Lineweight"), t!("Colour")] {
                ui.label(egui::RichText::new(heading).color(theme.colors.text_weak));
            }
            ui.end_row();
            for (edge, name) in edges() {
                let b = &mut cell.borders[edge];
                ui.label(name);
                ui.checkbox(&mut b.visible, "");
                weight_field(ui, theme, &format!("table_style_weight_{edge}"), b);
                colour_field(
                    ui,
                    theme,
                    &format!("table_style_colour_{edge}"),
                    &mut b.colour,
                );
                ui.end_row();
            }
        });
}
