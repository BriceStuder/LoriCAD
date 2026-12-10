//! The "Open DWG and DXF files with LoriCAD" card of Settings > Files.
//!
//! The installers only offer LoriCAD for `.dwg` and `.dxf` (Windows: an
//! `OpenWithProgids` entry; Linux: the desktop file's `MimeType`); they never
//! take the default from the program the user already uses. This card lets the
//! user take it: on Linux it runs `xdg-mime default`, on Windows, which keeps
//! each extension's default behind a user-only choice, it opens the Default
//! apps page.

use eframe::egui;
use loricad_ui::{widgets, Theme};
use rust_i18n::t;

/// The foreign file types the card is about, as MIME types.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
const TYPES: [&str; 2] = ["image/vnd.dwg", "image/vnd.dxf"];

/// The desktop file the `.deb` and Arch packages install.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
const DESKTOP_ID: &str = "loricad.desktop";

/// Whether `xdg-mime query default` said LoriCAD.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn names_loricad(output: &str) -> bool {
    output.trim() == DESKTOP_ID
}

/// The arguments that make LoriCAD the default for a MIME type.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn set_default_args(mime: &str) -> [&str; 3] {
    ["default", DESKTOP_ID, mime]
}

pub fn card(ui: &mut egui::Ui, theme: &Theme) {
    #[cfg(windows)]
    windows_card(ui, theme);
    #[cfg(target_os = "linux")]
    linux_card(ui, theme);
    #[cfg(not(any(windows, target_os = "linux")))]
    let _ = (ui, theme);
}

/// One row: what is the case now, then the button that changes it, with a note beneath.
/// Returns whether the button was clicked.
fn row(
    ui: &mut egui::Ui,
    theme: &Theme,
    status: &str,
    button: &str,
    enabled: bool,
    note: &str,
) -> bool {
    let mut clicked = false;
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_enabled_ui(enabled, |ui| {
                clicked = widgets::secondary_button(ui, theme, button).clicked();
            });
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add(egui::Label::new(status).truncate());
            });
        });
    });
    ui.label(
        egui::RichText::new(note)
            .size(theme.font_size_small)
            .color(theme.colors.text_weak),
    );
    clicked
}

#[cfg(windows)]
fn windows_card(ui: &mut egui::Ui, theme: &Theme) {
    ui.add_space(6.0);
    widgets::group_box(ui, theme, &t!("DWG and DXF files"), |ui| {
        let note = t!(
            "Windows leaves the choice of the default program to you. LoriCAD reads DWG files but saves them as .lcad or .dxf."
        );
        if row(
            ui,
            theme,
            &t!("LoriCAD is offered in Open with for these files."),
            &t!("Default apps..."),
            true,
            &note,
        ) {
            // Through explorer: its window came up above the main window, where opening the
            // address through the shell left it behind. Best effort: if it does not open,
            // nothing else is lost.
            let _ = std::process::Command::new("explorer")
                .arg("ms-settings:defaultapps")
                .spawn();
            // This dialog is a window kept above the main one; let it down so the page that
            // opens is not hidden behind it (it is raised again when it is next focused).
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::WindowLevel(
                    egui::WindowLevel::Normal,
                ));
        }
    });
}

#[cfg(target_os = "linux")]
fn linux_card(ui: &mut egui::Ui, theme: &Theme) {
    // The Flatpak cannot change the host's defaults, and a copy run from a
    // tarball or an AppImage has no desktop file to name.
    if std::env::var_os("FLATPAK_ID").is_some_and(|id| !id.is_empty())
        || !std::path::Path::new("/usr/share/applications")
            .join(DESKTOP_ID)
            .exists()
    {
        return;
    }
    let state = egui::Id::unique("file_types_defaults");
    let mut defaults: Vec<bool> = ui
        .data_mut(|d| d.get_temp(state))
        .unwrap_or_else(|| TYPES.iter().map(|mime| is_default(mime)).collect());
    ui.add_space(6.0);
    widgets::group_box(ui, theme, &t!("DWG and DXF files"), |ui| {
        let all = defaults.iter().all(|&on| on);
        let status = if all {
            t!("LoriCAD opens .dwg and .dxf files.")
        } else {
            t!("Another program opens .dwg or .dxf files.")
        };
        let note = t!(
            "LoriCAD is offered in Open With either way. It reads DWG files but saves them as .lcad or .dxf."
        );
        if row(
            ui,
            theme,
            &status,
            &t!("Make LoriCAD the default"),
            !all,
            &note,
        ) {
            for mime in TYPES {
                let _ = std::process::Command::new("xdg-mime")
                    .args(set_default_args(mime))
                    .status();
            }
            defaults = TYPES.iter().map(|mime| is_default(mime)).collect();
        }
    });
    ui.data_mut(|d| d.insert_temp(state, defaults));
}

#[cfg(target_os = "linux")]
fn is_default(mime: &str) -> bool {
    std::process::Command::new("xdg-mime")
        .args(["query", "default", mime])
        .output()
        .is_ok_and(|out| names_loricad(&String::from_utf8_lossy(&out.stdout)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xdg_mime_output_is_matched_exactly() {
        assert!(names_loricad("loricad.desktop\n"));
        assert!(!names_loricad("org.example.other.desktop\n"));
        assert!(!names_loricad(""));
        assert!(!names_loricad("uk.openengineering.loricad.desktop\n"));
    }

    #[test]
    fn the_default_is_set_for_each_type() {
        assert_eq!(
            set_default_args("image/vnd.dwg"),
            ["default", "loricad.desktop", "image/vnd.dwg"]
        );
        assert_eq!(TYPES, ["image/vnd.dwg", "image/vnd.dxf"]);
    }
}
