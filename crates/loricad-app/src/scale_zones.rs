//! The scale zones of the layouts' viewports. Showing them in the Model tab is
//! the user's setting: the status bar's toggle and the system variable
//! `SCALEZONES`. Whether annotations take their size from them is the
//! drawing's: "Automatic sizing" on the toggle's right-click and the variable
//! `ZONESIZING`; it only acts while they are shown. Both variables are ours,
//! not AutoCAD's. `ZONESCALE`, on the same right-click, fits annotations
//! already drawn to their zone (`zone_scale_cmd`). A double-click on a zone's
//! label makes it the active one, which wins where zones overlap; that is kept
//! while the drawing is open, and neither undone nor saved. The zones are
//! `Document::scale_zones`, and what a command
//! takes from one is `zone_size`.

use eframe::egui;
use loricad_commands::{Command, SetZoneSizing, SysVar, Value, Wording};
use loricad_core::ViewportId;
use loricad_ui::key;
use rust_i18n::t;

use crate::state::AppState;
use crate::zone_scale_cmd::zone_scale;

impl AppState {
    /// Show the zones or hide them, and tell the annotation commands.
    pub fn show_scale_zones(&mut self, on: bool) {
        self.settings.show_scale_zones = on;
        self.defaults().zones_shown.change(|shown| *shown = on);
    }

    /// Whether annotations of the active drawing take their size from zones.
    pub fn zone_sizing(&self) -> bool {
        self.session().document().zone_sizing() == Some(true)
    }

    /// Turn that on or off, as one undo step.
    pub fn set_zone_sizing(&mut self, on: bool) {
        if self.session().document().zone_sizing() != Some(on) {
            self.perform(SetZoneSizing::new(on));
        }
    }

    /// What the active drawing's active zone is called, if it has one.
    pub fn active_zone_label(&self) -> Option<String> {
        let document = self.session().document();
        // Asked every frame the menu is open: no zone is worked out for none.
        if document.active_zone_viewports().is_empty() {
            return None;
        }
        let zones = document.scale_zones();
        document.active_zone(&zones).map(|z| z.label())
    }

    /// Make the zone of these viewports the active one, or release it if it
    /// is. Not while a command runs, which may have taken its size already.
    pub fn toggle_active_zone(&mut self, viewports: Vec<ViewportId>) {
        if self.command_running() {
            return;
        }
        let document = self.session().document();
        let zones = document.scale_zones();
        let active = document.active_zone(&zones);
        if active.is_some_and(|z| z.viewports == viewports) {
            return self.release_active_zone();
        }
        let doc = &mut self.docs[self.active];
        doc.session.set_active_zone(viewports);
        if let Some(zone) = self.active_zone_label() {
            self.cmdline.say(Wording::new(
                key!("Active scale zone: %{zone}"),
                &[("zone", &zone)],
            ));
        }
    }

    /// Back to the smallest zone everywhere.
    pub fn release_active_zone(&mut self) {
        let doc = &mut self.docs[self.active];
        doc.session.set_active_zone(Vec::new());
        self.cmdline
            .say(Wording::new(key!("No active scale zone."), &[]));
    }
}

/// The zones' labels on the drawing: the one double-clicked, and what a
/// double-click does on the one under the pointer.
pub fn zone_label(ui: &egui::Ui, state: &mut AppState, clicked: Option<Vec<ViewportId>>) {
    if let Some(zone) = clicked {
        state.toggle_active_zone(zone);
        ui.ctx().request_repaint();
    }
    let doc = &state.docs[state.active];
    let Some((at, viewports)) = doc.view.hovered_zone_label() else {
        return;
    };
    let document = doc.session.document();
    let zones = document.scale_zones();
    let active = document.active_zone(&zones);
    let hint = match active.is_some_and(|z| z.viewports == viewports) {
        true => t!("Double-click: release this zone"),
        false => t!("Double-click: make this the active zone"),
    };
    // It only senses the pointer: clicks still go to the drawing.
    let label = ui.interact(at, ui.scope_id().with("zone_label"), egui::Sense::hover());
    if !label.contains_pointer() {
        // New this frame: known to be under a pointer at rest from the next.
        ui.ctx().request_repaint();
    }
    label.on_hover_text(hint);
}

pub fn commands() -> Vec<Command<AppState>> {
    vec![
        Command::new(
            "view.scale_zones",
            key!("Scale Zones"),
            |s: &mut AppState| {
                s.show_scale_zones(!s.settings.show_scale_zones);
            },
        )
        .checked(|s| s.settings.show_scale_zones)
        .transparent(),
        Command::new(
            "view.zone_sizing",
            key!("Automatic Sizing"),
            |s: &mut AppState| s.set_zone_sizing(!s.zone_sizing()),
        )
        .checked(|s| s.zone_sizing())
        .when(|s| s.has_drawings() && s.settings.show_scale_zones)
        .transparent(),
        // Typed where it cannot act, it says why: only its menu row greys.
        Command::new(
            "annotate.zone_scale",
            key!("Fit Annotations to Their Zone"),
            |s: &mut AppState| s.start_command("ZONESCALE", zone_scale),
        )
        .checked(|s| s.is_running("ZONESCALE"))
        .transparent(),
    ]
}

pub fn variables() -> Vec<SysVar<AppState>> {
    vec![SysVar::int(
        "SCALEZONES",
        key!("Scale zones of the layouts' viewports in the Model tab: 0 hidden, 1 shown"),
        (0, 1),
        |s: &AppState| Value::Int(i64::from(s.settings.show_scale_zones)),
        |s, v| {
            s.show_scale_zones(v == Value::Int(1));
            Ok(())
        },
    ),
    SysVar::int(
        "ZONESIZING",
        key!("Text, dimensions and leaders take their size from the scale zone they are begun in, while the zones are shown: 0 off, 1 on"),
        (0, 1),
        |s: &AppState| Value::Int(i64::from(s.zone_sizing())),
        |s, v| {
            s.set_zone_sizing(v == Value::Int(1));
            Ok(())
        },
    )]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scalezones_and_the_button_are_one_setting() {
        let (table, mut state) = (crate::sysvars::table(), AppState::new());
        assert_eq!(table.get("SCALEZONES", &state), Ok(Value::Int(0)));
        let registry = crate::commands::build_registry();
        registry.execute("view.scale_zones", &mut state).unwrap();
        assert_eq!(table.get("SCALEZONES", &state), Ok(Value::Int(1)));
        table.set("scalezones", "0", &mut state).unwrap();
        assert!(!registry.is_checked("view.scale_zones", &state));
    }
}
