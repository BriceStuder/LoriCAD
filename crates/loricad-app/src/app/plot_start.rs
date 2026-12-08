//! Starting a plot from the Plot dialog.
//!
//! A dialog in its own window is kept above the main window, so a file
//! dialog opened while it is still there comes up behind it. When Plot is
//! clicked, the Plot dialog is left out of one frame, so its window is gone
//! (and the main window drawn without it) before the plot asks for the file.

use eframe::egui;

use super::LoriCADApp;

/// Set while a Plot click waits for the dialog to be gone: `false` on the
/// frame of the click, `true` once a frame has been drawn without it.
fn starting_id() -> egui::Id {
    egui::Id::unique("plot_dialog_starting")
}

/// Plot was clicked: start the plot once the dialog is gone.
pub(super) fn clicked(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(starting_id(), false));
    ctx.request_repaint();
}

/// The dialog was closed: nothing waits to start.
pub(super) fn forget(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove::<bool>(starting_id()));
}

impl LoriCADApp {
    /// Whether the Plot dialog is left out of this frame because a plot is
    /// starting. The plot starts on the frame after the first one drawn
    /// without the dialog; the dialog comes back if it does not start (the
    /// file dialog cancelled, an error).
    pub(super) fn plot_starting(&mut self, ctx: &egui::Context) -> bool {
        let Some(hidden) = ctx.data(|d| d.get_temp::<bool>(starting_id())) else {
            return false;
        };
        if hidden {
            forget(ctx);
            self.state.plot_dialog_run();
        } else {
            ctx.data_mut(|d| d.insert_temp(starting_id(), true));
        }
        ctx.request_repaint();
        true
    }
}
