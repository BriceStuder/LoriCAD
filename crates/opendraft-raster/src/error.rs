use std::fmt;

/// Why a raster image could not be read or decoded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RasterError {
    /// The file could not be opened or read. The string is the OS error.
    Io(String),
    /// The file is not one of the supported formats.
    UnsupportedFormat,
    /// The file is bigger than the most that will be read.
    FileTooLarge { bytes: u64 },
    /// The image is too large to decode within the safety limits.
    TooLarge { width: u32, height: u32, bytes: u64 },
    /// The decoder rejected the data.
    Decode(String),
}

impl fmt::Display for RasterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RasterError::Io(why) => write!(f, "the image file could not be read: {why}"),
            RasterError::UnsupportedFormat => f.write_str("this image format is not supported"),
            RasterError::FileTooLarge { bytes } => {
                write!(f, "the image file is too large to read ({bytes} bytes)")
            }
            RasterError::TooLarge {
                width,
                height,
                bytes,
            } => write!(
                f,
                "the image is too large to decode ({width}x{height} pixels, {bytes} bytes)"
            ),
            RasterError::Decode(why) => write!(f, "the image could not be decoded: {why}"),
        }
    }
}

impl std::error::Error for RasterError {}
