//! Registering LoriCAD's file types for the current user on Linux: a desktop
//! file, the MIME type and the icons under `~/.local/share`, which is what the
//! `.deb` installs under `/usr/share`. For a copy run from a tarball or an
//! AppImage, or after moving one. Only the desktop tools' own commands are run
//! afterwards, and only to refresh their caches.

#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::{fs, io};

use super::Failure;

const MIME_XML: &str = include_str!("../../../../installer/linux/loricad.xml");
const APP_ICON: &[u8] = include_bytes!("../../../../assets/app-icons/256x256.png");
const FILE_ICON: &[u8] = include_bytes!("../../../../assets/file-icons/lcad-icon.png");

const DESKTOP_NAME: &str = "loricad.desktop";
const DRAWING_MIME: &str = "application/x-loricad-drawing";

/// The user's data folder: `$XDG_DATA_HOME`, else `~/.local/share`.
pub fn data_home() -> Option<PathBuf> {
    let from = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
    from("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| from("HOME").map(|home| Path::new(&home).join(".local/share")))
}

/// Why a program's path cannot go into a desktop file's `Exec` line as it is.
fn unsafe_in_exec(path: &str) -> bool {
    path.chars()
        .any(|c| matches!(c, '"' | '`' | '$' | '\\' | '%' | '\n' | '\r'))
}

/// The desktop file for a program at `exec`.
fn desktop_file(exec: &str) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=LoriCAD\n\
         GenericName=2D CAD\n\
         Comment=Free, open-source 2D CAD with an AutoCAD-style command line\n\
         Exec=\"{exec}\" %F\n\
         Icon=loricad\n\
         Terminal=false\n\
         Categories=Graphics;2DGraphics;Engineering;\n\
         Keywords=CAD;drafting;drawing;DXF;DWG;\n\
         StartupWMClass=loricad\n\
         MimeType={DRAWING_MIME};image/vnd.dxf;image/vnd.dwg;\n"
    )
}

/// The files `write_all` makes, each under `data`.
fn files(data: &Path) -> [PathBuf; 4] {
    [
        data.join("applications").join(DESKTOP_NAME),
        data.join("mime/packages/loricad.xml"),
        data.join("icons/hicolor/256x256/apps/loricad.png"),
        data.join("icons/hicolor/512x512/mimetypes/application-x-loricad-drawing.png"),
    ]
}

fn write_all(data: &Path, exec: &str) -> io::Result<()> {
    let [desktop, mime, app_icon, file_icon] = files(data);
    for (path, bytes) in [
        (desktop, desktop_file(exec).into_bytes()),
        (mime, MIME_XML.as_bytes().to_vec()),
        (app_icon, APP_ICON.to_vec()),
        (file_icon, FILE_ICON.to_vec()),
    ] {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(path, bytes)?;
    }
    Ok(())
}

fn remove_all(data: &Path) {
    for path in files(data) {
        let _ = fs::remove_file(path);
    }
}

/// Have the desktop notice the change. Each tool may be missing: that only means a
/// cache is refreshed at the next login instead.
fn refresh(data: &Path) {
    let run = |program: &str, args: &[&std::ffi::OsStr]| {
        let _ = Command::new(program).args(args).output();
    };
    run("update-mime-database", &[data.join("mime").as_os_str()]);
    run(
        "update-desktop-database",
        &[data.join("applications").as_os_str()],
    );
    run(
        "gtk-update-icon-cache",
        &[
            "-f".as_ref(),
            "-t".as_ref(),
            data.join("icons/hicolor").as_os_str(),
        ],
    );
}

/// The program to start: the AppImage itself when run from one (the executable is inside
/// a temporary mount), otherwise this executable.
fn program() -> Result<String, Failure> {
    let path = match std::env::var_os("APPIMAGE").filter(|v| !v.is_empty()) {
        Some(image) => PathBuf::from(image),
        None => std::env::current_exe().map_err(Failure::new)?,
    };
    let path = path.to_string_lossy().into_owned();
    if unsafe_in_exec(&path) {
        return Err(Failure::new(format!(
            "the path {path} has a character a desktop file cannot hold"
        )));
    }
    Ok(path)
}

pub fn register() -> Result<(), Failure> {
    let data = data_home().ok_or_else(|| Failure::new("no data folder (HOME is not set)"))?;
    write_all(&data, &program()?).map_err(Failure::new)?;
    refresh(&data);
    let _ = Command::new("xdg-mime")
        .args(["default", DESKTOP_NAME, DRAWING_MIME])
        .output();
    Ok(())
}

pub fn unregister() -> Result<(), Failure> {
    let data = data_home().ok_or_else(|| Failure::new("no data folder (HOME is not set)"))?;
    remove_all(&data);
    refresh(&data);
    Ok(())
}

/// Whether this user has a desktop file for LoriCAD.
pub fn is_registered() -> bool {
    data_home().is_some_and(|data| files(&data)[0].exists())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_desktop_file_runs_the_program_with_the_files_and_lists_the_types() {
        let text = desktop_file("/opt/LoriCAD/loricad");
        assert!(text.contains("Exec=\"/opt/LoriCAD/loricad\" %F\n"));
        assert!(
            text.contains("MimeType=application/x-loricad-drawing;image/vnd.dxf;image/vnd.dwg;\n")
        );
        assert!(text.contains("StartupWMClass=loricad\n"));
    }

    #[test]
    fn a_path_with_a_quote_or_a_dollar_is_refused() {
        assert!(!unsafe_in_exec("/home/me/My CAD/loricad"));
        for bad in ["/a\"b", "/a$b", "/a`b", "/a\\b", "/100%/x", "/a\nb"] {
            assert!(unsafe_in_exec(bad), "{bad:?}");
        }
    }

    #[test]
    fn registering_writes_four_files_and_removing_takes_them_away() {
        let dir = tempfile::tempdir().expect("temp dir");
        write_all(dir.path(), "/opt/loricad").expect("written");
        for path in files(dir.path()) {
            assert!(path.is_file(), "{path:?}");
        }
        let mime = fs::read_to_string(&files(dir.path())[1]).expect("mime file");
        assert!(mime.contains("*.lcad"));
        remove_all(dir.path());
        assert!(files(dir.path()).iter().all(|path| !path.exists()));
    }
}
