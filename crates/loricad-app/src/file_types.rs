//! The file-type cards of Settings > Files.
//!
//! "LoriCAD file types" registers the program for the current user: `.lcad` as
//! its own, `.dwg` and `.dxf` as Open with choices. An installer already does
//! it; this is for a copy from a zip, a tarball or an AppImage, and for one that
//! was moved (`windows.rs`, `linux.rs`).
//!
//! "DWG and DXF files" is about the default for those two: the installers only
//! offer LoriCAD, and never take the default from the program the user already
//! uses. This card lets the user take it: on Linux it runs `xdg-mime default`, on
//! Windows, which keeps each extension's default behind a user-only choice, it
//! opens the Default apps page.

use eframe::egui;
use loricad_ui::{widgets, Theme};
use rust_i18n::t;

// Compiled everywhere so its tests run on every system.
mod linux;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(windows)]
use windows as platform;

/// Why registering or removing did not work, as a sentence for the card.
#[derive(Debug)]
#[cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))]
pub struct Failure(String);

#[cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))]
impl Failure {
    fn new(reason: impl ToString) -> Self {
        Self(reason.to_string())
    }
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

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
    #[cfg(any(windows, target_os = "linux"))]
    register_card(ui, theme);
    #[cfg(windows)]
    windows_card(ui, theme);
    #[cfg(target_os = "linux")]
    linux_card(ui, theme);
    #[cfg(not(any(windows, target_os = "linux")))]
    let _ = (ui, theme);
}

/// One row: what is the case now, then the buttons that change it (the first is the
/// leftmost), with a note beneath. Returns the button that was clicked.
fn row(
    ui: &mut egui::Ui,
    theme: &Theme,
    status: &str,
    buttons: &[(&str, bool)],
    note: &str,
) -> Option<usize> {
    let mut clicked = None;
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            for (i, (label, enabled)) in buttons.iter().enumerate().rev() {
                ui.add_enabled_ui(*enabled, |ui| {
                    if widgets::secondary_button(ui, theme, label).clicked() {
                        clicked = Some(i);
                    }
                });
            }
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

#[cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))]
fn in_flatpak() -> bool {
    std::env::var_os("FLATPAK_ID").is_some_and(|id| !id.is_empty())
}

/// Register or remove the file types for this user. The Flatpak cannot: its sandbox does
/// not reach the host's registry of programs.
#[cfg(any(windows, target_os = "linux"))]
fn register_card(ui: &mut egui::Ui, theme: &Theme) {
    if in_flatpak() {
        return;
    }
    let id = egui::Id::unique("file_types_registered");
    let (mut registered, mut failed): (bool, Option<String>) = ui
        .data_mut(|d| d.get_temp(id))
        .unwrap_or_else(|| (platform::is_registered(), None));
    ui.add_space(6.0);
    widgets::group_box(ui, theme, &t!("LoriCAD file types"), |ui| {
        let status = if registered {
            t!("LoriCAD is registered for .lcad, .dwg and .dxf files.")
        } else {
            t!("LoriCAD is not registered for its file types.")
        };
        let note = t!(
            "For you only. An installer does this already; use it for a copy from a .zip, a .tar.gz or an AppImage, or after moving LoriCAD."
        );
        let (register, remove) = (t!("Register"), t!("Remove"));
        let buttons = [(register.as_ref(), true), (remove.as_ref(), registered)];
        let choice = row(ui, theme, &status, &buttons, &note);
        let clicked = choice.is_some();
        match choice {
            Some(0) => {
                failed = platform::register().err().map(|e| e.to_string());
                registered = platform::is_registered();
            }
            Some(1) => {
                failed = platform::unregister().err().map(|e| e.to_string());
                registered = platform::is_registered();
            }
            _ => {}
        }
        // The page is drawn again only on input: show the result now.
        if clicked {
            ui.ctx().request_repaint();
        }
        if let Some(reason) = &failed {
            ui.label(t!("It did not work: %{reason}", reason = reason.as_str()).into_owned());
        }
    });
    ui.data_mut(|d| d.insert_temp(id, (registered, failed)));
}

#[cfg(windows)]
fn windows_card(ui: &mut egui::Ui, theme: &Theme) {
    ui.add_space(6.0);
    widgets::group_box(ui, theme, &t!("DWG and DXF files"), |ui| {
        let note = t!(
            "Windows leaves the choice of the default program to you. LoriCAD reads DWG files but saves them as .lcad or .dxf."
        );
        let label = t!("Default apps...");
        let buttons = [(label.as_ref(), true)];
        let status = t!("LoriCAD is offered in Open with for these files.");
        if row(ui, theme, &status, &buttons, &note).is_some() {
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
    // The Flatpak cannot change the host's defaults, and a copy with no desktop file, in the
    // system's or the user's folder, has none to name.
    let desktop_file = |dir: Option<std::path::PathBuf>| {
        dir.is_some_and(|dir| dir.join("applications").join(DESKTOP_ID).exists())
    };
    if in_flatpak()
        || !(desktop_file(Some("/usr/share".into())) || desktop_file(linux::data_home()))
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
        let label = t!("Make LoriCAD the default");
        if row(ui, theme, &status, &[(label.as_ref(), !all)], &note).is_some() {
            for mime in TYPES {
                let _ = std::process::Command::new("xdg-mime")
                    .args(set_default_args(mime))
                    .status();
            }
            defaults = TYPES.iter().map(|mime| is_default(mime)).collect();
            ui.ctx().request_repaint();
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
