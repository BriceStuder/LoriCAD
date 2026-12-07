//! Moving around the Model tab: the zoom and twist requests of commands,
//! Ctrl+middle-drag turning, middle-drag panning and the editor's pan.
//! (A layout's sheet and viewports have `View::navigate_layout`.)

use egui::{PointerButton, Rect, Response, Ui};
use loricad_core::{Bounds, Document};

use super::{Request, View};

impl View {
    pub(super) fn navigate_model(
        &mut self,
        ui: &Ui,
        response: &Response,
        rect: Rect,
        document: &Document,
    ) {
        match self.request.take() {
            Some(Request::Extents) => {
                self.camera.fit(document.bounds(), rect);
            }
            Some(Request::Window(a, b)) => {
                self.camera.show_window(Bounds::from_points(a, b), rect);
            }
            Some(Request::Twist(twist, fit)) => {
                self.camera.set_twist(twist);
                if fit {
                    self.camera.fit(document.bounds(), rect);
                }
            }
            None => {}
        }
        if let Some(twist) = self.twist_by_drag(ui, response, rect.center()) {
            self.camera.set_twist(twist);
        } else if response.dragged_by(PointerButton::Middle) {
            self.camera.pan_by_pixels(response.drag_delta());
        } else {
            self.pan_through_editor(ui, rect);
        }
    }
}
