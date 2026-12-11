//! A button that opens a window of the system (a file dialog, say). A dialog
//! shown in its own OS window is kept above the main one, so it would cover
//! that window; this button lets the dialog windows down first.

use egui::Ui;

use crate::Theme;

/// Where a click on one such button has got to: let down, waited one pass,
/// then the system window opened.
#[derive(Clone, Copy)]
enum Step {
    Clicked,
    Down,
    Opened,
}

fn down_id() -> egui::Id {
    egui::Id::unique("dialogs_let_down")
}

/// Whether the dialog windows are let down for a system window just now.
pub(super) fn let_down(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(down_id())).unwrap_or(false)
}

/// A secondary button whose click opens a system window: `true` when it is
/// time to open it. With dialogs in their own windows, that is two passes
/// after the click, once the dialog windows are no longer above the others
/// (a window level changes only between passes, and the system window blocks
/// the pass that opens it); they are raised again once it is closed.
pub fn file_button(ui: &mut Ui, theme: &Theme, text: &str) -> bool {
    let response = super::secondary_button(ui, theme, text);
    let ctx = ui.ctx().clone();
    if !super::dialog_window::viewport_mode(&ctx) {
        return response.clicked();
    }
    let key = response.id.with("file_button_step");
    let step = ctx.data(|d| d.get_temp::<Step>(key));
    let next = match (step, response.clicked()) {
        (None, true) => Some(Step::Clicked),
        (Some(Step::Clicked), _) => Some(Step::Down),
        (Some(Step::Down), _) => Some(Step::Opened),
        (Some(Step::Opened), _) | (None, false) => None,
    };
    ctx.data_mut(|d| {
        match next {
            Some(step) => {
                d.insert_temp(key, step);
            }
            None => d.remove::<Step>(key),
        }
        if next.is_some() || step.is_some() {
            d.insert_temp(down_id(), next.is_some());
        }
    });
    if next.is_some() {
        ctx.request_repaint();
    }
    matches!(next, Some(Step::Opened))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pass(ctx: &egui::Context, theme: &Theme, events: Vec<egui::Event>) -> (bool, egui::Rect) {
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(400.0, 300.0),
            )),
            events,
            ..Default::default()
        };
        let mut out = (false, egui::Rect::NOTHING);
        ctx.run_ui(raw, |ui| {
            let open = file_button(ui, theme, "Browse...");
            out = (open, ui.min_rect());
        })
        .drop_without_applying_deltas();
        out
    }

    fn press(at: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    #[test]
    fn with_dialogs_in_windows_the_file_dialog_waits_until_they_are_let_down() {
        let ctx = egui::Context::default();
        let theme = Theme::default();
        theme.apply(&ctx);
        super::super::set_dialogs_in_windows(&ctx, true);
        let (_, rect) = pass(&ctx, &theme, vec![]);
        let at = rect.center();
        pass(
            &ctx,
            &theme,
            vec![egui::Event::PointerMoved(at), press(at, true)],
        );
        // The click: the dialogs are let down, the file dialog not opened yet.
        let (open, _) = pass(&ctx, &theme, vec![press(at, false)]);
        assert!(!open);
        assert!(let_down(&ctx));
        // One pass for the window level to change.
        let (open, _) = pass(&ctx, &theme, vec![]);
        assert!(!open);
        assert!(let_down(&ctx));
        let (open, _) = pass(&ctx, &theme, vec![]);
        assert!(open, "the file dialog opens on the third pass");
        // Once it is closed, the dialogs are raised again.
        let (open, _) = pass(&ctx, &theme, vec![]);
        assert!(!open);
        assert!(!let_down(&ctx));
    }

    #[test]
    fn with_dialogs_inside_the_main_window_the_click_opens_it_at_once() {
        let ctx = egui::Context::default();
        let theme = Theme::default();
        theme.apply(&ctx);
        let (_, rect) = pass(&ctx, &theme, vec![]);
        let at = rect.center();
        pass(
            &ctx,
            &theme,
            vec![egui::Event::PointerMoved(at), press(at, true)],
        );
        let (open, _) = pass(&ctx, &theme, vec![press(at, false)]);
        assert!(open);
        assert!(!let_down(&ctx));
    }
}
