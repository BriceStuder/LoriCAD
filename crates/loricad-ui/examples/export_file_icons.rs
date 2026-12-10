//! Renders `assets/file-icons/*-icon.svg` to the files the installers use:
//! `<name>-icon.png` (512 px, transparent) and `<name>-icon.ico` (16 to 256 px,
//! PNG-compressed). Run from the repository root:
//!
//!     cargo run -p loricad-ui --example export_file_icons

use resvg::{tiny_skia, usvg};
use std::path::Path;

const ICO_SIZES: [u32; 7] = [16, 24, 32, 48, 64, 128, 256];
const PNG_SIZE: u32 = 512;

fn render(svg: &[u8], px: u32) -> Result<Vec<u8>, String> {
    let tree = usvg::Tree::from_data(svg, &usvg::Options::default()).map_err(|e| e.to_string())?;
    let size = tree.size();
    let scale = px as f32 / size.width().max(size.height());
    let dx = (px as f32 - size.width() * scale) / 2.0;
    let dy = (px as f32 - size.height() * scale) / 2.0;
    let mut pixmap = tiny_skia::Pixmap::new(px, px).ok_or("no size")?;
    let transform = tiny_skia::Transform::from_row(scale, 0.0, 0.0, scale, dx, dy);
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    pixmap.encode_png().map_err(|e| e.to_string())
}

fn ico(pngs: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut out = vec![0, 0, 1, 0];
    out.extend((pngs.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * pngs.len() as u32;
    for (px, png) in pngs {
        // 256 is stored as 0.
        let side = if *px >= 256 { 0 } else { *px as u8 };
        out.extend([side, side, 0, 0, 1, 0, 32, 0]);
        out.extend((png.len() as u32).to_le_bytes());
        out.extend(offset.to_le_bytes());
        offset += png.len() as u32;
    }
    for (_, png) in pngs {
        out.extend(png);
    }
    out
}

fn main() -> Result<(), String> {
    let dir = Path::new("assets/file-icons");
    for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let Some(stem) = name.strip_suffix(".svg") else {
            continue;
        };
        let svg = std::fs::read(&path).map_err(|e| e.to_string())?;
        std::fs::write(dir.join(format!("{stem}.png")), render(&svg, PNG_SIZE)?)
            .map_err(|e| e.to_string())?;
        let mut pngs = Vec::new();
        for px in ICO_SIZES {
            pngs.push((px, render(&svg, px)?));
        }
        std::fs::write(dir.join(format!("{stem}.ico")), ico(&pngs)).map_err(|e| e.to_string())?;
    }
    Ok(())
}
