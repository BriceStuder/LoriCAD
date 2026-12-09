//! The pictures plugins ship as their icon, loaded once per plugin.

use std::collections::HashMap;
use std::path::Path;

use eframe::egui;

use super::Plugin;

/// The side, in pixels, an icon is shrunk to.
const SIDE: u32 = 64;
/// The largest icon file read.
const FILE_MAX: u64 = 2 * 1024 * 1024;

#[derive(Default)]
pub struct Icons {
    /// By plugin id; `None` for a plugin with no icon that could be read.
    loaded: HashMap<String, Option<egui::TextureHandle>>,
}

impl Icons {
    /// The icon of `plugin`, read on first use.
    pub fn get(&mut self, ctx: &egui::Context, plugin: &Plugin) -> Option<&egui::TextureHandle> {
        self.loaded
            .entry(plugin.id.clone())
            .or_insert_with(|| {
                let name = &plugin.manifest.as_ref().ok()?.icon;
                if name.is_empty() {
                    return None;
                }
                let image = read(&plugin.dir.join(name))?;
                Some(ctx.load_texture(
                    format!("plugin-icon-{}", plugin.id),
                    image,
                    egui::TextureOptions::LINEAR,
                ))
            })
            .as_ref()
    }

    /// Forget every icon, after plugins were installed or removed.
    pub fn clear(&mut self) {
        self.loaded.clear();
    }
}

/// A PNG, shrunk to fit. Anything else, or anything unreadable, is `None`.
fn read(path: &Path) -> Option<egui::ColorImage> {
    if path.extension()?.to_str()?.to_lowercase() != "png" || path.metadata().ok()?.len() > FILE_MAX
    {
        return None;
    }
    let picture = image::open(path).ok()?.thumbnail(SIDE, SIDE).to_rgba8();
    let size = [picture.width() as usize, picture.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(
        size,
        picture.as_raw(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_png_is_read_and_shrunk_and_other_files_are_not() {
        let dir = std::env::temp_dir().join(format!("lcad-icon-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let png = dir.join("big.png");
        image::RgbaImage::from_pixel(256, 128, image::Rgba([1, 2, 3, 255]))
            .save(&png)
            .unwrap();
        let read_back = read(&png).unwrap();
        assert_eq!([read_back.width(), read_back.height()], [64, 32]);
        let svg = dir.join("icon.svg");
        std::fs::write(&svg, "<svg/>").unwrap();
        assert!(read(&svg).is_none());
        assert!(read(&dir.join("missing.png")).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
