//! The File menu's keys, and what a picked row does.

use eframe::egui::{self, Key, Modifiers};

use super::entries::{Pane, ENTRIES};
use super::{Col, Menu, Pick, View};
use loricad_ui::icons;

impl Menu<'_> {
    pub(super) fn keys(&self, ctx: &egui::Context, view: &mut View, out: &mut Vec<Pick>) {
        let press = |key| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key));
        if press(Key::Escape) {
            out.push(Pick::Close);
            return;
        }
        let digits = [
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::Num6,
            Key::Num7,
            Key::Num8,
            Key::Num9,
            Key::Num0,
        ];
        let shown = self.recent().len();
        for (n, key) in digits.into_iter().enumerate() {
            if press(key) && n < shown {
                out.push(Pick::Recent(n));
                return;
            }
        }
        let down = press(Key::ArrowDown);
        let up = press(Key::ArrowUp);
        let right = press(Key::ArrowRight);
        let left = press(Key::ArrowLeft);
        let enter = press(Key::Enter) | press(Key::Space);
        if !(down || up || right || left || enter) {
            return;
        }
        view.keyboard = true;
        let col = view.cursor.map_or(Col::Left, |(c, _)| c);
        let at = view.cursor.map(|(_, i)| i);
        if down || up {
            if let Some(i) = step(&self.enabled(col, view.pane), at, down) {
                view.cursor = Some((col, i));
                if col == Col::Left && ENTRIES[i].opens_pane() {
                    view.pane = i;
                }
            }
        } else if right {
            if let Some((Col::Left, i)) = view.cursor {
                if ENTRIES[i].opens_pane() {
                    view.pane = i;
                }
            }
            if let Some(j) = step(&self.enabled(Col::Pane, view.pane), None, true) {
                view.cursor = Some((Col::Pane, j));
            }
        } else if left {
            view.cursor = Some((Col::Left, view.pane));
        } else if enter {
            match view.cursor {
                Some((Col::Left, i)) => self.run_row(view, i, out),
                Some((Col::Pane, j)) => self.run_choice(view.pane, j, out),
                None => {}
            }
        }
    }

    /// A left row was picked: run it, or with nothing to run, open its pane.
    pub(super) fn run_row(&self, view: &mut View, i: usize, out: &mut Vec<Pick>) {
        match ENTRIES[i].run {
            Some(id) if self.command_enabled(id) => out.push(Pick::Command(id)),
            Some(_) => {}
            None => {
                view.pane = i;
                let first = step(&self.enabled(Col::Pane, i), None, true);
                if view.keyboard {
                    view.cursor = first.map(|j| (Col::Pane, j));
                }
            }
        }
    }

    pub(super) fn run_choice(&self, pane: usize, j: usize, out: &mut Vec<Pick>) {
        if ENTRIES[pane].pane == Pane::Recent {
            if j < self.recent().len() {
                out.push(Pick::Recent(j));
            }
            return;
        }
        if let Some(item) = self.items(pane).into_iter().nth(j).filter(|i| i.enabled) {
            out.push(item.pick);
        }
    }
}

/// The icon of a command offered in a pane.
pub(super) fn icon_of(id: &str) -> char {
    match id {
        "file.new" => icons::FILE_MENU_NEW_DRAWING,
        "file.save_as" => icons::FILE_MENU_SAVE_AS,
        "file.save_template" => icons::HOME_TEMPLATE,
        "file.export_dxf" | "file.export_dxf_r12" => icons::FILE_MENU_EXPORT_DXF,
        "file.plot" => icons::FILE_PLOT,
        "file.plot_preview" => icons::FILE_MENU_PLOT_PREVIEW,
        "layout.page_setup" => icons::FILE_MENU_PAGE_SETUP,
        _ => icons::FILE_NEW,
    }
}

/// The next row that can take the cursor, wrapping; from `None`, the first (or
/// the last, going up).
pub(super) fn step(enabled: &[bool], from: Option<usize>, down: bool) -> Option<usize> {
    let n = enabled.len();
    let mut i = match from {
        Some(i) => i.min(n.checked_sub(1)?),
        None if down => n.checked_sub(1)?,
        None => 0,
    };
    for _ in 0..n {
        i = if down { (i + 1) % n } else { (i + n - 1) % n };
        if enabled[i] {
            return Some(i);
        }
    }
    None
}
