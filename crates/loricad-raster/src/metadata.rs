//! Resolution (DPI) and bit-depth hints, read from the container headers the
//! `image` crate does not expose. Each parser reads a bounded prefix and
//! returns `None` / `false` rather than guessing when a field is absent.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use crate::limits::RasterLimits;
use crate::probe::RasterFormat;

/// The most bytes read to find header metadata; the resolution and bit-depth
/// fields live near the start of the file in every supported format.
const MAX_METADATA_BYTES: u64 = 1024 * 1024;

/// `(dpi, bitonal)` for a file. Reading problems and unsupported fields are
/// reported as `None` / `false`; the probe already established the file is
/// readable and of a supported format.
pub(crate) fn read(
    path: &Path,
    format: RasterFormat,
    limits: RasterLimits,
) -> (Option<(f64, f64)>, bool) {
    let Ok(file) = File::open(path) else {
        return (None, false);
    };
    let mut bytes = Vec::new();
    let cap = MAX_METADATA_BYTES.min(limits.file_bytes);
    if file.take(cap).read_to_end(&mut bytes).is_err() {
        return (None, false);
    }
    match format {
        RasterFormat::Png => png(&bytes),
        RasterFormat::Jpeg => jpeg(&bytes),
        RasterFormat::Bmp => bmp(&bytes),
        RasterFormat::Tiff => (None, tiff_bitonal(&bytes)),
    }
}

/// PNG: bit depth from IHDR, DPI from a `pHYs` chunk with a metre unit.
fn png(bytes: &[u8]) -> (Option<(f64, f64)>, bool) {
    const SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    if bytes.len() < 8 || &bytes[0..8] != SIGNATURE {
        return (None, false);
    }
    let mut bitonal = false;
    // IHDR: signature(8), length(4), type(4), then 13 data bytes; bit depth is
    // the ninth data byte.
    if bytes.len() >= 25 && &bytes[12..16] == b"IHDR" {
        bitonal = bytes[24] == 1;
    }

    let mut dpi = None;
    let mut off = 8usize;
    while off + 12 <= bytes.len() {
        let len = u32_be(bytes, off) as usize;
        let data = off + 8;
        let Some(end) = data.checked_add(len).and_then(|e| e.checked_add(4)) else {
            break;
        };
        if end > bytes.len() {
            break;
        }
        if &bytes[off + 4..off + 8] == b"pHYs" && len >= 9 {
            let ppm_x = u32_be(bytes, data) as f64;
            let ppm_y = u32_be(bytes, data + 4) as f64;
            // Unit 1 is pixels per metre; convert to dots per inch.
            if bytes[data + 8] == 1 && ppm_x > 0.0 && ppm_y > 0.0 {
                dpi = Some((ppm_x * 0.0254, ppm_y * 0.0254));
            }
        }
        off = end;
    }
    (dpi, bitonal)
}

/// JPEG: DPI from a JFIF APP0 marker. JPEG is never bitonal.
fn jpeg(bytes: &[u8]) -> (Option<(f64, f64)>, bool) {
    if bytes.len() < 4 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return (None, false);
    }
    let mut off = 2usize;
    while off + 4 <= bytes.len() {
        if bytes[off] != 0xFF {
            break;
        }
        let marker = bytes[off + 1];
        // Standalone markers carry no length.
        if marker == 0xD8 || marker == 0xD9 || (0xD0..=0xD7).contains(&marker) {
            off += 2;
            continue;
        }
        let len = ((bytes[off + 2] as usize) << 8) | bytes[off + 3] as usize;
        if len < 2 {
            break;
        }
        if marker == 0xE0 {
            let data = off + 4;
            if data + 14 <= bytes.len() && &bytes[data..data + 5] == b"JFIF\0" {
                let units = bytes[data + 7];
                let x = u16_be(bytes, data + 8) as f64;
                let y = u16_be(bytes, data + 10) as f64;
                return match units {
                    1 => (Some((x, y)), false),
                    2 => (Some((x * 2.54, y * 2.54)), false),
                    _ => (None, false),
                };
            }
        }
        off += 2 + len;
    }
    (None, false)
}

/// BMP: DPI from the DIB header's pixels-per-metre. BMP is treated as
/// non-bitonal (a 1-bit BMP is not classified).
fn bmp(bytes: &[u8]) -> (Option<(f64, f64)>, bool) {
    if bytes.len() < 46 || bytes[0] != b'B' || bytes[1] != b'M' {
        return (None, false);
    }
    let header_size = u32_le(bytes, 14);
    if header_size < 40 {
        return (None, false);
    }
    let ppm_x = i32_le(bytes, 38) as f64;
    let ppm_y = i32_le(bytes, 42) as f64;
    let dpi = if ppm_x > 0.0 && ppm_y > 0.0 {
        Some((ppm_x * 0.0254, ppm_y * 0.0254))
    } else {
        None
    };
    (dpi, false)
}

/// TIFF: bit depth from the first IFD's `BitsPerSample` tag. Resolution is
/// deferred; a TIFF reports no DPI in the baseline.
fn tiff_bitonal(bytes: &[u8]) -> bool {
    if bytes.len() < 8 {
        return false;
    }
    let little = match &bytes[0..2] {
        b"II" => true,
        b"MM" => false,
        _ => return false,
    };
    let u16_at = |off: usize| -> u16 {
        if little {
            u16::from_le_bytes([bytes[off], bytes[off + 1]])
        } else {
            u16::from_be_bytes([bytes[off], bytes[off + 1]])
        }
    };
    let u32_at = |off: usize| -> u32 {
        if little {
            u32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
        } else {
            u32::from_be_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
        }
    };
    if u16_at(2) != 42 {
        return false;
    }
    let ifd = u32_at(4) as usize;
    if ifd + 2 > bytes.len() {
        return false;
    }
    let count = u16_at(ifd) as usize;
    let mut off = ifd + 2;
    for _ in 0..count {
        if off + 12 > bytes.len() {
            return false;
        }
        let tag = u16_at(off);
        let typ = u16_at(off + 2);
        let values = u32_at(off + 4);
        // BitsPerSample (258), SHORT (3), a single sample: the value is inline.
        if tag == 258 && typ == 3 && values == 1 {
            return u16_at(off + 8) == 1;
        }
        off += 12;
    }
    false
}

fn u16_be(bytes: &[u8], off: usize) -> u16 {
    u16::from_be_bytes([bytes[off], bytes[off + 1]])
}

fn u32_be(bytes: &[u8], off: usize) -> u32 {
    u32::from_be_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
}

fn u32_le(bytes: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
}

fn i32_le(bytes: &[u8], off: usize) -> i32 {
    i32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    fn png_bytes(bit_depth: u8, ppm: Option<u32>) -> Vec<u8> {
        let mut b = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        b.extend_from_slice(&13u32.to_be_bytes());
        b.extend_from_slice(b"IHDR");
        b.extend_from_slice(&2u32.to_be_bytes()); // width
        b.extend_from_slice(&3u32.to_be_bytes()); // height
        b.push(bit_depth);
        b.push(0); // colour type
        b.push(0); // compression
        b.push(0); // filter
        b.push(0); // interlace
        b.extend_from_slice(&[0; 4]); // crc
        if let Some(ppm) = ppm {
            b.extend_from_slice(&9u32.to_be_bytes());
            b.extend_from_slice(b"pHYs");
            b.extend_from_slice(&ppm.to_be_bytes());
            b.extend_from_slice(&(ppm * 2).to_be_bytes());
            b.push(1); // unit = metre
            b.extend_from_slice(&[0; 4]); // crc
        }
        b
    }

    fn jpeg_bytes(units: u8, x: u16, y: u16) -> Vec<u8> {
        let mut b = vec![0xFF, 0xD8, 0xFF, 0xE0];
        let payload_len = 14u16;
        b.extend_from_slice(&(payload_len + 2).to_be_bytes());
        b.extend_from_slice(b"JFIF\0");
        b.extend_from_slice(&[1, 1]); // version
        b.push(units);
        b.extend_from_slice(&x.to_be_bytes());
        b.extend_from_slice(&y.to_be_bytes());
        b.extend_from_slice(&[0, 0]); // thumbnails
        b.extend_from_slice(&[0xFF, 0xD9]); // EOI
        b
    }

    fn bmp_bytes(ppm_x: i32, ppm_y: i32) -> Vec<u8> {
        let mut b = vec![b'B', b'M'];
        b.extend_from_slice(&54u32.to_le_bytes()); // file size
        b.extend_from_slice(&0u32.to_le_bytes()); // reserved
        b.extend_from_slice(&54u32.to_le_bytes()); // data offset
        b.extend_from_slice(&40u32.to_le_bytes()); // header size
        b.extend_from_slice(&2u32.to_le_bytes()); // width
        b.extend_from_slice(&3u32.to_le_bytes()); // height
        b.extend_from_slice(&1u16.to_le_bytes()); // planes
        b.extend_from_slice(&24u16.to_le_bytes()); // bits per pixel
        b.extend_from_slice(&0u32.to_le_bytes()); // compression
        b.extend_from_slice(&0u32.to_le_bytes()); // image size
        b.extend_from_slice(&(ppm_x as u32).to_le_bytes());
        b.extend_from_slice(&(ppm_y as u32).to_le_bytes());
        b
    }

    fn tiff_bytes(bits_per_sample: u16) -> Vec<u8> {
        let mut b = vec![b'I', b'I'];
        b.extend_from_slice(&42u16.to_le_bytes()); // magic
        b.extend_from_slice(&8u32.to_le_bytes()); // IFD offset
        b.extend_from_slice(&1u16.to_le_bytes()); // entry count
        b.extend_from_slice(&258u16.to_le_bytes()); // BitsPerSample tag
        b.extend_from_slice(&3u16.to_le_bytes()); // SHORT type
        b.extend_from_slice(&1u32.to_le_bytes()); // one value
        b.extend_from_slice(&bits_per_sample.to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes()); // pad to 4 bytes
        b.extend_from_slice(&0u32.to_le_bytes()); // next IFD
        b
    }

    #[test]
    fn reads_png_bit_depth_and_resolution() {
        let (dpi, bitonal) = png(&png_bytes(1, Some(3937)));
        assert!(bitonal);
        let (x, y) = dpi.unwrap();
        assert!(approx(x, 3937.0 * 0.0254));
        assert!(approx(y, 7874.0 * 0.0254));
    }

    #[test]
    fn reads_png_without_resolution_or_bit_depth() {
        let (dpi, bitonal) = png(&png_bytes(8, None));
        assert!(!bitonal);
        assert_eq!(dpi, None);
    }

    #[test]
    fn ignores_png_resolution_in_a_non_metre_unit() {
        let mut bytes = png_bytes(8, None);
        bytes.extend_from_slice(&9u32.to_be_bytes());
        bytes.extend_from_slice(b"pHYs");
        bytes.extend_from_slice(&100u32.to_be_bytes());
        bytes.extend_from_slice(&100u32.to_be_bytes());
        bytes.push(0); // unit 0 = aspect ratio only
        bytes.extend_from_slice(&[0; 4]);
        let (dpi, _) = png(&bytes);
        assert_eq!(dpi, None);
    }

    #[test]
    fn reads_jfif_resolution_in_dpi_and_dpcm() {
        let (dpi, bitonal) = jpeg(&jpeg_bytes(1, 96, 96));
        assert!(!bitonal);
        assert_eq!(dpi, Some((96.0, 96.0)));

        let (dpi, _) = jpeg(&jpeg_bytes(2, 100, 100));
        let (x, y) = dpi.unwrap();
        assert!(approx(x, 254.0));
        assert!(approx(y, 254.0));

        let (dpi, _) = jpeg(&jpeg_bytes(0, 96, 96));
        assert_eq!(dpi, None);
    }

    #[test]
    fn reads_bmp_resolution() {
        let (dpi, bitonal) = bmp(&bmp_bytes(3780, 3780));
        assert!(!bitonal);
        let (x, y) = dpi.unwrap();
        assert!(approx(x, 3780.0 * 0.0254));
        assert!(approx(y, 3780.0 * 0.0254));

        let (dpi, _) = bmp(&bmp_bytes(0, 0));
        assert_eq!(dpi, None);
    }

    #[test]
    fn reads_tiff_bit_depth() {
        assert!(tiff_bitonal(&tiff_bytes(1)));
        assert!(!tiff_bitonal(&tiff_bytes(8)));
        assert!(!tiff_bitonal(&tiff_bytes(24)));
        assert!(!tiff_bitonal(&[]));
    }
}
