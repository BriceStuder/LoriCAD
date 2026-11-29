use std::path::Path;

use crate::bitmap::RasterBitmap;
use crate::error::RasterError;
use crate::limits::RasterLimits;
use crate::probe;

/// Decode a file to a straight-alpha RGBA bitmap, within the safety budgets.
///
/// The file is sniffed again (never trusting the extension); a file whose
/// decoded size exceeds [`RasterLimits`] is a [`RasterError::TooLarge`], and a
/// damaged file is a [`RasterError`], never a panic.
pub fn decode(path: &Path) -> Result<RasterBitmap, RasterError> {
    let limits = RasterLimits::default();
    let probed = probe::probe(path)?;
    if limits.decode_ok(probed.width, probed.height).is_none() {
        return Err(RasterError::TooLarge {
            width: probed.width,
            height: probed.height,
            bytes: RasterLimits::pixel_count(probed.width, probed.height)
                .unwrap_or(u64::MAX)
                .saturating_mul(4),
        });
    }

    let reader = image::ImageReader::open(path).map_err(|e| RasterError::Io(e.to_string()))?;
    let mut reader = reader
        .with_guessed_format()
        .map_err(|e| RasterError::Decode(e.to_string()))?;
    let mut image_limits = image::Limits::default();
    image_limits.max_image_width = Some(limits.decode_side);
    image_limits.max_image_height = Some(limits.decode_side);
    image_limits.max_alloc = Some(limits.decode_bytes);
    reader.limits(image_limits);
    let decoded = reader
        .decode()
        .map_err(|e| RasterError::Decode(e.to_string()))?;

    // An 8-bit RGBA picture is used as it is: converting would copy it.
    let rgba = match decoded {
        image::DynamicImage::ImageRgba8(rgba) => rgba,
        other => other.to_rgba8(),
    };
    let (width, height) = (rgba.width(), rgba.height());
    Ok(RasterBitmap::new(
        width,
        height,
        rgba.into_raw(),
        probed.bitonal,
        probed.dpi,
    ))
}
