//! The right-hand pane of the File menu: the recent drawings, or the choices
//! under the row whose pane is showing.

use std::path::Path;

use eframe::egui::{self, pos2, vec2, Align2, CornerRadius, FontId, Response, Sense, Ui};
use opendraft_ui::i18n::tr;
use opendraft_ui::{icon_set, icons, key};

use super::left::{ring, RowState};
use super::{
    Col, Item, Menu, Pane, Pick, View, CHOICE_H, ENTRIES, HEAD_H, ICON, PAD, PANE_W, RECENT_H,
};

impl Menu<'_> {
    pub(super) fn pane(
        &self,
        ui: &mut Ui,
        view: &mut View,
        out: &mut Vec<Pick>,
        height: f32,
        radius: u8,
    ) {
        let t = self.theme;
        let c = &t.colors;
        ui.vertical(|ui| {
            ui.set_width(PANE_W);
            ui.set_height(height);
            let r = radius - 1;
            let bg = egui::Rect::from_min_size(ui.cursor().min, vec2(PANE_W, height));
            ui.painter().rect_filled(
                bg,
                CornerRadius {
                    nw: 0,
                    sw: 0,
                    ne: r,
                    se: r,
                },
                c.raised,
            );
            let entry = &ENTRIES[view.pane];
            let (head, _) = ui.allocate_exact_size(vec2(PANE_W, HEAD_H), Sense::hover());
            ui.painter().text(
                pos2(head.left() + 16.0, head.center().y + 2.0),
                Align2::LEFT_CENTER,
                tr(entry.heading).to_uppercase(),
                FontId::proportional(t.font_size_small),
                c.text_weak,
            );
            let room = height - HEAD_H - PAD;
            let recent = self.recent();
            match entry.pane {
                Pane::Recent if recent.is_empty() => self.no_recent(ui, height - HEAD_H),
                Pane::Recent => {
                    egui::ScrollArea::vertical()
                        .id_salt("file-menu-recent")
                        .max_height(room)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                            for (j, path) in recent.iter().enumerate() {
                                if self.recent_row(ui, view, j, path).clicked() {
                                    out.push(Pick::Recent(j));
                                }
                            }
                        });
                }
                Pane::New | Pane::Choices(_) => {
                    egui::ScrollArea::vertical()
                        .id_salt("file-menu-choices")
                        .max_height(room)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                            for (j, item) in self.items(view.pane).into_iter().enumerate() {
                                let resp = self.choice_row(ui, view, j, &item);
                                if resp.clicked() && item.enabled {
                                    out.push(item.pick);
                                }
                            }
                        });
                }
                Pane::Keep => {}
            }
        });
    }

    /// Set the cursor from the pointer, and work out how a pane row looks.
    fn pane_row_state(
        &self,
        ui: &Ui,
        view: &mut View,
        j: usize,
        resp: &Response,
        enabled: bool,
    ) -> RowState {
        let moved = ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO);
        if enabled && resp.hovered() && moved {
            view.cursor = Some((Col::Pane, j));
            view.keyboard = false;
        } else if moved && !view.keyboard && view.cursor == Some((Col::Pane, j)) && !resp.hovered()
        {
            view.cursor = None;
        }
        RowState {
            enabled,
            cursor: view.cursor == Some((Col::Pane, j)),
            owner: false,
            pressed: resp.is_pointer_button_down_on(),
            focus: view.keyboard,
        }
    }

    fn recent_row(&self, ui: &mut Ui, view: &mut View, j: usize, path: &Path) -> Response {
        let t = self.theme;
        let c = &t.colors;
        let (rect, resp) = ui.allocate_exact_size(vec2(PANE_W, RECENT_H), Sense::click());
        let row = self.pane_row_state(ui, view, j, &resp, true);
        let inset = rect.shrink2(vec2(PAD + 2.0, 1.0));
        let painter = ui.painter();
        row.paint_bg(painter, inset, t);
        if row.cursor && row.focus {
            ring(painter, inset, t);
        }
        let name = path.file_name().map_or_else(
            || path.to_string_lossy().into_owned(),
            |f| f.to_string_lossy().into_owned(),
        );
        let folder = path
            .parent()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        let is_open = self
            .state
            .docs
            .iter()
            .any(|d| d.path.as_deref() == Some(path));
        // 1 to 9, then 0: the key that opens it.
        if j < 10 {
            painter.text(
                pos2(inset.left() + 12.0, inset.center().y),
                Align2::CENTER_CENTER,
                ((j + 1) % 10).to_string(),
                FontId::proportional(t.font_size_small),
                c.text_weak,
            );
        }
        let x = inset.left() + 26.0;
        icon_set::paint(
            painter,
            pos2(x + ICON / 2.0, inset.center().y),
            Align2::CENTER_CENTER,
            icons::FILE_MENU_RECENT_FILE,
            ICON + 2.0,
            c.text_weak,
        );
        let text_x = x + ICON + 10.0;
        let tag = tr(key!("Open")).into_owned();
        let tag_w = if is_open { 40.0 } else { 0.0 };
        let room = inset.right() - 10.0 - tag_w - text_x;
        painter.text(
            pos2(text_x, inset.top() + 13.0),
            Align2::LEFT_CENTER,
            fit(ui, &name, t.font_size_body, room, false),
            FontId::proportional(t.font_size_body),
            c.text,
        );
        painter.text(
            pos2(text_x, inset.top() + 28.0),
            Align2::LEFT_CENTER,
            fit(ui, &folder, t.font_size_small, room, true),
            FontId::proportional(t.font_size_small),
            c.text_weak,
        );
        if is_open {
            painter.text(
                pos2(inset.right() - 10.0, inset.center().y),
                Align2::RIGHT_CENTER,
                tag,
                FontId::proportional(t.font_size_small),
                c.text_weak,
            );
        }
        let tip = if is_open {
            format!(
                "{}\n{}",
                path.display(),
                tr(key!("Already open: switches to it"))
            )
        } else {
            path.display().to_string()
        };
        resp.on_hover_text(tip)
    }

    fn choice_row(&self, ui: &mut Ui, view: &mut View, j: usize, item: &Item) -> Response {
        let t = self.theme;
        let c = &t.colors;
        let sense = if item.enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, resp) = ui.allocate_exact_size(vec2(PANE_W, CHOICE_H), sense);
        let row = self.pane_row_state(ui, view, j, &resp, item.enabled);
        let inset = rect.shrink2(vec2(PAD + 2.0, 1.0));
        let painter = ui.painter();
        row.paint_bg(painter, inset, t);
        if row.cursor && row.focus && item.enabled {
            ring(painter, inset, t);
        }
        let colour = row.fg(t);
        icon_set::paint(
            painter,
            pos2(inset.left() + 22.0, inset.center().y),
            Align2::CENTER_CENTER,
            item.icon,
            22.0,
            colour,
        );
        let x = inset.left() + 46.0;
        let weak = if item.enabled { c.text_weak } else { colour };
        let room = inset.right() - 10.0 - x;
        painter.text(
            pos2(x, inset.top() + 16.0),
            Align2::LEFT_CENTER,
            fit(ui, &item.label, t.font_size_body, room - 70.0, false),
            FontId::proportional(t.font_size_body),
            colour,
        );
        painter.text(
            pos2(x, inset.top() + 33.0),
            Align2::LEFT_CENTER,
            fit(ui, &item.detail, t.font_size_small, room, false),
            FontId::proportional(t.font_size_small),
            weak,
        );
        if let Some(keys) = item.shortcut {
            painter.text(
                pos2(inset.right() - 10.0, inset.top() + 16.0),
                Align2::RIGHT_CENTER,
                keys,
                FontId::proportional(t.font_size_small),
                weak,
            );
        }
        if item.enabled {
            resp
        } else {
            resp.on_hover_text(tr(key!("Needs an open drawing")))
        }
    }

    /// The pane when nothing has been opened or saved yet.
    fn no_recent(&self, ui: &mut Ui, height: f32) {
        let t = self.theme;
        let c = &t.colors;
        let (rect, _) = ui.allocate_exact_size(vec2(PANE_W, height), Sense::hover());
        let at = pos2(rect.center().x, rect.top() + (height * 0.4).min(110.0));
        let painter = ui.painter();
        icon_set::paint(
            painter,
            at,
            Align2::CENTER_CENTER,
            icons::FILE_MENU_NO_RECENT,
            28.0,
            c.text_weak,
        );
        painter.text(
            at + vec2(0.0, 32.0),
            Align2::CENTER_CENTER,
            tr(key!("No recent drawings")),
            FontId::proportional(t.font_size_body),
            c.text,
        );
        painter.text(
            at + vec2(0.0, 50.0),
            Align2::CENTER_CENTER,
            tr(key!("Drawings you open or save appear here.")),
            FontId::proportional(t.font_size_small),
            c.text_weak,
        );
    }
}

/// `text` cut to fit `width` with an ellipsis: at the start for a folder (the
/// end of a path is the telling part), else at the end.
fn fit(ui: &Ui, text: &str, size: f32, width: f32, keep_end: bool) -> String {
    let w = |s: &str| {
        ui.painter()
            .layout_no_wrap(
                s.to_owned(),
                FontId::proportional(size),
                egui::Color32::WHITE,
            )
            .size()
            .x
    };
    if text.is_empty() || w(text) <= width {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let cut = |k: usize| -> String {
        if keep_end {
            std::iter::once('\u{2026}')
                .chain(chars[k..].iter().copied())
                .collect()
        } else {
            chars[..chars.len() - k]
                .iter()
                .copied()
                .chain(std::iter::once('\u{2026}'))
                .collect()
        }
    };
    // The fewest characters to drop: the width falls as more are dropped.
    let (mut lo, mut hi) = (1, chars.len());
    while lo < hi {
        let mid = (lo + hi) / 2;
        if w(&cut(mid)) <= width {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    cut(lo)
}
