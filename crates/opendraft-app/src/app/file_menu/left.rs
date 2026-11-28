//! The left column of the File menu: the file commands, and the application
//! commands at its foot.

use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, FontId, Rect, Sense, Stroke};
use eframe::egui::{StrokeKind, Ui};
use opendraft_ui::{icon_set, icons, Theme};

use super::{
    Col, Menu, Pane, Pick, View, APP_ROWS, DIVIDER_H, DWELL, ENTRIES, ICON, LEFT_W, PAD, ROW_H,
};

/// How a row looks this frame.
#[derive(Clone, Copy)]
pub(super) struct RowState {
    pub enabled: bool,
    /// Under the pointer, or reached with the arrow keys.
    pub cursor: bool,
    /// Its pane is showing.
    pub owner: bool,
    pub pressed: bool,
    /// Keys moved the cursor last: show the focus ring.
    pub focus: bool,
}

impl RowState {
    pub(super) fn fg(self, t: &Theme) -> Color32 {
        if self.enabled {
            t.colors.text
        } else {
            t.colors.text_disabled
        }
    }

    /// Flat at rest; hover and press as every other control.
    pub(super) fn paint_bg(self, painter: &egui::Painter, rect: Rect, t: &Theme) {
        if !self.enabled {
            return;
        }
        let r = CornerRadius::same(t.radius);
        let c = &t.colors;
        if self.pressed {
            painter.rect_filled(rect, r, c.pressed);
            painter.rect_stroke(
                rect,
                r,
                Stroke::new(1.0_f32, c.border_strong),
                StrokeKind::Inside,
            );
        } else if self.cursor {
            painter.rect_filled(rect, r, c.raised_high);
            painter.rect_stroke(rect, r, Stroke::new(1.0_f32, c.border), StrokeKind::Inside);
        }
    }
}

/// The ring a key-reached row shows.
pub(super) fn ring(painter: &egui::Painter, rect: Rect, t: &Theme) {
    painter.rect_stroke(
        rect.shrink(1.0),
        CornerRadius::same(t.radius),
        Stroke::new(2.0_f32, t.colors.accent_text),
        StrokeKind::Inside,
    );
}

impl Menu<'_> {
    pub(super) fn left(&self, ui: &mut Ui, view: &mut View, out: &mut Vec<Pick>, height: f32) {
        ui.vertical(|ui| {
            ui.set_width(LEFT_W);
            ui.set_height(height);
            ui.add_space(PAD);
            let now = ui.input(|i| i.time);
            let moved = ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO);
            let mut hovered_any = false;
            for (i, entry) in ENTRIES.iter().enumerate() {
                if i == APP_ROWS {
                    // The application commands sit at the foot of the column.
                    let used = PAD + ROW_H * APP_ROWS as f32;
                    let foot = ROW_H * (ENTRIES.len() - APP_ROWS) as f32 + PAD;
                    let gap = (height - used - foot).max(DIVIDER_H);
                    let (rect, _) = ui.allocate_exact_size(vec2(LEFT_W, gap), Sense::hover());
                    let y = rect.bottom() - DIVIDER_H / 2.0;
                    ui.painter().hline(
                        rect.x_range().shrink(PAD + 6.0),
                        y,
                        Stroke::new(1.0_f32, self.theme.colors.border),
                    );
                }
                let enabled = self.entry_enabled(entry);
                let sense = if enabled {
                    Sense::click()
                } else {
                    Sense::hover()
                };
                let (rect, resp) = ui.allocate_exact_size(vec2(LEFT_W, ROW_H), sense);
                if enabled && resp.hovered() {
                    hovered_any = true;
                    if moved {
                        view.cursor = Some((Col::Left, i));
                        view.keyboard = false;
                    }
                    // Once the keys have moved on, a pointer left resting on a row
                    // must not pull the pane back to it.
                    if !view.keyboard {
                        self.dwell(ui, view, i, now);
                    }
                }
                let row = RowState {
                    enabled,
                    cursor: view.cursor == Some((Col::Left, i)),
                    owner: view.pane == i,
                    pressed: resp.is_pointer_button_down_on(),
                    focus: view.keyboard,
                };
                self.paint_left(ui, rect, i, row);
                if resp.clicked() {
                    let on_arrow = resp
                        .interact_pointer_pos()
                        .is_some_and(|p| p.x > rect.right() - 28.0);
                    if on_arrow && matches!(entry.pane, Pane::Choices(_) | Pane::New) {
                        view.pane = i;
                    } else {
                        self.run_row(view, i, out);
                    }
                }
            }
            if !hovered_any && moved && !view.keyboard {
                if let Some((Col::Left, _)) = view.cursor {
                    view.cursor = None;
                }
                view.dwell = None;
            }
        });
    }

    /// The pointer rests on row `i`: after a moment its pane opens.
    fn dwell(&self, ui: &Ui, view: &mut View, i: usize, now: f64) {
        if !ENTRIES[i].opens_pane() || view.pane == i {
            view.dwell = None;
            return;
        }
        match view.dwell {
            Some((j, since)) if j == i => {
                if now - since >= DWELL {
                    view.pane = i;
                    view.dwell = None;
                } else {
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_secs_f64(DWELL));
                }
            }
            _ => {
                view.dwell = Some((i, now));
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs_f64(DWELL));
            }
        }
    }

    fn paint_left(&self, ui: &Ui, rect: Rect, i: usize, row: RowState) {
        let entry = &ENTRIES[i];
        let t = self.theme;
        let c = &t.colors;
        let painter = ui.painter();
        let r = t.radius;
        // The pane's row runs to the pane and takes its tone; others are inset.
        let inset = rect.shrink2(vec2(PAD, 1.0));
        if row.owner && row.enabled {
            let joined = inset.with_max_x(rect.right());
            let corners = CornerRadius {
                nw: r,
                sw: r,
                ne: 0,
                se: 0,
            };
            let fill = if row.pressed { c.pressed } else { c.raised };
            painter.rect_filled(joined, corners, fill);
            // A short bar marks whose pane is showing.
            let bar =
                Rect::from_center_size(pos2(inset.left() + 1.5, inset.center().y), vec2(3.0, 16.0));
            painter.rect_filled(bar, CornerRadius::same(2), c.text_weak);
        } else {
            row.paint_bg(painter, inset, t);
        }
        if row.cursor && row.focus && row.enabled {
            ring(painter, inset, t);
        }
        let colour = row.fg(t);
        let cy = rect.center().y;
        icon_set::paint(
            painter,
            pos2(inset.left() + 14.0 + ICON / 2.0, cy),
            Align2::CENTER_CENTER,
            entry.icon,
            ICON,
            colour,
        );
        painter.text(
            pos2(inset.left() + 14.0 + ICON + 10.0, cy),
            Align2::LEFT_CENTER,
            self.label_of(entry),
            FontId::proportional(t.font_size_body),
            colour,
        );
        let weak = if row.enabled { c.text_weak } else { colour };
        let mut right = inset.right() - 10.0;
        if matches!(entry.pane, Pane::Choices(_) | Pane::New) {
            icon_set::paint(
                painter,
                pos2(right - 5.0, cy),
                Align2::CENTER_CENTER,
                icons::FILE_MENU_CHEVRON,
                12.0,
                weak,
            );
            right -= 16.0;
        }
        if let Some(keys) = entry
            .run
            .and_then(|id| self.registry.get(id))
            .and_then(|c| c.shortcut)
        {
            painter.text(
                pos2(right, cy),
                Align2::RIGHT_CENTER,
                keys,
                FontId::proportional(t.font_size_small),
                weak,
            );
        }
    }
}
