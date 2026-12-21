//! The attribute list in the Attribute Editor's first tab: Tag, Prompt and
//! Value of every attribute, the selected one picked out in grey (the accent
//! colour is kept for the OK button). The value is typed in its own cell, and
//! Enter goes on to the next row's; a multiline value reads on one line
//! there (each new line marked ¶) and is typed in the box under the list
//! (`lines_box`). The button at the end of a row puts a data field in it. The columns are resized in the header (see
//! `columns`); a row whose text is cut shows it whole on
//! hover.

use eframe::egui;
use loricad_core::block::attribute_draft::EditorDraft;
use loricad_ui::{icons, Theme};

use crate::field_text_edit;
use rust_i18n::t;

mod columns;

const ROW: f32 = 24.0;
const PAD: f32 = 8.0;
/// The list's height when the dialog is no taller than it needs.
pub(super) const HEIGHT: f32 = 190.0;

/// Draw the list `height` high and select the attribute that is clicked or
/// typed in. Returns the row whose field button was pressed.
pub(super) fn list(
    ui: &mut egui::Ui,
    theme: &Theme,
    draft: &mut EditorDraft,
    height: f32,
) -> Option<usize> {
    let c = &theme.colors;
    let font = egui::FontId::proportional(theme.font_size_body);
    let mut field = None;
    egui::Frame::new()
        .fill(c.input_bg)
        .stroke(egui::Stroke::new(1.0_f32, c.border))
        .corner_radius(egui::CornerRadius::same(theme.radius))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
            let width = ui.available_width();
            let (head, _) = ui.allocate_exact_size(egui::vec2(width, ROW), egui::Sense::hover());
            let titles = [t!("Tag"), t!("Prompt"), t!("Value")];
            let mut shares = columns::load(ui.ctx());
            let widest = |k: usize| {
                let room = |text: &str| {
                    let galley = ui
                        .painter()
                        .layout_no_wrap(text.to_owned(), font.clone(), c.text);
                    galley.size().x + 2.0 * PAD + 1.0
                };
                draft
                    .rows
                    .iter()
                    .map(|r| room(if k == 0 { &r.tag } else { &r.prompt }))
                    .fold(room(&titles[k]), f32::max)
            };
            if let Some(now) = columns::handles(ui, theme, head, shares, widest) {
                shares = now;
            }
            for (cell, title) in columns::cells(head, shares).iter().zip(&titles) {
                ui.painter().text(
                    cell.left_center() + egui::vec2(PAD, 0.0),
                    egui::Align2::LEFT_CENTER,
                    title,
                    font.clone(),
                    c.text_weak,
                );
            }
            ui.painter()
                .hline(head.x_range(), head.bottom(), (1.0, c.border));
            let base = ui.scope_id().with("attribute_editor_values");
            egui::ScrollArea::vertical()
                .max_height((height - ROW).max(ROW))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for i in 0..draft.rows.len() {
                        if row(ui, theme, draft, i, (width, shares, base)) {
                            field = Some(i);
                        }
                    }
                });
        });
    field
}

/// Row `i`, `width` wide in columns `shares`; its value's id is `base` with
/// the row's number. Returns whether its field button was pressed.
fn row(
    ui: &mut egui::Ui,
    theme: &Theme,
    draft: &mut EditorDraft,
    i: usize,
    (width, shares, base): (f32, [f32; 2], egui::Id),
) -> bool {
    let c = &theme.colors;
    let font = egui::FontId::proportional(theme.font_size_body);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, ROW), egui::Sense::click());
    if draft.selected == i {
        ui.painter().rect_filled(rect, 0.0, c.pressed);
    } else if response.hovered() {
        ui.painter().rect_filled(rect, 0.0, c.hover);
    }
    let [tag, prompt, value, button] = columns::cells(rect, shares);
    let count = draft.rows.len();
    let row = &mut draft.rows[i];
    let mut cut = false;
    let mut text = |cell: egui::Rect, text: &str, colour| {
        let clip = cell.shrink2(egui::vec2(PAD, 0.0));
        let drawn = ui.painter().with_clip_rect(clip).text(
            clip.left_center(),
            egui::Align2::LEFT_CENTER,
            text,
            font.clone(),
            colour,
        );
        cut |= drawn.width() > clip.width();
    };
    text(tag, &row.tag, c.text);
    text(prompt, &row.prompt, c.text);
    let multiline = row.text.boundary_width.is_some();
    if multiline {
        text(value, &row.text().replace('\n', " ¶ "), c.text);
    }
    let mut chosen = response.clicked();
    let mut caret = None;
    if !multiline {
        let cell = value.shrink2(egui::vec2(PAD - 4.0, 1.0));
        let layout = egui::Layout::left_to_right(egui::Align::Center);
        let edited = ui
            .scope_builder(egui::UiBuilder::new().max_rect(cell).layout(layout), |ui| {
                field_text_edit::cell(ui, theme, base.with(i), &mut row.runs)
            })
            .inner;
        let edit = &edited.response;
        if edit.has_focus() {
            ui.painter().rect_stroke(
                value.shrink(1.0),
                theme.radius,
                (1.0, c.border),
                egui::StrokeKind::Inside,
            );
        }
        chosen |= edit.gained_focus() || edit.clicked();
        caret = edited.caret;
        chosen = next_on_enter(ui, draft, i, count, base, edit, &mut caret) && chosen;
    }
    let row = &draft.rows[i];
    let icon = loricad_ui::icon_set::Icon::new(icons::INSERT_FIELD, 14.0).button();
    let icon = if row.has_field() {
        icon.color(c.accent_text)
    } else {
        icon
    };
    let tip = t!("Insert a field");
    let pressed = ui
        .put(
            egui::Rect::from_center_size(button.center(), egui::vec2(22.0, 20.0)),
            icon,
        )
        .on_hover_text(tip)
        .clicked();
    if cut {
        let whole = format!("{}\n{}\n{}", row.tag, row.prompt, row.text());
        response.on_hover_text(whole);
    }
    if (chosen || pressed) && draft.selected != i {
        // A caret left in another row is not where a field goes.
        draft.selected = i;
        draft.caret = None;
    }
    if caret.is_some() {
        draft.caret = caret;
    }
    pressed
}

/// Enter in row `i`'s cell goes on to the next value. Returns false when it
/// did (the row is no longer the one chosen).
fn next_on_enter(
    ui: &mut egui::Ui,
    draft: &mut EditorDraft,
    i: usize,
    count: usize,
    base: egui::Id,
    edit: &egui::Response,
    caret: &mut Option<usize>,
) -> bool {
    if !(edit.lost_focus()
        && ui.input(|input| input.key_pressed(egui::Key::Enter))
        && i + 1 < count)
    {
        return true;
    }
    // The Enter is spent here: left in the frame, the next row's box (drawn
    // after this one, and focused now) would take it as its own and let go.
    ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
    ui.memory_mut(|m| m.request_focus(base.with(i + 1)));
    draft.selected = i + 1;
    draft.caret = None;
    *caret = None;
    false
}

/// The box under the list where the selected attribute's value is typed
/// when it has multiple lines; nothing for a single-line one.
pub(super) fn lines_box(ui: &mut egui::Ui, theme: &Theme, draft: &mut EditorDraft) {
    let selected = draft.selected;
    let Some(row) = draft
        .rows
        .get_mut(selected)
        .filter(|r| r.text.boundary_width.is_some())
    else {
        return;
    };
    ui.add_space(6.0);
    ui.label(t!("Value:"));
    let id = egui::Id::unique(("attribute_editor_lines", selected));
    let width = ui.available_width();
    let edited = field_text_edit::show_lines(ui, theme, id, &mut row.runs, width);
    if edited.caret.is_some() {
        draft.caret = edited.caret;
    }
}
