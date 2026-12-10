//! The editable value cell of a Properties row.

use eframe::egui::{self, FontId, Rect, Stroke, Ui};
use loricad_ui::i18n::tr;
use loricad_ui::Theme;

/// An editable text value in `cell`: flat until hovered, an input well while
/// focused. Returns the text when the edit is committed (Enter or clicking
/// away); Esc discards it.
pub(crate) fn text_cell(
    ui: &mut Ui,
    theme: &Theme,
    cell: Rect,
    id: egui::Id,
    shown: &str,
) -> Option<String> {
    let focused = ui.memory(|m| m.has_focus(id));
    // Flat until hovered, then an input well while editing.
    if focused {
        ui.painter()
            .rect_filled(cell.shrink(1.0), 0.0, theme.colors.input_bg);
        ui.painter().rect_stroke(
            cell.shrink(1.0),
            0.0,
            Stroke::new(1.0_f32, theme.colors.accent),
            egui::StrokeKind::Inside,
        );
    } else if ui.rect_contains_pointer(cell) {
        ui.painter()
            .rect_filled(cell.shrink(1.0), 0.0, theme.colors.hover);
    }
    let mut text = focused
        .then(|| ui.data(|d| d.get_temp::<String>(id)))
        .flatten()
        .unwrap_or_else(|| shown.to_owned());
    // The field must fit the row exactly: egui's floor on a text field's
    // height (`interact_size`) is lowered to the row's, and the field goes in
    // a child that does not move the row cursor, so every row keeps the same
    // height whether its value is editable or not.
    let inner = cell.shrink(1.0);
    let font = FontId::proportional(theme.font_size_body);
    let text_height = ui.fonts_mut(|f| f.row_height(&font));
    let pad = ((inner.height() - text_height) / 2.0)
        .floor()
        .clamp(0.0, 3.0) as i8;
    let mut field = ui.new_child(egui::UiBuilder::new().max_rect(inner));
    field.spacing_mut().interact_size.y = inner.height();
    let response = field.add(
        egui::TextEdit::singleline(&mut text)
            .id(id)
            .font(font)
            .frame(egui::Frame::NONE)
            .hint_text(
                egui::RichText::new(tr(crate::attr_rows::VARIES)).color(theme.colors.text_weak),
            )
            .margin(egui::Margin::symmetric(6, pad))
            .align(egui::Align2::LEFT_CENTER)
            .desired_width(inner.width()),
    );
    if response.gained_focus() {
        // Select everything so typing replaces the value.
        if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), id) {
            let end = egui::text::CCursor::new(text.chars().count());
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::new(0),
                    end,
                )));
            state.store(ui.ctx(), id);
        }
    }
    if response.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, text.clone()));
    }
    if response.lost_focus() {
        ui.data_mut(|d| d.remove_temp::<String>(id));
        let escaped = ui.input(|i| i.key_pressed(egui::Key::Escape));
        if !escaped && text != shown {
            return Some(text);
        }
    }
    None
}
