//! Safe, bounded probing and decoding of raster images for LoriCAD.
//!
//! This crate knows nothing about LoriCAD. It depends on nothing else in the
//! workspace and, of outside crates, only on `image` for the decoders
//! themselves. It can be lifted out and used on its own.
//!
//! Every file is untrusted: the header is sniffed rather than trusting the
//! extension, dimensions are checked against [`RasterLimits`] before any
//! allocation, decoding is capped, and a damaged or oversized file is a
//! [`RasterError`], never a panic.
//!
//! The supported formats are PNG, JPEG, BMP and TIFF (the baseline decoders),
//! each decoded to a straight-alpha RGBA [`RasterBitmap`]. Resolution (DPI) and
//! bitonal (1-bit) detection are read where the container publishes them; a
//! format that does not report them yields `None` / `false` rather than a
//! guess.

mod adjust;
mod bitmap;
mod clean;
mod curve;
mod decode;
mod error;
mod gaps;
mod limits;
mod mask;
mod metadata;
mod probe;
mod skew;
mod trace;

pub use adjust::{adjust_rgba, clear_background, is_neutral, NEUTRAL};
pub use bitmap::RasterBitmap;
pub use clean::{despeckle, erase, grey, ground, invert, smooth, threshold};
pub use curve::{curves, Curve};
pub use decode::decode;
pub use error::RasterError;
pub use gaps::bridge_gaps;
pub use limits::{
    RasterLimits, DRAFT_DOWNSAMPLE_SIDE, HIGH_DOWNSAMPLE_SIDE, MAX_DECODE_BYTES, MAX_DECODE_PIXELS,
    MAX_DECODE_SIDE, MAX_FILE_BYTES, MAX_METADATA_SIDE,
};
pub use mask::polygon_mask;
pub use probe::{probe, RasterFormat, RasterProbe};
pub use skew::estimate_skew;
pub use trace::{chains, dark_mask, features, join_chains, simplify, thin};

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_path(name: &str, ext: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "loricad-raster-{name}-{}.{ext}",
            std::process::id()
        ))
    }

    #[test]
    fn probes_and_decodes_a_small_png() {
        let path = temp_path("small", "png");
        let img = image::RgbaImage::from_fn(4, 3, |x, y| {
            image::Rgba([x as u8 * 10, y as u8 * 20, 0, 255])
        });
        img.save(&path).unwrap();

        let probed = probe(&path).unwrap();
        assert_eq!(probed.format, RasterFormat::Png);
        assert_eq!((probed.width, probed.height), (4, 3));
        assert!(!probed.bitonal);

        let bitmap = decode(&path).unwrap();
        assert_eq!((bitmap.width(), bitmap.height()), (4, 3));
        assert_eq!(bitmap.rgba().len(), 4 * 3 * 4);
        let (x, y, width) = (2usize, 1usize, 4usize);
        let idx = (y * width + x) * 4;
        assert_eq!(&bitmap.rgba()[idx..idx + 4], &[20, 20, 0, 255]);

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn downsample_boxes_to_the_target_side() {
        let path = temp_path("downsample", "png");
        let img = image::RgbaImage::from_fn(8, 4, |x, y| {
            image::Rgba([x as u8 * 30, y as u8 * 60, 0, 255])
        });
        img.save(&path).unwrap();
        let bitmap = decode(&path).unwrap();
        let _ = std::fs::remove_file(&path);

        let small = bitmap.downsampled(4);
        assert_eq!((small.width(), small.height()), (4, 2));

        let same = bitmap.downsampled(64);
        assert_eq!((same.width(), same.height()), (8, 4));
    }

    #[test]
    fn rejects_an_unsupported_file() {
        let path = temp_path("junk", "bin");
        std::fs::write(&path, b"this is not an image").unwrap();
        let err = probe(&path).unwrap_err();
        assert_eq!(err, RasterError::UnsupportedFormat);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_file_over_the_limit_is_refused_before_it_is_read() {
        let path = temp_path("big", "png");
        std::fs::write(&path, [0u8; 10]).unwrap();
        let limits = RasterLimits {
            file_bytes: 5,
            ..RasterLimits::default()
        };
        let err = probe::check_file_size(&path, limits).unwrap_err();
        let _ = std::fs::remove_file(&path);
        assert_eq!(err, RasterError::FileTooLarge { bytes: 10 });
    }

    #[test]
    fn downsampling_ignores_the_colour_of_transparent_pixels() {
        // An opaque red pixel beside a transparent green one.
        let bitmap = RasterBitmap::new(2, 1, vec![255, 0, 0, 255, 0, 255, 0, 0], false, None);
        let one = bitmap.downsampled(1);
        assert_eq!((one.width(), one.height()), (1, 1));
        assert_eq!(&one.rgba()[..3], &[255, 0, 0]);
        assert_eq!(one.rgba()[3], 127);
    }

    #[test]
    fn error_messages_are_one_line() {
        assert_eq!(
            RasterError::UnsupportedFormat.to_string(),
            "this image format is not supported"
        );
        assert_eq!(
            RasterError::FileTooLarge { bytes: 300 }.to_string(),
            "the image file is too large to read (300 bytes)"
        );
    }
}
