//! The Model and layout tabs under the drawing, as in AutoCAD. Reports what
//! was clicked; the application state switches spaces. A layout tab dragged
//! along the bar moves there, or is copied there with Ctrl held.

use eframe::egui::{self, Rect, Response, Sense, Ui};
use loricad_canvas::Space;
use loricad_core::{Document, LayoutId};
use loricad_ui::Theme;
use rust_i18n::t;

/// Height of a tab, smaller than other controls to keep the bar thin.
pub const TAB_HEIGHT: f32 = 20.0;

/// Space either side of a tab's name.
const TAB_PAD_X: f32 = 8.0;

/// Space between two tabs.
const TAB_GAP: f32 = 2.0;

/// What the user asked for with the tabs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabAction {
    Model,
    Layout(LayoutId),
    New,
    PageSetup(LayoutId),
    Copy(LayoutId),
    Delete(LayoutId),
    /// Dragged into a gap between tabs (see `layout_reorder`).
    MoveTo(LayoutId, usize),
    /// Dragged with Ctrl: a copy goes into the gap.
    CopyTo(LayoutId, usize),
}

/// The gap a drop at `x` falls in: how many tab middles lie left of it.
fn drop_gap(tabs: &[Rect], x: f32) -> usize {
    tabs.iter().filter(|r| r.center().x < x).count()
}

/// What a drag of tab `from` ends in: nothing when let go over the tab
/// itself or in a gap beside it (the order would not change), else a move,
/// or a copy with Ctrl.
fn drop_action(
    tabs: &[(LayoutId, Rect)],
    from: usize,
    at: egui::Pos2,
    copy: bool,
) -> Option<TabAction> {
    let (id, own) = *tabs.get(from)?;
    if own.x_range().contains(at.x) {
        return None;
    }
    let rects: Vec<Rect> = tabs.iter().map(|(_, r)| *r).collect();
    let gap = drop_gap(&rects, at.x);
    if copy {
        Some(TabAction::CopyTo(id, gap))
    } else if gap == from || gap == from + 1 {
        None
    } else {
        Some(TabAction::MoveTo(id, gap))
    }
}

/// While a tab is dragged, a bar marks the gap it would land in.
fn paint_drop(
    ui: &Ui,
    theme: &Theme,
    tabs: &[(LayoutId, Rect)],
    from: usize,
    at: egui::Pos2,
    copy: bool,
) {
    let Some(TabAction::MoveTo(_, gap) | TabAction::CopyTo(_, gap)) =
        drop_action(tabs, from, at, copy)
    else {
        return;
    };
    let x = match gap {
        0 => tabs[0].1.left() - TAB_GAP / 2.0,
        n => tabs[n - 1].1.right() + TAB_GAP / 2.0,
    };
    let y = tabs[0].1.y_range();
    let stroke = egui::Stroke::new(2.0_f32, theme.colors.accent);
    ui.painter().vline(x, y, stroke);
}

/// Fill of the bar the tabs sit on: the panels' tone.
pub fn bar_fill(theme: &Theme) -> egui::Color32 {
    theme.colors.panel_bg
}

/// The line along the top of the bar that parts it from the panels above.
pub fn paint_bar_line(painter: &egui::Painter, theme: &Theme, bar: Rect) {
    let stroke = egui::Stroke::new(1.0_f32, theme.colors.border);
    painter.hline(bar.x_range(), bar.top() + 0.5, stroke);
}

/// The ghost of a dragged tab: a see-through copy of it that follows the
/// pointer along the bar, framed in the accent colour, with a `+` badge
/// when Ctrl makes the drop a copy. The cursor says move or copy too.
fn paint_ghost(ui: &Ui, theme: &Theme, own: Rect, text: &str, copy: bool) {
    let (at, origin) = ui.input(|i| (i.pointer.latest_pos(), i.pointer.press_origin()));
    let (Some(at), Some(origin)) = (at, origin) else {
        return;
    };
    let cursor = if copy {
        egui::CursorIcon::Copy
    } else {
        egui::CursorIcon::Grabbing
    };
    ui.ctx().set_cursor_icon(cursor);
    let colors = &theme.colors;
    let rect = own.translate(egui::vec2(at.x - origin.x, 0.0));
    let layer = egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("layout_tab_ghost"));
    let painter = ui.ctx().layer_painter(layer);
    painter.rect(
        rect,
        theme.radius,
        colors.raised_high.gamma_multiply(0.75),
        egui::Stroke::new(1.0_f32, colors.accent),
        egui::StrokeKind::Inside,
    );
    let font = egui::FontId::proportional(theme.font_size_body);
    let galley = painter.layout_no_wrap(text.to_owned(), font, colors.text);
    painter.galley(rect.center() - galley.size() / 2.0, galley, colors.text);
    if copy {
        let centre = egui::pos2(rect.right() - 1.0, rect.top() + 2.0);
        painter.circle_filled(centre, 5.5, colors.accent);
        let stroke = egui::Stroke::new(1.5_f32, colors.accent_text);
        painter.hline((centre.x - 3.0)..=(centre.x + 3.0), centre.y, stroke);
        painter.vline(centre.x, (centre.y - 3.0)..=(centre.y + 3.0), stroke);
    }
}

/// Where a tab being moved (not copied) came from: a dashed outline.
fn paint_hole(ui: &Ui, theme: &Theme, rect: Rect) {
    let r = rect.shrink(0.5);
    let corners = [
        r.left_top(),
        r.right_top(),
        r.right_bottom(),
        r.left_bottom(),
        r.left_top(),
    ];
    let stroke = egui::Stroke::new(1.0_f32, theme.colors.text_weak);
    ui.painter()
        .extend(egui::Shape::dashed_line(&corners, stroke, 3.0, 2.0));
}

/// One tab: flat, its name weak until hovered; the active tab sits on a
/// fill lighter than the bar. A layout tab (`drag`) can be dragged; while
/// it is moved only its dashed outline stays in place.
fn tab(ui: &mut Ui, theme: &Theme, text: &str, active: bool, drag: bool) -> Response {
    let colors = &theme.colors;
    let font = egui::FontId::proportional(theme.font_size_body);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, colors.text);
    let height = ui.available_height().min(TAB_HEIGHT);
    let size = egui::vec2(galley.size().x + 2.0 * TAB_PAD_X, height);
    let sense = if drag {
        Sense::click_and_drag()
    } else {
        Sense::click()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if response.dragged() && !ui.input(|i| i.modifiers.command) {
        paint_hole(ui, theme, rect);
    } else if ui.is_rect_visible(rect) {
        // Only the active tab is filled, two steps lighter than the bar and
        // one darker than the command line's input band above it; hover
        // only brightens a name.
        if active {
            ui.painter()
                .rect_filled(rect, theme.radius, colors.raised_high);
        }
        let color = if active || response.hovered() {
            colors.text
        } else {
            colors.text_weak
        };
        let at = rect.center() - galley.size() / 2.0;
        ui.painter().galley(at, galley, color);
    }
    response
}

pub fn show(ui: &mut Ui, theme: &Theme, document: &Document, space: Space) -> Option<TabAction> {
    let mut action = None;
    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = TAB_GAP;
        if tab(ui, theme, &t!("Model"), space == Space::Model, false).clicked() {
            action = Some(TabAction::Model);
        }
        let mut tabs = Vec::new();
        let (mut dragged, mut dropped) = (None, None);
        for (index, layout) in document.layouts().iter().enumerate() {
            let active = space.layout() == Some(layout.id);
            let response = tab(ui, theme, &layout.name, active, true);
            tabs.push((layout.id, response.rect));
            if response.dragged() {
                dragged = Some(index);
            }
            if response.drag_stopped() {
                dropped = Some(index);
            }
            if response.clicked() {
                action = Some(TabAction::Layout(layout.id));
            }
            response.context_menu(|ui| {
                for (label, act) in [
                    (t!("New layout"), TabAction::New),
                    (t!("Page Setup..."), TabAction::PageSetup(layout.id)),
                    (t!("Copy"), TabAction::Copy(layout.id)),
                    (t!("Delete"), TabAction::Delete(layout.id)),
                ] {
                    if ui.button(label).clicked() {
                        action = Some(act);
                        ui.close();
                    }
                }
            });
        }
        let (copy, at) = ui.input(|i| (i.modifiers.command, i.pointer.latest_pos()));
        if let Some(at) = at {
            if let Some(from) = dragged {
                paint_drop(ui, theme, &tabs, from, at, copy);
                let name = &document.layouts()[from].name;
                paint_ghost(ui, theme, tabs[from].1, name, copy);
            }
            if let Some(from) = dropped {
                action = drop_action(&tabs, from, at, copy).or(action);
            }
        }
        ui.add_space(4.0);
        let new = ui
            .add(
                loricad_ui::icon_set::Icon::new(loricad_ui::icons::LAYOUT_TABS_NEW, 12.0)
                    .toggle(false)
                    .color(theme.colors.text_weak),
            )
            .on_hover_text(t!("New layout"))
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if new.clicked() {
            action = Some(TabAction::New);
        }
    });
    action
}

/// Do what a tab asked for.
pub fn apply(state: &mut crate::state::AppState, action: TabAction) {
    match action {
        TabAction::Model => state.enter_model(),
        TabAction::Layout(id) => state.enter_layout(id),
        TabAction::New => state.new_layout(),
        TabAction::PageSetup(id) => {
            state.enter_layout(id);
            state.open_page_setup();
        }
        TabAction::Copy(id) => state.duplicate_layout(id, None),
        TabAction::Delete(id) => state.delete_layout(id),
        TabAction::MoveTo(id, gap) => state.move_layout(id, gap),
        TabAction::CopyTo(id, gap) => state.duplicate_layout(id, Some(gap)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Three tabs 50 wide with a gap of 2, from x = 100.
    fn tabs() -> Vec<(LayoutId, Rect)> {
        (0..3)
            .map(|i| {
                let left = 100.0 + 52.0 * i as f32;
                let rect = Rect::from_min_max(egui::pos2(left, 0.0), egui::pos2(left + 50.0, 20.0));
                (LayoutId(i + 1), rect)
            })
            .collect()
    }

    #[test]
    fn a_drop_lands_in_the_gap_nearest_the_pointer() {
        let tabs = tabs();
        let at = |x| egui::pos2(x, 10.0);
        assert_eq!(
            drop_action(&tabs, 0, at(190.0), false),
            Some(TabAction::MoveTo(LayoutId(1), 2))
        );
        assert_eq!(
            drop_action(&tabs, 0, at(500.0), false),
            Some(TabAction::MoveTo(LayoutId(1), 3))
        );
        assert_eq!(
            drop_action(&tabs, 2, at(10.0), false),
            Some(TabAction::MoveTo(LayoutId(3), 0))
        );
        assert_eq!(
            drop_action(&tabs, 2, at(160.0), true),
            Some(TabAction::CopyTo(LayoutId(3), 1))
        );
    }

    #[test]
    fn a_drop_on_the_tab_itself_does_nothing() {
        let tabs = tabs();
        assert_eq!(drop_action(&tabs, 1, egui::pos2(170.0, 10.0), false), None);
        assert_eq!(drop_action(&tabs, 1, egui::pos2(170.0, 10.0), true), None);
        // Just past its own edge, still beside it: no move, but a copy.
        assert_eq!(drop_action(&tabs, 1, egui::pos2(205.0, 10.0), false), None);
        assert_eq!(
            drop_action(&tabs, 1, egui::pos2(205.0, 10.0), true),
            Some(TabAction::CopyTo(LayoutId(2), 2))
        );
    }
}
