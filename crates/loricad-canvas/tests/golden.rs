//! Golden pictures: small drawings (`golden/scenes.rs`) drawn by
//! `loricad_canvas::preview`, which draws what a plot draws, and compared
//! with the pictures kept in `golden/images/`. A drawing that comes out
//! different fails, so a change to how hatches, dimensions, linetypes, text,
//! blocks or curves are drawn is seen in review, not by eye later.
//!
//! When a change is meant, make the pictures again and look at them before
//! committing them:
//!
//! ```text
//! LORICAD_BLESS=1 cargo test -p loricad-canvas --test golden
//! ```
//!
//! A failing test writes what it drew, and the differences in red, to
//! `target/tmp/golden/`.

#[path = "golden/scenes.rs"]
mod scenes;

use std::path::{Path, PathBuf};

use loricad_canvas::preview::{render_in, Palette, Preview};
use loricad_core::Document;

/// How far a channel may move before a pixel counts as changed: the
/// anti-aliasing of a curve can round one step either way between machines.
const CHANNEL: u8 = 3;
/// How many pixels may change that much: a few corners of curves, not a
/// missing arrowhead (about 30 pixels) or a dash (about 10).
const PIXELS: usize = 8;

fn images() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/images")
}

fn failures() -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join("golden")
}

fn read_png(path: &Path) -> Option<(u32, u32, Vec<u8>)> {
    let file = std::fs::File::open(path).ok()?;
    let mut reader = png::Decoder::new(std::io::BufReader::new(file))
        .read_info()
        .ok()?;
    let mut rgb = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut rgb).ok()?;
    (info.color_type == png::ColorType::Rgb && info.bit_depth == png::BitDepth::Eight)
        .then(|| (info.width, info.height, rgb[..info.buffer_size()].to_vec()))
}

fn write_png(path: &Path, width: u32, height: u32, rgb: &[u8]) {
    let file = std::fs::File::create(path).expect("the picture can be written");
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::High);
    let mut writer = encoder.write_header().expect("a PNG header");
    writer.write_image_data(rgb).expect("the PNG's pixels");
}

/// The picture's pixels without their (always opaque) alpha.
fn rgb(preview: &Preview) -> Vec<u8> {
    preview
        .rgba
        .chunks(4)
        .flat_map(|p| [p[0], p[1], p[2]])
        .collect()
}

/// Draw `document` and compare it with the kept picture `name`.
fn check(name: &str, document: &Document, palette: Palette) {
    let preview = render_in(document, palette).expect("the drawing can be pictured");
    let (width, height, drawn) = (preview.width, preview.height, rgb(&preview));
    let kept_path = images().join(format!("{name}.png"));
    if std::env::var_os("LORICAD_BLESS").is_some() {
        std::fs::create_dir_all(images()).expect("the images folder");
        write_png(&kept_path, width, height, &drawn);
        return;
    }
    let Some((kept_w, kept_h, kept)) = read_png(&kept_path) else {
        panic!(
            "no kept picture {}: make it with LORICAD_BLESS=1 and look at it",
            kept_path.display()
        );
    };
    assert_eq!(
        (kept_w, kept_h),
        (width, height),
        "{name}: the picture's size"
    );
    let mut diff = Vec::with_capacity(drawn.len());
    let (mut changed, mut worst) = (0, 0);
    for (a, b) in drawn.chunks(3).zip(kept.chunks(3)) {
        let most = a
            .iter()
            .zip(b)
            .map(|(x, y)| x.abs_diff(*y))
            .max()
            .unwrap_or(0);
        worst = worst.max(most);
        if most > CHANNEL {
            changed += 1;
            diff.extend([255, 0, 0]);
        } else {
            // The kept picture, faded, so the red stands out.
            diff.extend(b.iter().map(|c| c / 3));
        }
    }
    if changed > PIXELS {
        std::fs::create_dir_all(failures()).expect("the failures folder");
        let drawn_path = failures().join(format!("{name}.png"));
        let diff_path = failures().join(format!("{name}-diff.png"));
        write_png(&drawn_path, width, height, &drawn);
        write_png(&diff_path, width, height, &diff);
        panic!(
            "{name}: {changed} pixels changed (at most {worst} in a channel); drawn: {}, differences: {}",
            drawn_path.display(),
            diff_path.display()
        );
    }
}

#[test]
fn hatches() {
    check("hatches", &scenes::hatches(), Palette::Dark);
}

#[test]
fn hatches_in_the_light_palette() {
    check("hatches-light", &scenes::hatches(), Palette::Light);
}

#[test]
fn dimensions() {
    check("dimensions", &scenes::dimensions(), Palette::Dark);
}

#[test]
fn linetypes() {
    check("linetypes", &scenes::linetypes(), Palette::Dark);
}

#[test]
fn text() {
    check("text", &scenes::text(), Palette::Dark);
}

#[test]
fn blocks() {
    check("blocks", &scenes::blocks(), Palette::Dark);
}

#[test]
fn curves() {
    check("curves", &scenes::curves(), Palette::Dark);
}
