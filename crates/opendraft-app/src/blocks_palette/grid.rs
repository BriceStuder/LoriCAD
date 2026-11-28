//! The palette's thumbnails: a picture over a name, small or large. One
//! click inserts; the right-click menu offers the rest.

use eframe::egui;
use opendraft_core::InsertUnits;
use opendraft_ui::Theme;
use rust_i18n::t;

use super::{Listed, Palette, Renaming, Request};
use crate::content_manager::thumbnails::Thumbnails;
use crate::content_manager::Env as LibraryEnv;

/// A tile's size and the picture's within it.
#[derive(Clone, Copy)]
pub struct Size {
    tile: egui::Vec2,
    picture: egui::Vec2,
}

impl Size {
    pub fn of(large: bool) -> Size {
        let side = if large { 104.0 } else { 60.0 };
        Size {
            tile: egui::vec2(side + 12.0, side + 28.0),
            picture: egui::vec2(side, side),
        }
    }
}

/// The blocks of the drawing as tiles.
#[allow(clippy::too_many_arguments)]
pub fn drawing(
    ui: &mut egui::Ui,
    theme: &Theme,
    env: &LibraryEnv,
    thumbs: &mut Thumbnails,
    blocks: &[Listed],
    size: Size,
    palette: &mut Palette,
    requests: &mut Vec<Request>,
) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
        for block in blocks {
            let picture = thumbs.drawing_block(ui.ctx(), env, &block.name, block.id);
            let picture = match picture {
                Ok(Some(t)) => Some(t.id()),
                Ok(None) | Err(()) => None,
            };
            let response = tile(ui, theme, size, &block.name, picture);
            let editing = palette.renaming.as_ref().is_some_and(|r| r.id == block.id);
            if editing {
                name_field(ui, size, response.rect, palette, requests);
            } else if response.clicked() {
                requests.push(Request::Insert(block.name.clone()));
            }
            response.context_menu(|ui| menu(ui, block, palette, requests));
        }
    });
}

/// The right-click menu of a block of the drawing.
fn menu(ui: &mut egui::Ui, block: &Listed, palette: &mut Palette, requests: &mut Vec<Request>) {
    if ui.button(t!("Insert")).clicked() {
        requests.push(Request::Insert(block.name.clone()));
        ui.close_menu();
    }
    if ui.button(t!("Rename")).clicked() {
        palette.status.clear();
        palette.renaming = Some(Renaming {
            id: block.id,
            text: block.name.clone(),
            focused: false,
        });
        ui.close_menu();
    }
    ui.menu_button(t!("Unit"), |ui| {
        egui::ScrollArea::vertical()
            .max_height(260.0)
            .show(ui, |ui| {
                for unit in InsertUnits::all() {
                    let label = opendraft_ui::i18n::tr(unit.label());
                    if ui.selectable_label(unit == block.unit, label).clicked() {
                        requests.push(Request::SetUnit(block.id, unit));
                        ui.close_menu();
                    }
                }
            });
    });
    if ui.button(t!("Edit Block")).clicked() {
        requests.push(Request::Edit(block.id));
        ui.close_menu();
    }
    if ui.button(t!("Add to library")).clicked() {
        requests.push(Request::AddToLibrary(block.name.clone()));
        ui.close_menu();
    }
}

/// The name being typed, over the tile's label. Enter renames; Escape or a
/// click elsewhere leaves the name as it was.
fn name_field(
    ui: &mut egui::Ui,
    size: Size,
    tile: egui::Rect,
    palette: &mut Palette,
    requests: &mut Vec<Request>,
) {
    let Some(renaming) = palette.renaming.as_mut() else {
        return;
    };
    let rect = egui::Rect::from_min_size(
        egui::pos2(tile.min.x, tile.max.y - 22.0),
        egui::vec2(size.tile.x, 22.0),
    );
    let field = ui.put(rect, egui::TextEdit::singleline(&mut renaming.text));
    if !renaming.focused {
        field.request_focus();
        renaming.focused = true;
    } else if field.lost_focus() {
        if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            requests.push(Request::Rename(renaming.id, renaming.text.clone()));
            // Kept open until the app answers: a refusal leaves it to fix.
            renaming.focused = false;
        } else {
            palette.renaming = None;
            palette.status.clear();
        }
    }
}

/// One block: its picture over its name, lit when the pointer is on it.
fn tile(
    ui: &mut egui::Ui,
    theme: &Theme,
    size: Size,
    name: &str,
    picture: Option<egui::TextureId>,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size.tile, egui::Sense::click());
    let c = &theme.colors;
    let painter = ui.painter();
    let fill = if response.hovered() {
        c.hover
    } else {
        c.panel_raised
    };
    painter.rect_filled(rect, 4.0, fill);
    let area = egui::Rect::from_min_size(
        rect.min + egui::vec2((size.tile.x - size.picture.x) / 2.0, 6.0),
        size.picture,
    );
    match picture {
        Some(texture) => {
            let whole = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            painter.image(texture, area, whole, egui::Color32::WHITE);
        }
        None => {
            painter.rect_filled(area, 2.0, c.canvas_bg);
        }
    }
    let mut job = egui::text::LayoutJob::simple_singleline(
        name.to_owned(),
        egui::FontId::proportional(theme.font_size_small),
        c.text,
    );
    job.wrap = egui::text::TextWrapping {
        max_width: size.tile.x - 8.0,
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('\u{2026}'),
    };
    let galley = painter.layout_job(job);
    let at = egui::pos2(
        rect.center().x - galley.size().x / 2.0,
        rect.max.y - galley.size().y - 5.0,
    );
    painter.galley(at, galley, c.text);
    response.on_hover_text(name)
}
