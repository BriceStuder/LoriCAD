//! The columns of the Attribute Editor's list: Tag, Prompt and Value, then
//! a narrow one for each row's field button. Tag and Prompt are shares of
//! the room the text columns have, so a dialog made wider shows more of
//! each; the line at their right edge in the header is dragged to resize
//! them (Value gives or takes the difference) or double-clicked to fit the
//! column to its widest entry. The shares are kept between runs.

use eframe::egui::{self, CursorIcon, Rect, Sense, Stroke, Ui};
use loricad_ui::Theme;

/// The field button's column.
pub(super) const ICON: f32 = 28.0;
/// No text column narrower than this.
const MIN: f32 = 48.0;
const DEFAULT: [f32; 2] = [0.26, 0.32];
/// How wide the grabbable strip around a column's edge is.
const GRIP: f32 = 8.0;

fn key() -> egui::Id {
    egui::Id::unique("attribute_editor_column_shares")
}

/// The shares of Tag and Prompt last given, or the defaults.
pub(super) fn load(ctx: &egui::Context) -> [f32; 2] {
    ctx.data_mut(|d| d.get_persisted(key())).unwrap_or(DEFAULT)
}

/// The four cells of `row`: Tag, Prompt, Value and the field button.
pub(super) fn cells(row: Rect, shares: [f32; 2]) -> [Rect; 4] {
    let text = (row.width() - ICON).max(0.0);
    let x1 = row.left() + text * shares[0];
    let x2 = x1 + text * shares[1];
    let x3 = row.right() - ICON;
    let cell = |a: f32, b: f32| Rect::from_x_y_ranges(a..=b, row.y_range());
    [
        cell(row.left(), x1),
        cell(x1, x2),
        cell(x2, x3),
        cell(x3, row.right()),
    ]
}

/// `shares` with column `k` (0 Tag, 1 Prompt) made `width` wide out of the
/// `text` the text columns share, Value giving or taking the difference:
/// none of the three narrower than the minimum.
fn resized(shares: [f32; 2], k: usize, width: f32, text: f32) -> [f32; 2] {
    let text = text.max(1.0);
    let mut px = [shares[0] * text, shares[1] * text];
    let most = (text - px[1 - k] - MIN).max(MIN);
    px[k] = width.clamp(MIN, most);
    [px[0] / text, px[1] / text]
}

/// The lines between Tag, Prompt and Value in the header `head`, which
/// resize the column at their left. `widest(k)` is the width column `k`'s
/// widest entry needs. Returns the new shares, which are kept, when they
/// changed.
pub(super) fn handles(
    ui: &Ui,
    theme: &Theme,
    head: Rect,
    shares: [f32; 2],
    widest: impl Fn(usize) -> f32,
) -> Option<[f32; 2]> {
    let cells = cells(head, shares);
    let text = head.width() - ICON;
    let mut changed = None;
    for (k, cell) in cells.iter().take(2).enumerate() {
        let x = cell.right();
        let strip = Rect::from_x_y_ranges(x - GRIP / 2.0..=x + GRIP / 2.0, head.y_range());
        let id = ui.scope_id().with(("attribute_editor_column_edge", k));
        let response = ui.interact(strip, id, Sense::click_and_drag());
        let active = response.hovered() || response.dragged();
        if active {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        }
        let colour = if active {
            theme.colors.text_weak
        } else {
            theme.colors.border
        };
        ui.painter()
            .vline(x, head.y_range().shrink(4.0), Stroke::new(1.0, colour));
        if response.double_clicked() {
            changed = Some(resized(shares, k, widest(k), text));
        } else if response.dragged() {
            let width = cell.width() + response.drag_delta().x;
            changed = Some(resized(shares, k, width, text));
        }
    }
    let changed = changed.filter(|now| *now != shares)?;
    ui.ctx().data_mut(|d| d.insert_persisted(key(), changed));
    Some(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_column_made_wider_takes_from_value_and_keeps_every_column_usable() {
        let wider = resized(DEFAULT, 0, 200.0, 400.0);
        assert!((wider[0] * 400.0 - 200.0).abs() < 1e-3);
        assert_eq!(wider[1], DEFAULT[1]);
        // Never so wide that Value goes under the minimum, nor under it itself.
        let widest = resized(DEFAULT, 0, 1000.0, 400.0);
        assert!(((1.0 - widest[0] - widest[1]) * 400.0 - MIN).abs() < 1e-3);
        let narrowest = resized(DEFAULT, 1, 0.0, 400.0);
        assert!((narrowest[1] * 400.0 - MIN).abs() < 1e-3);
    }

    #[test]
    fn the_cells_cover_the_row_with_the_button_at_the_right() {
        let row = Rect::from_min_size(egui::pos2(10.0, 0.0), egui::vec2(428.0, 24.0));
        let [tag, prompt, value, field] = cells(row, DEFAULT);
        assert_eq!(tag.left(), 10.0);
        assert_eq!(tag.right(), prompt.left());
        assert_eq!(prompt.right(), value.left());
        assert_eq!(value.right(), field.left());
        assert_eq!(field.width(), ICON);
        assert_eq!(field.right(), row.right());
    }
}
