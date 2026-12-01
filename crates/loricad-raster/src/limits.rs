//! The byte and pixel budgets that keep a hostile or merely huge image from
//! exhausting memory. Every value is a ceiling, checked before allocating.

/// The most bytes of one referenced image file that will be read.
pub const MAX_FILE_BYTES: u64 = 256 * 1024 * 1024;

/// The largest side a header may declare before metadata is refused.
pub const MAX_METADATA_SIDE: u32 = 1_000_000;

/// The largest side that will be decoded. Larger images use a placeholder.
pub const MAX_DECODE_SIDE: u32 = 16_384;

/// The most pixels decoded per image: 64 megapixels.
pub const MAX_DECODE_PIXELS: u64 = 67_108_864;

/// The hard allocation ceiling per image: 256 MiB at RGBA8.
pub const MAX_DECODE_BYTES: u64 = 268_435_456;

/// Texture downsample target for High quality.
pub const HIGH_DOWNSAMPLE_SIDE: u32 = 8_192;

/// Texture downsample target for Draft quality.
pub const DRAFT_DOWNSAMPLE_SIDE: u32 = 2_048;

/// The limits as a value to pass around, so the constants read once and the
/// checks stay in one place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RasterLimits {
    pub file_bytes: u64,
    pub metadata_side: u32,
    pub decode_side: u32,
    pub decode_pixels: u64,
    pub decode_bytes: u64,
}

impl Default for RasterLimits {
    fn default() -> Self {
        RasterLimits {
            file_bytes: MAX_FILE_BYTES,
            metadata_side: MAX_METADATA_SIDE,
            decode_side: MAX_DECODE_SIDE,
            decode_pixels: MAX_DECODE_PIXELS,
            decode_bytes: MAX_DECODE_BYTES,
        }
    }
}

impl RasterLimits {
    /// The product of width and height, checked for overflow; `None` when the
    /// sides are zero or the product exceeds `u64`.
    pub fn pixel_count(width: u32, height: u32) -> Option<u64> {
        if width == 0 || height == 0 {
            return None;
        }
        (width as u64).checked_mul(height as u64)
    }

    /// Whether a header of this size can be read at all.
    pub fn metadata_ok(self, width: u32, height: u32) -> bool {
        width != 0 && height != 0 && width <= self.metadata_side && height <= self.metadata_side
    }

    /// Whether a decoded image of this size is within the budget. Returns the
    /// byte size when it is, so the caller does not recompute it.
    pub fn decode_ok(self, width: u32, height: u32) -> Option<u64> {
        if width == 0 || height == 0 {
            return None;
        }
        if width > self.decode_side || height > self.decode_side {
            return None;
        }
        let pixels = Self::pixel_count(width, height)?;
        if pixels > self.decode_pixels {
            return None;
        }
        let bytes = pixels.checked_mul(4)?; // RGBA8
        if bytes > self.decode_bytes {
            return None;
        }
        Some(bytes)
    }
}
