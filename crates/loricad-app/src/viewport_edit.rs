//! Viewports picked on a layout's sheet, on the app's side: handing them to
//! the running command (`ViewportPicks`, read by `cmd/viewport_frames.rs`)
//! when it starts and whenever a selection prompt is answered, so a viewport
//! clicked at "Select objects" counts too; picking those a selection region
//! covers; and starting the corner grip command (`cmd/viewport_grip_cmd.rs`).

use std::sync::Arc;

use loricad_canvas::{Space, ViewportGrip};

use crate::state::AppState;
use crate::viewport_frames::ViewportPicks;

impl AppState {
    /// Hand the viewports picked on the sheet being worked on to commands.
    pub(crate) fn publish_viewport_picks(&self) {
        let doc = &self.docs[self.active];
        let picks = match doc.view.space() {
            Space::Paper(layout) if !doc.view.selected_viewports().is_empty() => {
                Some((layout, doc.view.selected_viewports().to_vec()))
            }
            _ => None,
        };
        doc.viewport_picks.set(picks);
    }

    /// The shared picks, for a command's `Context`.
    pub(crate) fn viewport_picks(&self) -> Arc<ViewportPicks> {
        Arc::clone(&self.docs[self.active].viewport_picks)
    }
}

impl AppState {
    /// Pick (or, with `remove`, drop) the viewports `region` covers on the
    /// sheet being worked on; how many it covers.
    pub(crate) fn pick_viewports_in(
        &mut self,
        region: &loricad_canvas::Region,
        remove: bool,
    ) -> usize {
        let doc = &mut self.docs[self.active];
        let Space::Paper(layout) = doc.view.space() else {
            return 0;
        };
        let Some(sheet) = doc.session.document().layout(layout) else {
            return 0;
        };
        // A clipped viewport is picked by its outline, an object the region
        // selects like any other (`select_ids`).
        let document = doc.session.document();
        let found: Vec<_> = loricad_canvas::viewports_in(sheet, region)
            .into_iter()
            .filter(|id| {
                (sheet.viewport(*id)).is_none_or(|v| document.viewport_outline(layout, v).is_none())
            })
            .collect();
        for id in &found {
            if remove {
                doc.view.unpick_viewport(*id);
            } else {
                doc.view.pick_viewport(*id);
            }
        }
        found.len()
    }
}

impl AppState {
    /// A corner grip of a picked viewport was pressed: edit from it.
    pub fn start_viewport_grip(&mut self, grip: ViewportGrip) {
        self.start_command("Stretch", move |ed| {
            crate::viewport_grip_cmd::edit_corner(ed, grip)
        });
    }
}

impl AppState {
    /// Pick (or, with `remove`, drop) the viewports of the sheet being
    /// worked on whose outline is among `ids`.
    pub(crate) fn pick_clipped_viewports(&mut self, ids: &[loricad_core::EntityId], remove: bool) {
        let doc = &mut self.docs[self.active];
        let Space::Paper(layout) = doc.view.space() else {
            return;
        };
        let Some(sheet) = doc.session.document().layout(layout) else {
            return;
        };
        let clipped: Vec<_> = (sheet.viewports.iter())
            .filter(|v| v.clip.is_some_and(|c| ids.contains(&c)))
            .map(|v| v.id)
            .collect();
        for id in clipped {
            if remove {
                doc.view.unpick_viewport(id);
            } else {
                doc.view.pick_viewport(id);
            }
        }
    }
}
