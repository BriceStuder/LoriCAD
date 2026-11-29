use std::sync::Arc;

/// A decoded raster image: straight (non-premultiplied) RGBA, row-major, top
/// row first. Cheap to clone (the pixels are behind an `Arc`).
#[derive(Clone)]
pub struct RasterBitmap {
    width: u32,
    height: u32,
    // A `Vec` behind the `Arc`, not `Arc<[u8]>`: that would copy the pixels.
    rgba: Arc<Vec<u8>>,
    bitonal: bool,
    dpi: Option<(f64, f64)>,
}

impl RasterBitmap {
    pub(crate) fn new(
        width: u32,
        height: u32,
        rgba: Vec<u8>,
        bitonal: bool,
        dpi: Option<(f64, f64)>,
    ) -> Self {
        debug_assert_eq!(rgba.len(), (width as usize) * (height as usize) * 4);
        RasterBitmap {
            width,
            height,
            rgba: Arc::new(rgba),
            bitonal,
            dpi,
        }
    }

    /// The same picture (size, resolution) with other pixels, which must be
    /// as many; `bitonal` says whether they are now black and white.
    pub fn with_pixels(&self, rgba: Vec<u8>, bitonal: bool) -> RasterBitmap {
        assert_eq!(rgba.len(), self.rgba.len(), "a bitmap keeps its size");
        RasterBitmap::new(self.width, self.height, rgba, bitonal, self.dpi)
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// The pixels as straight RGBA, four bytes per pixel, row-major.
    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }

    pub fn is_bitonal(&self) -> bool {
        self.bitonal
    }

    pub fn dpi(&self) -> Option<(f64, f64)> {
        self.dpi
    }

    /// A box-filtered copy no larger than `max_side` on its longest side; the
    /// same bitmap when it already fits. Pure and bounded.
    pub fn downsampled(&self, max_side: u32) -> RasterBitmap {
        let max_side = max_side.max(1);
        let longest = self.width.max(self.height);
        if longest <= max_side {
            return self.clone();
        }
        let scale = max_side as f64 / longest as f64;
        let new_w = ((self.width as f64 * scale).round() as u32).max(1);
        let new_h = ((self.height as f64 * scale).round() as u32).max(1);

        let mut out = vec![0u8; (new_w as usize) * (new_h as usize) * 4];
        for oy in 0..new_h {
            let y0 = ((oy as f64) * (self.height as f64) / (new_h as f64)).floor() as u32;
            let y1 = (((oy + 1) as f64) * (self.height as f64) / (new_h as f64))
                .ceil()
                .clamp(y0 as f64 + 1.0, self.height as f64) as u32;
            for ox in 0..new_w {
                let x0 = ((ox as f64) * (self.width as f64) / (new_w as f64)).floor() as u32;
                let x1 = (((ox + 1) as f64) * (self.width as f64) / (new_w as f64))
                    .ceil()
                    .clamp(x0 as f64 + 1.0, self.width as f64) as u32;
                // Colours are weighted by alpha, so a transparent pixel's
                // colour does not darken or tint its neighbours.
                let mut colour = [0u64; 3];
                let mut alpha = 0u64;
                let mut count = 0u64;
                for y in y0..y1 {
                    let row = y as usize * self.width as usize;
                    for x in x0..x1 {
                        let i = (row + x as usize) * 4;
                        let a = self.rgba[i + 3] as u64;
                        for (c, acc) in colour.iter_mut().enumerate() {
                            *acc += self.rgba[i + c] as u64 * a;
                        }
                        alpha += a;
                        count += 1;
                    }
                }
                let o = ((oy * new_w + ox) as usize) * 4;
                // A fully transparent block has no colour: black.
                for (c, acc) in colour.iter().enumerate() {
                    out[o + c] = acc.checked_div(alpha).unwrap_or(0) as u8;
                }
                out[o + 3] = (alpha / count) as u8;
            }
        }
        RasterBitmap::new(new_w, new_h, out, self.bitonal, self.dpi)
    }
}
