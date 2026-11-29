//! Applying a picture's clean-up steps to its pixels. The same steps run
//! wherever the picture is read: on the screen, in a plot and in the
//! deskew's measurement.

use opendraft_core::PixelOp;
use opendraft_raster::RasterBitmap;

/// The bitmap after each step in turn. The steps work on the file's own
/// pixels, before the picture is shrunk, so a speck is the same size
/// whatever the zoom or quality.
pub fn apply_pixel_ops(bitmap: &RasterBitmap, ops: &[PixelOp]) -> RasterBitmap {
    if ops.is_empty() {
        return bitmap.clone();
    }
    let (w, h) = (bitmap.width(), bitmap.height());
    let mut rgba = bitmap.rgba().to_vec();
    let mut bitonal = bitmap.is_bitonal();
    for op in ops {
        match op {
            PixelOp::Grey => opendraft_raster::grey(&mut rgba),
            PixelOp::Invert => opendraft_raster::invert(&mut rgba),
            PixelOp::Threshold(level) => {
                opendraft_raster::threshold(&mut rgba, *level);
                bitonal = true;
            }
            PixelOp::Despeckle(largest) => opendraft_raster::despeckle(&mut rgba, w, h, *largest),
            PixelOp::Smooth => opendraft_raster::smooth(&mut rgba, w, h),
            PixelOp::Erase { polygon, outside } => {
                let fill = opendraft_raster::ground(&rgba, w, h);
                // The polygon is up from the lower left; the grid runs down.
                let grid: Vec<(f64, f64)> =
                    polygon.iter().map(|p| (p.x, f64::from(h) - p.y)).collect();
                opendraft_raster::erase(&mut rgba, w, h, &grid, *outside, fill);
            }
        }
    }
    bitmap.with_pixels(rgba, bitonal)
}

#[cfg(test)]
mod tests {
    use opendraft_core::Point;

    use super::*;

    fn picture(rows: &[&str]) -> RasterBitmap {
        let dir = tempfile::tempdir().unwrap();
        let (w, h) = (rows[0].len() as u32, rows.len() as u32);
        let mut pixmap = tiny_skia::Pixmap::new(w, h).unwrap();
        for (y, row) in rows.iter().enumerate() {
            for (x, c) in row.chars().enumerate() {
                let v = if c == '#' { 0 } else { 255 };
                pixmap.pixels_mut()[y * w as usize + x] =
                    tiny_skia::PremultipliedColorU8::from_rgba(v, v, v, 255).unwrap();
            }
        }
        let path = dir.path().join("p.png");
        pixmap.save_png(&path).unwrap();
        opendraft_raster::decode(&path).unwrap()
    }

    fn dark(b: &RasterBitmap) -> Vec<bool> {
        b.rgba()
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| p[0] < 128)
            .collect()
    }

    #[test]
    fn steps_run_in_order_and_no_steps_changes_nothing() {
        let b = picture(&["#.", ".."]);
        assert_eq!(dark(&apply_pixel_ops(&b, &[])), [true, false, false, false]);
        assert_eq!(
            dark(&apply_pixel_ops(&b, &[PixelOp::Invert])),
            [false, true, true, true]
        );
        let two = apply_pixel_ops(&b, &[PixelOp::Invert, PixelOp::Invert]);
        assert_eq!(dark(&two), [true, false, false, false]);
    }

    #[test]
    fn an_erase_area_is_in_the_pictures_own_pixels_from_the_bottom() {
        // Dark centre on a light ground; the ground is what the eraser paints.
        let b = picture(&["....", ".##.", ".##.", "...."]);
        // The lower left dark pixel: x 1 to 2, y 1 to 2 up from the bottom.
        let area = vec![
            Point::new(1.0, 1.0),
            Point::new(2.0, 1.0),
            Point::new(2.0, 2.0),
            Point::new(1.0, 2.0),
        ];
        let out = apply_pixel_ops(
            &b,
            &[PixelOp::Erase {
                polygon: area,
                outside: false,
            }],
        );
        let mut expected = dark(&b);
        expected[2 * 4 + 1] = false;
        assert_eq!(dark(&out), expected);
    }

    #[test]
    fn a_threshold_makes_the_picture_black_and_white() {
        let b = picture(&["#."]);
        assert!(!b.is_bitonal());
        assert!(apply_pixel_ops(&b, &[PixelOp::Threshold(128)]).is_bitonal());
    }
}
