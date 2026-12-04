//! The font families installed on this machine, for the Text Style dialog's
//! font list. Scanning the font folders takes a moment, so it runs on its own
//! thread from launch; until it finishes the list is empty.

use std::sync::OnceLock;

static FAMILIES: OnceLock<&'static [String]> = OnceLock::new();

/// Start the scan; calling it again does nothing.
pub fn start_scan() {
    if FAMILIES.get().is_some() {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("system-fonts".into())
        .spawn(|| {
            let _ = FAMILIES.set(loricad_core::text::system_font_families());
        });
}

/// The installed families, sorted; empty until the scan has finished.
pub fn families() -> &'static [String] {
    FAMILIES.get().copied().unwrap_or(&[])
}

#[cfg(test)]
mod tests {
    #[test]
    fn scan_gives_sorted_unique_names() {
        let names = loricad_core::text::system_font_families();
        for pair in names.windows(2) {
            assert!(pair[0].to_lowercase() < pair[1].to_lowercase());
        }
    }
}
