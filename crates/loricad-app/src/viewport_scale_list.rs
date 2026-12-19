//! The list of viewport scales on the Layout tab and in the Properties
//! panel: it shows the scale of the
//! viewport being worked on, gives it another, and is where the user adds
//! scales to the list (typed in the field at its end) and takes them out (the
//! cross of a row).

use eframe::egui::{self, Align2, FontId, Rect, RichText, Sense, Ui};
use loricad_core::{read_scale, same_scale, scale_label};
use loricad_ui::i18n::tr;
use loricad_ui::{icon_set, icons, menu, Theme};
use rust_i18n::t;

use crate::app::unit_status::UNITLESS;
use crate::ribbon_property_lists::{paint_icon, ICON_W};
use crate::state::AppState;
use crate::viewport_scale::{listed, ScaleEdit, ScaleTarget};

const ROW_H: f32 = 22.0;
/// Rows shown before the list scrolls.
const VISIBLE_ROWS: f32 = 16.0;
/// Room for the cross at the right of a row.
const CROSS_W: f32 = 22.0;
const MENU_W: f32 = 150.0;
/// Room for the list's arrow at the right of the Properties cell.
pub(crate) const ARROW_W: f32 = 20.0;

/// The list in the ribbon's slot.
pub(crate) fn show(
    ui: &mut Ui,
    theme: &Theme,
    id: egui::Id,
    state: &AppState,
) -> Option<ScaleEdit> {
    let target = state.scale_target();
    let usable = target.as_ref().is_some_and(|t| !t.locked());
    if !usable {
        ui.disable();
    }
    let rect = ui.max_rect();
    paint_icon(ui, theme, rect, icons::LAYOUT_VPSCALE);
    let field = Rect::from_min_max(egui::pos2(rect.left() + ICON_W + 2.0, rect.top()), rect.max);
    let response = ui.interact(field, id.with("field"), Sense::click());
    let text = match &target {
        Some(ScaleTarget { scale: Some(s), .. }) => scale_label(*s),
        Some(_) => tr(crate::attr_rows::VARIES).into_owned(),
        None => t!("Scale").into_owned(),
    };
    menu::paint_combo(ui, theme, field, &text, response.hovered());
    let locked = target.as_ref().is_some_and(ScaleTarget::locked);
    let response = response
        .on_hover_text(t!("Viewport Scale"))
        .on_disabled_hover_text(if locked {
            t!("The viewport is locked: unlock it to change its scale.")
        } else {
            t!("Select a viewport to see and change its scale.")
        });
    let target = target.filter(|_| usable)?;
    let opened = (response.clicked(), field);
    scale_menu(ui, theme, id, opened, state, &target)
}

/// The arrow at the right of the Scale row of the Properties panel, and its
/// list: the rest of `cell` is left to the field the scale is typed in.
pub(crate) fn cell_list(
    ui: &mut Ui,
    theme: &Theme,
    id: egui::Id,
    cell: Rect,
    state: &AppState,
) -> Option<ScaleEdit> {
    let target = state.scale_target().filter(|t| !t.locked())?;
    let arrow = Rect::from_min_max(egui::pos2(cell.right() - ARROW_W, cell.top()), cell.max);
    let response = ui.interact(arrow, id.with("arrow"), Sense::click());
    if response.hovered() {
        let hover = theme.colors.hover;
        ui.painter().rect_filled(arrow.shrink(1.0), 2.0, hover);
    }
    let (at, align) = (arrow.center(), Align2::CENTER_CENTER);
    let colour = theme.colors.text_weak;
    icon_set::paint(ui.painter(), at, align, icons::DROPDOWN_ARROW, 12.0, colour);
    scale_menu(ui, theme, id, (response.clicked(), cell), state, &target)
}

/// The menu itself, under `anchor`, opened and closed by `clicked`.
fn scale_menu(
    ui: &Ui,
    theme: &Theme,
    id: egui::Id,
    (clicked, anchor): (bool, Rect),
    state: &AppState,
    target: &ScaleTarget,
) -> Option<ScaleEdit> {
    let scales = listed(&state.settings.viewport_scales);
    let mut removed = None;
    let menu_id = id.with("menu");
    let picked = menu::popup_at(ui, theme, menu_id, clicked, anchor, MENU_W, |ui| {
        if target.unitless {
            let note = t!("The drawing has no unit: one unit counts as 1 mm.");
            ui.add(egui::Label::new(RichText::new(note).small().color(UNITLESS)).wrap());
        }
        let picked = egui::ScrollArea::vertical()
            .max_height(ROW_H * VISIBLE_ROWS)
            .show(ui, |ui| {
                let mut picked = None;
                for scale in &scales {
                    let current = target.scale.is_some_and(|s| same_scale(s, *scale));
                    match scale_row(ui, theme, *scale, current) {
                        Some(ScaleEdit::Remove(scale)) => removed = Some(ScaleEdit::Remove(scale)),
                        Some(edit) => picked = Some(edit),
                        None => {}
                    }
                }
                picked
            })
            .inner;
        ui.separator();
        picked.or(add_field(ui, theme, id.with("typed")).map(ScaleEdit::Add))
    });
    picked.or(removed)
}

/// One scale of the list; its cross shows under the pointer.
fn scale_row(ui: &mut Ui, theme: &Theme, scale: f64, current: bool) -> Option<ScaleEdit> {
    let c = &theme.colors;
    let label = scale_label(scale);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW_H), Sense::hover());
    let cross = Rect::from_min_max(egui::pos2(rect.right() - CROSS_W, rect.top()), rect.max);
    let name = Rect::from_min_max(rect.min, cross.left_bottom());
    let pick = ui.interact(name, ui.scope_id().with(("scale", &label)), Sense::click());
    let remove = ui.interact(cross, ui.scope_id().with(("drop", &label)), Sense::click());
    let hovered = pick.hovered() || remove.hovered();
    if current {
        ui.painter().rect_filled(rect, 2.0, c.accent);
    } else if hovered {
        ui.painter().rect_filled(rect, 2.0, c.hover);
    }
    let text = if current { c.text_on_accent } else { c.text };
    ui.painter().text(
        rect.left_center() + egui::vec2(8.0, 0.0),
        Align2::LEFT_CENTER,
        &label,
        FontId::proportional(theme.font_size_body),
        text,
    );
    if hovered {
        let (at, align) = (cross.center(), Align2::CENTER_CENTER);
        icon_set::paint(
            ui.painter(),
            at,
            align,
            icons::LAYOUT_VPSCALE_REMOVE,
            12.0,
            text,
        );
    }
    if remove.on_hover_text(t!("Remove from the list")).clicked() {
        return Some(ScaleEdit::Remove(scale));
    }
    pick.clicked().then_some(ScaleEdit::Apply(scale))
}

/// The field a new scale is typed in: Enter takes it. What is not a scale
/// stays in the field, in red.
fn add_field(ui: &mut Ui, theme: &Theme, id: egui::Id) -> Option<f64> {
    let mut text = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_default();
    let typed = read_scale(&text);
    let wrong = typed.is_none() && !text.trim().is_empty();
    let colour = if wrong {
        ui.visuals().error_fg_color
    } else {
        theme.colors.text
    };
    let field = ui.add(
        egui::TextEdit::singleline(&mut text)
            .id(id.with("field"))
            .hint_text(t!("Add: 1:75"))
            .text_color(colour)
            .desired_width(f32::INFINITY),
    );
    let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    let added = read_scale(&text).filter(|_| entered);
    if entered && added.is_none() {
        field.request_focus();
    }
    if added.is_some() {
        text.clear();
    }
    ui.data_mut(|d| d.insert_temp(id, text));
    added
}
