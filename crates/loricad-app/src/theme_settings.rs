//! The Theme page of the Settings dialog: the palette and the colours the
//! canvas paints with. Edits the draft like the other pages.

use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2};
use loricad_canvas::{CanvasStyle, Crosshair, Space};
use loricad_ui::{widgets, Palette, Theme};
use rust_i18n::t;

use crate::colour_row;
use crate::settings::Settings;

/// Colours: the palette, the model space background, the layout paper and
/// the crosshair's colour.
pub fn page(ui: &mut egui::Ui, theme: &Theme, draft: &mut Settings) {
    let colors = Theme::with_palette(draft.palette).colors;
    let [r, g, b, _] = colors.canvas_bg.to_array();
    ui.columns(2, |cols| {
        widgets::group_box(&mut cols[0], theme, &t!("Color theme"), |ui| {
            for palette in Palette::ALL {
                ui.radio_value(
                    &mut draft.palette,
                    palette,
                    loricad_ui::i18n::tr(palette.label()),
                );
            }
        });
        cols[0].add_space(6.0);
        widgets::group_box(&mut cols[0], theme, &t!("Model space"), |ui| {
            ui.label(t!("Background"));
            colour_row::row(
                ui,
                theme,
                &mut draft.model_background,
                [r, g, b],
                &t!("Follows the theme"),
                &t!("Choose model space background colour"),
            );
            ui.add_space(4.0);
            let style = crate::canvas_style::canvas_style(&colors, Space::Model, draft);
            preview(ui, &style, draft.crosshair().color);
        });
        crate::paper_colour::settings_group(&mut cols[1], theme, draft);
        cols[1].add_space(6.0);
        widgets::group_box(&mut cols[1], theme, &t!("Crosshair colour"), |ui| {
            let [r, g, b, _] = Crosshair::OFF_WHITE.to_array();
            colour_row::row(
                ui,
                theme,
                &mut draft.crosshair_color,
                [r, g, b],
                &t!("Automatic"),
                &t!("Choose the crosshair colour"),
            );
        });
    });
}

/// A small sample of model space as the draft would paint it: a line, a
/// selected line, the snap marker, a selection box and the crosshair.
fn preview(ui: &mut egui::Ui, style: &CanvasStyle, crosshair: Option<Color32>) {
    let (rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 84.0), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 2.0, style.background);
    let at = |x: f32, y: f32| {
        Pos2::new(
            rect.left() + rect.width() * x,
            rect.top() + rect.height() * y,
        )
    };
    painter.line_segment(
        [at(0.08, 0.28), at(0.55, 0.28)],
        Stroke::new(1.5, style.entity),
    );
    painter.line_segment(
        [at(0.08, 0.62), at(0.55, 0.62)],
        Stroke::new(5.0, style.selected_glow),
    );
    painter.line_segment(
        [at(0.08, 0.62), at(0.55, 0.62)],
        Stroke::new(1.5, style.selected),
    );
    painter.rect(
        Rect::from_two_pos(at(0.62, 0.2), at(0.92, 0.6)),
        0.0,
        style.window.gamma_multiply(0.2),
        Stroke::new(1.0, style.window),
        egui::StrokeKind::Inside,
    );
    painter.rect_stroke(
        Rect::from_center_size(at(0.55, 0.28), Vec2::splat(9.0)),
        0.0,
        Stroke::new(1.5, style.snap),
        egui::StrokeKind::Middle,
    );
    let cross = crosshair.unwrap_or(style.crosshair);
    let centre = at(0.78, 0.78);
    painter.line_segment(
        [
            Pos2::new(rect.left() + 2.0, centre.y),
            Pos2::new(rect.right() - 2.0, centre.y),
        ],
        Stroke::new(1.0, cross),
    );
    painter.line_segment(
        [
            Pos2::new(centre.x, rect.top() + 2.0),
            Pos2::new(centre.x, rect.bottom() - 2.0),
        ],
        Stroke::new(1.0, cross),
    );
}
