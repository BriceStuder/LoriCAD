//! The colour, lineweight and linetype lists of the Home tab's Properties
//! panel, each with its icon at the left. The colour icon is a button that
//! opens the Select Color dialog and the linetype icon one that opens the
//! Linetype Manager; the linetype list ends with "Manage Linetypes...".

use eframe::egui::{self, Align2, Rect, Sense, Stroke, Ui};
use loricad_core::{Attr, Color, Document, Object};
use loricad_ui::i18n::tr;
use loricad_ui::{icons, key, Theme};

use crate::attr_rows::{self, shared, LinetypePick};
use crate::colour_ui::{self, Pick};
use crate::ribbon_slots::{SlotEdit, COLOR_LIST, LINEWEIGHT_LIST};

/// The command that opens the Linetype Manager.
const LINETYPE_MANAGER: &str = "format.linetype";
/// The icon buttons' tips, also rows of the colour and linetype lists.
const SELECT_COLORS: &str = key!("Select Colors...");
const MANAGE_LINETYPES: &str = key!("Manage Linetypes...");
/// Width of the icon at the left of each list.
pub(crate) const ICON_W: f32 = 20.0;

/// One of the three property lists, with its icon at the left.
pub(crate) fn show(
    ui: &mut Ui,
    theme: &Theme,
    id: egui::Id,
    slot: &str,
    document: &Document,
    selected: &[&Object],
) -> Option<SlotEdit> {
    let rect = ui.max_rect();
    let area = Rect::from_min_max(egui::pos2(rect.left() + 22.0, rect.top()), rect.max);
    // With nothing selected the lists show and set what new objects get.
    let (new_color, new_linetype, new_lineweight) = document.new_object_style();
    match slot {
        COLOR_LIST => {
            let attr = if selected.is_empty() {
                Some(new_color.clone())
            } else {
                shared(selected.iter().map(|o| o.attrs.color.clone()))
            };
            if icon_button(ui, theme, id, rect, icons::PROPERTIES_COLOR, SELECT_COLORS) {
                colour_ui::open_select_color(ui.ctx(), id, attr.map(pick_of));
            }
            let edit = if selected.is_empty() {
                let layer = document.layer(document.current_layer()).map(|l| l.color);
                attr_rows::color_value_field(ui, theme, id, area, Some(new_color.clone()), layer)
            } else {
                attr_rows::color_field(ui, theme, id, area, document, selected)
            };
            edit.map(SlotEdit::Attr)
        }
        LINEWEIGHT_LIST => {
            paint_icon(ui, theme, rect, icons::PROPERTIES_LINEWEIGHT);
            let edit = if selected.is_empty() {
                attr_rows::lineweight_value_field(ui, theme, id, area, Some(new_lineweight.clone()))
            } else {
                attr_rows::lineweight_field(ui, theme, id, area, selected)
            };
            edit.map(SlotEdit::Attr)
        }
        _ => {
            let manager = icon_button(
                ui,
                theme,
                id,
                rect,
                icons::PROPERTIES_LINETYPE,
                MANAGE_LINETYPES,
            );
            let attr = if selected.is_empty() {
                Some(new_linetype.clone())
            } else {
                shared(selected.iter().map(|o| o.attrs.linetype.clone()))
            };
            let picked = attr_rows::linetype_list(ui, theme, id, area, document, attr, true);
            if manager {
                return Some(SlotEdit::Command(LINETYPE_MANAGER));
            }
            match picked? {
                LinetypePick::Edit(edit) => Some(SlotEdit::Attr(edit)),
                LinetypePick::Manage => Some(SlotEdit::Command(LINETYPE_MANAGER)),
            }
        }
    }
}

/// The colour the Select Color dialog opens on.
fn pick_of(attr: Attr<Color>) -> Pick {
    match attr {
        Attr::ByLayer => Pick::ByLayer,
        Attr::ByBlock => Pick::ByBlock,
        Attr::Set(color) => Pick::Color(color),
    }
}

/// The list's icon, not clickable (lineweight).
pub(crate) fn paint_icon(ui: &Ui, theme: &Theme, rect: Rect, icon: char) {
    loricad_ui::icon_set::paint(
        ui.painter(),
        egui::pos2(rect.left() + 9.0, rect.center().y),
        Align2::CENTER_CENTER,
        icon,
        14.0,
        theme.colors.text,
    );
}

/// The list's icon as a button, framed under the pointer, with `tip`
/// (English, drawn translated); returns whether it was clicked.
pub(crate) fn icon_button(
    ui: &mut Ui,
    theme: &Theme,
    id: egui::Id,
    rect: Rect,
    icon: char,
    tip: &str,
) -> bool {
    let button = Rect::from_min_size(rect.min, egui::vec2(ICON_W, rect.height()));
    let response = ui.interact(button, id.with("icon_button"), Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(button, 2.0, theme.colors.hover);
        ui.painter().rect_stroke(
            button.shrink(0.5),
            2.0,
            Stroke::new(1.0_f32, theme.colors.border),
            egui::StrokeKind::Inside,
        );
    }
    paint_icon(ui, theme, rect, icon);
    response.on_hover_text(tr(tip).as_ref()).clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_select_color_dialog_opens_on_the_value_the_list_shows() {
        assert_eq!(pick_of(Attr::ByLayer), Pick::ByLayer);
        assert_eq!(pick_of(Attr::ByBlock), Pick::ByBlock);
        let red = Color::Rgb(255, 0, 0);
        assert_eq!(pick_of(Attr::Set(red)), Pick::Color(red));
    }
}
