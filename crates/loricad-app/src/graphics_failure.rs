//! What the app does when the window's graphics fail (`loricad_canvas::Health`,
//! watched from the start by `graphics::keep`). After an error the GPU stops
//! drawing the drawing and the tiles take over: the user is told once on the
//! command line and the error goes to `crash.log`. A lost device (a driver
//! reset) leaves nothing that can draw, the tiles and the panels included, so
//! every drawing with changes is written to this run's recovery folder at
//! once, the user is asked in a dialog of the system's own whether to
//! restart, and the process ends without deleting the folder: the next start
//! offers the drawings back as after a crash (`recovery.rs`).

use std::time::{Duration, Instant};

use loricad_commands::Wording;
use loricad_ui::key;

use crate::state::AppState;

/// The longest a lost device waits for an autosave pass already writing.
const AUTOSAVE_WAIT: Duration = Duration::from_secs(5);

/// What writing the recovery copies came to.
#[derive(Debug, Default, PartialEq)]
pub struct Kept {
    pub kept: usize,
    /// Titles of the drawings that could not be written, or all of those with
    /// changes when autosave is off.
    pub lost: Vec<String>,
}

/// Add a GPU error to `crash.log`.
pub fn log(error: &str) {
    if let Some(path) = crate::crash_log::path() {
        let text = crate::crash_log::report(
            &chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            &crate::build_info::display(),
            "graphics",
            &format!("GPU error: {error}"),
            "the graphics device",
            "",
        );
        let _ = crate::crash_log::append(&path, &text);
    }
}

impl AppState {
    /// After an error from the device: say once that the tiles draw now.
    pub fn report_gpu_error(&mut self, error: &str) {
        log(error);
        self.tell(Wording::new(
            key!("The GPU stopped drawing after an error, so the tiles draw the drawing for the rest of this run. The error is in the crash log."),
            &[],
        ));
    }

    /// Write a recovery copy of every drawing with changes now, on this
    /// thread, after any autosave pass still writing.
    pub fn keep_for_recovery_now(&mut self) -> Kept {
        let start = Instant::now();
        while self.autosave.running && start.elapsed() < AUTOSAVE_WAIT {
            self.poll_io();
            std::thread::sleep(Duration::from_millis(20));
        }
        let session = self.autosave.session.clone();
        let mut result = Kept::default();
        for doc in self.docs.iter().filter(|d| d.lcblock.is_none()) {
            if !doc.is_modified() {
                continue;
            }
            let original = doc.path.clone().or_else(|| doc.recovery_origin.clone());
            let document = doc.drawing().document();
            let written = session
                .as_ref()
                .map(|recovery| recovery.write(doc.uid, &doc.title, original.as_deref(), document));
            match written {
                Some(Ok(())) => result.kept += 1,
                _ => result.lost.push(doc.title.clone()),
            }
        }
        result
    }
}

/// What the dialog after a lost device says.
pub fn lost_message(kept: &Kept) -> String {
    let mut parts = vec![Wording::new(
        key!("The graphics device stopped working, perhaps because the graphics driver was reset. LoriCAD cannot draw any more in this run."),
        &[],
    )];
    if kept.kept > 0 {
        let drawings = Wording::count(
            kept.kept,
            key!("%{count} drawing with changes"),
            key!("%{count} drawings with changes"),
        );
        parts.push(
            Wording::new(
                key!("%{drawings} will be offered back when LoriCAD starts again."),
                &[],
            )
            .part("drawings", drawings),
        );
    } else if kept.lost.is_empty() {
        parts.push(Wording::new(key!("No drawing had unsaved changes."), &[]));
    }
    if !kept.lost.is_empty() {
        parts.push(Wording::new(
            key!("The changes to these could not be kept: %{names}."),
            &[("names", &kept.lost.join(", "))],
        ));
    }
    let shown: Vec<String> = parts.iter().map(crate::message_language::shown).collect();
    shown.join("\n\n")
}

/// Ask whether to restart; true to start LoriCAD again.
pub fn ask_restart(message: &str) -> bool {
    let restart = crate::message_language::shown(&Wording::new(key!("Restart LoriCAD"), &[]));
    let close = crate::message_language::shown(&Wording::new(key!("Close"), &[]));
    let answer = rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("LoriCAD")
        .set_description(message)
        .set_buttons(rfd::MessageButtons::OkCancelCustom(restart.clone(), close))
        .show();
    match answer {
        rfd::MessageDialogResult::Custom(chosen) => chosen == restart,
        rfd::MessageDialogResult::Ok | rfd::MessageDialogResult::Yes => true,
        _ => false,
    }
}

/// Start LoriCAD again, in the same profile, with no drawing named: the
/// recovered ones are offered at start.
pub fn restart() -> std::io::Result<()> {
    let exe = std::env::current_exe()?;
    std::process::Command::new(exe).spawn().map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_message_says_what_was_kept_and_what_was_not() {
        let none = lost_message(&Kept::default());
        assert!(none.contains("No drawing had unsaved changes."), "{none}");
        let two = lost_message(&Kept {
            kept: 2,
            lost: vec!["Plan".into(), "Section".into()],
        });
        assert!(
            two.contains("2 drawings with changes will be offered back"),
            "{two}"
        );
        assert!(two.contains("could not be kept: Plan, Section."), "{two}");
        assert!(!two.contains("No drawing"), "{two}");
        let one = lost_message(&Kept {
            kept: 1,
            lost: Vec::new(),
        });
        assert!(one.contains("1 drawing with changes will"), "{one}");
    }

    #[test]
    fn changed_drawings_are_written_at_once_and_clean_ones_are_not() {
        let root = std::env::temp_dir().join(format!("loricad-lost-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let mut state = AppState::new();
        state.start_recovery(&root);
        state.new_document();
        state.add_entity(loricad_core::Entity::Line {
            start: loricad_core::Point::new(0.0, 0.0),
            end: loricad_core::Point::new(5.0, 5.0),
        });
        assert_eq!(state.docs.len(), 2);
        let kept = state.keep_for_recovery_now();
        assert_eq!(
            kept,
            Kept {
                kept: 1,
                lost: Vec::new()
            }
        );
        let dir = state.autosave.session.as_ref().unwrap().dir().to_owned();
        let drawings = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "lcad"))
            .count();
        assert_eq!(drawings, 1);
        drop(state);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn without_autosave_the_changed_drawings_are_named_as_lost() {
        let mut state = AppState::new();
        state.add_entity(loricad_core::Entity::Line {
            start: loricad_core::Point::new(0.0, 0.0),
            end: loricad_core::Point::new(5.0, 5.0),
        });
        let kept = state.keep_for_recovery_now();
        assert_eq!(kept.kept, 0);
        assert_eq!(kept.lost.len(), 1);
    }
}
