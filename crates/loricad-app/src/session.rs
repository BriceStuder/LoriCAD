//! What the desktop session allows (see `docs/ARCHITECTURE.md`, "Windows of
//! their own on Wayland").

use std::ffi::OsStr;

/// Whether the program runs on a Wayland session: Linux with a Wayland
/// display and not forced onto X11 (`WINIT_UNIX_BACKEND=x11`).
pub fn is_wayland(display: Option<&OsStr>, backend: Option<&OsStr>) -> bool {
    cfg!(target_os = "linux")
        && display.is_some_and(|d| !d.is_empty())
        && backend.is_none_or(|b| b != "x11")
}

/// [`is_wayland`] for the environment of this process.
pub fn on_wayland() -> bool {
    is_wayland(
        std::env::var_os("WAYLAND_DISPLAY").as_deref(),
        std::env::var_os("WINIT_UNIX_BACKEND").as_deref(),
    )
}

/// Whether dialogs and panels may be windows of their own. Wayland has no
/// window levels and winit cannot make a window the child of another there,
/// so a dialog or panel window falls behind the main one the first time the
/// drawing is clicked and cannot be brought back but by the taskbar. There
/// they stay inside the main window, whatever the user's setting says.
pub fn can_pop_out() -> bool {
    !on_wayland()
}

/// The user's setting "Dialogs and panels pop out as windows", as the session
/// allows it.
pub fn pops_out(setting: bool) -> bool {
    setting && can_pop_out()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(s: &str) -> &OsStr {
        OsStr::new(s)
    }

    #[test]
    fn only_a_wayland_display_not_forced_to_x11_counts() {
        let linux = cfg!(target_os = "linux");
        assert_eq!(is_wayland(Some(os("wayland-0")), None), linux);
        assert!(!is_wayland(Some(os("wayland-0")), Some(os("x11"))));
        assert!(!is_wayland(Some(os("")), None));
        assert!(!is_wayland(None, None));
    }
}
