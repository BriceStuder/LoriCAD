use std::path::Path;

use crate::error::RasterError;
use crate::limits::RasterLimits;
use crate::metadata;

/// The file formats the baseline decodes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RasterFormat {
    Png,
    Jpeg,
    Bmp,
    Tiff,
}

impl RasterFormat {
    fn from_image(format: image::ImageFormat) -> Option<Self> {
        match format {
            image::ImageFormat::Png => Some(RasterFormat::Png),
            image::ImageFormat::Jpeg => Some(RasterFormat::Jpeg),
            image::ImageFormat::Bmp => Some(RasterFormat::Bmp),
            image::ImageFormat::Tiff => Some(RasterFormat::Tiff),
            _ => None,
        }
    }
}

/// What a header says about an image, without decoding its pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct RasterProbe {
    pub format: RasterFormat,
    pub width: u32,
    pub height: u32,
    /// Dots per inch when the container carries it; `None` for TIFF (deferred)
    /// and for a container that does not report resolution.
    pub dpi: Option<(f64, f64)>,
    /// True when the source reports a 1-bit image (PNG or TIFF bit depth 1).
    pub bitonal: bool,
}

/// Refuse a file bigger than the most that will be read.
pub(crate) fn check_file_size(path: &Path, limits: RasterLimits) -> Result<(), RasterError> {
    let bytes = std::fs::metadata(path)
        .map_err(|e| RasterError::Io(e.to_string()))?
        .len();
    if bytes > limits.file_bytes {
        return Err(RasterError::FileTooLarge { bytes });
    }
    Ok(())
}

/// Read a file's header only: its format, pixel size, resolution and bit depth.
///
/// The extension is never trusted; the content is sniffed. A header that
/// declares an unusable size returns [`RasterError::TooLarge`] rather than
/// allocating.
pub fn probe(path: &Path) -> Result<RasterProbe, RasterError> {
    let limits = RasterLimits::default();
    check_file_size(path, limits)?;
    let reader = image::ImageReader::open(path).map_err(|e| RasterError::Io(e.to_string()))?;
    let reader = reader
        .with_guessed_format()
        .map_err(|e| RasterError::Decode(e.to_string()))?;
    let format = RasterFormat::from_image(reader.format().ok_or(RasterError::UnsupportedFormat)?)
        .ok_or(RasterError::UnsupportedFormat)?;

    let (width, height) = reader
        .into_dimensions()
        .map_err(|e| RasterError::Decode(e.to_string()))?;

    if !limits.metadata_ok(width, height) {
        return Err(RasterError::TooLarge {
            width,
            height,
            bytes: RasterLimits::pixel_count(width, height)
                .unwrap_or(u64::MAX)
                .saturating_mul(4),
        });
    }

    let (dpi, bitonal) = metadata::read(path, format, limits);
    Ok(RasterProbe {
        format,
        width,
        height,
        dpi,
        bitonal,
    })
}
