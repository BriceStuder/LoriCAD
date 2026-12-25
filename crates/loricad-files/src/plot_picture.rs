//! The raster pictures of a plot sheet, made ready to write: each file is
//! read, shrunk to what its size on the page needs, changed by its
//! brightness, contrast, transparency and fade, and cut by its clip. The SVG,
//! PDF and PNG writers then place the finished pixels.
//!
//! A picture is read whole, which a big one takes a moment to do, so the
//! last few results are kept: a preview that is drawn again as it is zoomed
//! does not read the file again each time.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use loricad_core::plot::{PlotPicture, PlotSheet};
use loricad_core::{ImageClipBoundary, Point};

/// Pixels per millimetre a file or print is made at: 300 dots per inch.
pub(crate) const PRINT_PIXELS_PER_MM: f64 = 300.0 / 25.4;

/// The longest side a prepared picture has, so one picture is never more than
/// about 256 MiB of pixels.
const MAX_SIDE: u32 = 8192;

/// How many finished pictures are kept for the next draw.
const KEPT: usize = 4;

/// A picture's pixels as written: straight-alpha RGBA, rows from the top,
/// faded to white and cut by its clip.
pub(crate) struct Ready {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// What a finished picture was made from; the same again gives the same.
#[derive(Clone, PartialEq)]
struct Made {
    file: PathBuf,
    modified: Option<SystemTime>,
    len: u64,
    levels: (u8, u8, u8, bool),
    clip: String,
    ops: u64,
    side: u32,
}

static KEEP: Mutex<Vec<(Made, Arc<Ready>)>> = Mutex::new(Vec::new());

/// Where a picture's file is, or why it cannot be read.
fn find(sheet: &PlotSheet, picture: &PlotPicture) -> Result<PathBuf, String> {
    let folder = sheet.folder.as_deref().map(Path::new);
    let file = crate::resolve(&picture.file, folder).map_err(|e| e.to_string())?;
    if file.is_file() {
        Ok(file)
    } else {
        Err(format!("the file {} was not found", file.display()))
    }
}

/// Take out the pictures whose files cannot be read, with a note for each, and
/// remember the drawing's folder for the rest. Reads only their headers.
pub fn check_pictures(sheet: &mut PlotSheet, folder: Option<&Path>) {
    if let Some(folder) = folder {
        sheet.folder = Some(folder.to_string_lossy().into_owned());
    }
    let pictures = std::mem::take(&mut sheet.pictures);
    for picture in pictures {
        let problem = find(sheet, &picture)
            .and_then(|file| loricad_raster::probe(&file).map_err(|e| e.to_string()));
        match problem {
            Ok(_) => sheet.pictures.push(picture),
            Err(why) => sheet.notes.push(format!(
                "The picture {} was not plotted: {why}.",
                picture.file
            )),
        }
    }
}

/// The picture's pixels for a page that draws `pixels_per_mm` pixels to the
/// millimetre, or `None` when the file cannot be read.
pub(crate) fn prepare(
    sheet: &PlotSheet,
    picture: &PlotPicture,
    pixels_per_mm: f64,
) -> Option<Arc<Ready>> {
    let file = find(sheet, picture).ok()?;
    let meta = std::fs::metadata(&file).ok()?;
    let (w, h) = (f64::from(picture.size_px.0), f64::from(picture.size_px.1));
    let wide = (length(picture.u) * w * pixels_per_mm).ceil();
    let high = (length(picture.v) * h * pixels_per_mm).ceil();
    let side = wide.max(high).clamp(1.0, f64::from(MAX_SIDE)) as u32;
    let made = Made {
        file: file.clone(),
        modified: meta.modified().ok(),
        len: meta.len(),
        levels: (
            picture.brightness,
            picture.contrast,
            picture.fade,
            picture.transparent,
        ),
        clip: format!("{:?}", picture.clip),
        ops: loricad_core::ops_key(&picture.ops),
        side,
    };
    if let Ok(kept) = KEEP.lock() {
        if let Some((_, ready)) = kept.iter().find(|(m, _)| *m == made) {
            return Some(Arc::clone(ready));
        }
    }
    let ready = Arc::new(make(&file, picture, side)?);
    if let Ok(mut kept) = KEEP.lock() {
        kept.insert(0, (made, Arc::clone(&ready)));
        kept.truncate(KEPT);
    }
    Some(ready)
}

fn length(p: Point) -> f64 {
    p.x.hypot(p.y)
}

fn make(file: &Path, picture: &PlotPicture, side: u32) -> Option<Ready> {
    let bitmap = loricad_raster::decode(file).ok()?;
    let bitmap = crate::apply_pixel_ops(&bitmap, &picture.ops);
    let small = bitmap.downsampled(side);
    let (width, height) = (small.width(), small.height());
    let mut rgba = small.rgba().to_vec();
    if picture.transparent && small.is_bitonal() {
        loricad_raster::clear_background(&mut rgba);
    }
    loricad_raster::adjust_rgba(&mut rgba, picture.brightness, picture.contrast);
    if let Some(clip) = &picture.clip {
        cut(&mut rgba, (width, height), picture.size_px, clip);
    }
    fade(&mut rgba, picture.fade);
    Some(Ready {
        width,
        height,
        rgba,
    })
}

/// Clear what the clip hides. The boundary is in the picture's own pixels
/// (up is up, from the lower left corner); the grid here is the shrunk
/// picture, rows from the top.
fn cut(rgba: &mut [u8], grid: (u32, u32), size: (u32, u32), clip: &loricad_core::ImageClip) {
    let (kx, ky) = (
        f64::from(grid.0) / f64::from(size.0.max(1)),
        f64::from(grid.1) / f64::from(size.1.max(1)),
    );
    let at = |p: Point| (p.x * kx, f64::from(grid.1) - p.y * ky);
    let polygon: Vec<(f64, f64)> = match &clip.boundary {
        ImageClipBoundary::Rectangle { first, second } => [
            *first,
            Point::new(second.x, first.y),
            *second,
            Point::new(first.x, second.y),
        ]
        .into_iter()
        .map(at)
        .collect(),
        ImageClipBoundary::Polygon(points) => points.iter().copied().map(at).collect(),
    };
    let inside = loricad_raster::polygon_mask(grid.0, grid.1, &polygon);
    for (pixel, inside) in rgba.as_chunks_mut::<4>().0.iter_mut().zip(inside) {
        // Outside mode (the default) hides what is outside the boundary.
        if inside == clip.inside {
            pixel[3] = 0;
        }
    }
}

/// Fade towards the white of the paper: 0 leaves the pixel, 100 makes it
/// white.
fn fade(rgba: &mut [u8], fade: u8) {
    if fade == 0 {
        return;
    }
    let keep = u32::from(100 - fade.min(100));
    for pixel in rgba.as_chunks_mut::<4>().0 {
        for channel in &mut pixel[..3] {
            let c = u32::from(*channel);
            *channel = ((c * keep + 255 * (100 - keep)) / 100) as u8;
        }
    }
}

#[cfg(test)]
mod writer_tests {
    use loricad_core::plot::{PlotPicture, PlotSheet};
    use loricad_core::{Bounds, ImageClip, ImageClipBoundary, Point};

    use crate::plot::{pdf, svg};
    use crate::plot_png::rgba_part;

    /// A 4 x 4 red picture in a new folder.
    fn red(dir: &std::path::Path) -> String {
        let mut pixmap = tiny_skia::Pixmap::new(4, 4).unwrap();
        pixmap.fill(tiny_skia::Color::from_rgba8(255, 0, 0, 255));
        let path = dir.join("red.png");
        pixmap.save_png(&path).unwrap();
        "red.png".to_owned()
    }

    /// A 30 x 30 mm sheet with the picture 10 x 10 mm at (10, 10).
    fn sheet(dir: &std::path::Path, clip: Option<ImageClip>) -> PlotSheet {
        PlotSheet {
            pictures: vec![PlotPicture {
                file: red(dir),
                size_px: (4, 4),
                origin: Point::new(10.0, 10.0),
                u: Point::new(2.5, 0.0),
                v: Point::new(0.0, 2.5),
                clip,
                window: Bounds::from_points(Point::new(0.0, 0.0), Point::new(30.0, 30.0)),
                brightness: 50,
                contrast: 50,
                fade: 0,
                transparent: false,
                over: false,
                ops: Vec::new(),
            }],
            folder: Some(dir.to_string_lossy().into_owned()),
            width: 30.0,
            height: 30.0,
            paths: Vec::new(),
            fills: Vec::new(),
            notes: Vec::new(),
        }
    }

    fn pixel(rgba: &[u8], width: usize, x: usize, y: usize) -> [u8; 3] {
        let at = (y * width + x) * 4;
        [rgba[at], rgba[at + 1], rgba[at + 2]]
    }

    #[test]
    fn the_png_draws_the_picture_where_the_sheet_puts_it_and_nothing_elsewhere() {
        let dir = tempfile::tempdir().unwrap();
        let sheet = sheet(dir.path(), None);
        // One pixel to the millimetre; rows run from the top of the sheet.
        let rgba = rgba_part(&sheet, [0.0, 0.0, 30.0, 30.0], 30, 30).unwrap();
        assert_eq!(pixel(&rgba, 30, 15, 15), [255, 0, 0], "inside");
        assert_eq!(pixel(&rgba, 30, 5, 5), [255, 255, 255], "outside");
        assert_eq!(pixel(&rgba, 30, 25, 25), [255, 255, 255], "outside");
    }

    #[test]
    fn a_window_cuts_the_picture() {
        let dir = tempfile::tempdir().unwrap();
        let mut sheet = sheet(dir.path(), None);
        sheet.pictures[0].window =
            Bounds::from_points(Point::new(0.0, 0.0), Point::new(15.0, 30.0));
        let rgba = rgba_part(&sheet, [0.0, 0.0, 30.0, 30.0], 30, 30).unwrap();
        assert_eq!(pixel(&rgba, 30, 12, 15), [255, 0, 0]);
        assert_eq!(pixel(&rgba, 30, 18, 15), [255, 255, 255]);
    }

    #[test]
    fn a_clip_hides_what_is_outside_its_boundary() {
        let dir = tempfile::tempdir().unwrap();
        // The lower left pixel only (the picture's own pixels, up is up).
        let clip = ImageClip {
            boundary: ImageClipBoundary::Rectangle {
                first: Point::new(0.0, 0.0),
                second: Point::new(2.0, 2.0),
            },
            inside: false,
        };
        let sheet = sheet(dir.path(), Some(clip));
        let rgba = rgba_part(&sheet, [0.0, 0.0, 30.0, 30.0], 30, 30).unwrap();
        // The lower left of the picture is x 10 to 15, y 10 to 15 on the sheet.
        assert_eq!(pixel(&rgba, 30, 12, 30 - 12), [255, 0, 0], "kept");
        assert_eq!(pixel(&rgba, 30, 18, 30 - 18), [255, 255, 255], "hidden");
    }

    #[test]
    fn a_picture_over_the_lines_covers_them_and_one_under_them_does_not() {
        let dir = tempfile::tempdir().unwrap();
        let mut sheet = sheet(dir.path(), None);
        // A black fill over the middle of the sheet.
        sheet.fills.push(loricad_core::plot::PlotFill {
            contours: vec![vec![
                Point::new(0.0, 0.0),
                Point::new(30.0, 0.0),
                Point::new(30.0, 30.0),
                Point::new(0.0, 30.0),
            ]],
            rgb: [0, 0, 0],
            after: 0,
            role: loricad_core::plot::FillRole::Ink,
        });
        let under = rgba_part(&sheet, [0.0, 0.0, 30.0, 30.0], 30, 30).unwrap();
        assert_eq!(
            pixel(&under, 30, 15, 15),
            [0, 0, 0],
            "the fill covers the picture"
        );
        sheet.pictures[0].over = true;
        let over = rgba_part(&sheet, [0.0, 0.0, 30.0, 30.0], 30, 30).unwrap();
        assert_eq!(
            pixel(&over, 30, 15, 15),
            [255, 0, 0],
            "the picture covers the fill"
        );
        assert_eq!(
            pixel(&over, 30, 5, 5),
            [0, 0, 0],
            "the fill stays elsewhere"
        );
        // The PDF and SVG put it after the lines too.
        let svg = svg(&sheet);
        assert!(svg.find("<path").unwrap() < svg.find("<image").unwrap());
        let text = String::from_utf8_lossy(&pdf(&sheet)).into_owned();
        assert!(
            text.find(
                " rg
"
            )
            .unwrap()
                < text.find("/Im5 Do").unwrap()
        );
    }

    #[test]
    fn svg_and_pdf_carry_the_picture() {
        let dir = tempfile::tempdir().unwrap();
        let sheet = sheet(dir.path(), None);
        let svg = svg(&sheet);
        assert!(svg.contains("<image") && svg.contains("data:image/png;base64,"));
        assert!(svg.contains("clip-path"));
        let pdf = pdf(&sheet);
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("/Subtype /Image") && text.contains("/Im5 Do"));
        assert!(text.contains("/XObject << /Im5 5 0 R"));
        assert!(!text.contains("/SMask"), "an opaque picture needs no mask");
    }

    #[test]
    fn a_pdf_with_a_clip_carries_a_soft_mask() {
        let dir = tempfile::tempdir().unwrap();
        let clip = ImageClip {
            boundary: ImageClipBoundary::Rectangle {
                first: Point::new(0.0, 0.0),
                second: Point::new(2.0, 2.0),
            },
            inside: false,
        };
        let pdf = pdf(&sheet(dir.path(), Some(clip)));
        assert!(String::from_utf8_lossy(&pdf).contains("/SMask 6 0 R"));
    }

    #[test]
    fn a_picture_that_cannot_be_read_is_left_out_with_a_note() {
        let dir = tempfile::tempdir().unwrap();
        let mut sheet = sheet(dir.path(), None);
        sheet.pictures[0].file = "missing.png".to_owned();
        super::check_pictures(&mut sheet, None);
        assert!(sheet.pictures.is_empty());
        assert!(sheet.notes[0].contains("missing.png"), "{:?}", sheet.notes);
        // Drawing what is left still works.
        assert!(rgba_part(&sheet, [0.0, 0.0, 30.0, 30.0], 30, 30).is_ok());
    }
}

#[cfg(test)]
mod tests {
    use loricad_core::{ImageClip, Point};

    use super::*;

    #[test]
    fn fading_goes_towards_white_and_not_past_it() {
        let mut half = vec![0, 100, 200, 255];
        fade(&mut half, 50);
        assert_eq!(half, [127, 177, 227, 255]);
        let mut all = vec![0, 100, 200, 255];
        fade(&mut all, 100);
        assert_eq!(all, [255, 255, 255, 255]);
        let mut none = vec![1, 2, 3, 4];
        fade(&mut none, 0);
        assert_eq!(none, [1, 2, 3, 4]);
    }

    #[test]
    fn outside_mode_keeps_the_inside_of_the_boundary_and_inverting_keeps_the_rest() {
        // A 4 x 4 picture, all opaque; the boundary holds the lower left 2 x 2.
        let boundary = ImageClipBoundary::Rectangle {
            first: Point::new(0.0, 0.0),
            second: Point::new(2.0, 2.0),
        };
        let shown = |inside| {
            let mut rgba = vec![255u8; 4 * 4 * 4];
            let clip = ImageClip {
                boundary: boundary.clone(),
                inside,
            };
            cut(&mut rgba, (4, 4), (4, 4), &clip);
            rgba.chunks(4)
                .map(|p| u8::from(p[3] == 255))
                .collect::<Vec<_>>()
        };
        let outside_mode = shown(false);
        // Rows run from the top, so the lower left is the last two rows' left half.
        assert_eq!(outside_mode.iter().map(|b| u32::from(*b)).sum::<u32>(), 4);
        assert_eq!(outside_mode[12], 1);
        assert_eq!(outside_mode[0], 0);
        let inverted = shown(true);
        assert_eq!(inverted.iter().map(|b| u32::from(*b)).sum::<u32>(), 12);
        assert_eq!(inverted[12], 0);
    }
}
