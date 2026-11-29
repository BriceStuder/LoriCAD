//! Brightness and contrast, applied to a picture's pixels.
//!
//! Both run 0 to 100 with 50 meaning "unchanged", as an image's settings do.
//! They work on the stored (gamma-encoded) channel values, the way a picture
//! editor's two sliders do, and leave alpha alone:
//!
//! - contrast scales a channel about mid grey: 0 flattens everything to grey,
//!   50 leaves it, 100 multiplies the distance from grey by four;
//! - brightness then moves it by up to half the range either way: 0 is
//!   half a range darker, 100 half a range lighter.
//!
//! This curve is OpenDraft's own; AutoCAD does not publish its curve.

/// The two settings that leave a picture as it is.
pub const NEUTRAL: u8 = 50;

/// Whether these settings change nothing.
pub fn is_neutral(brightness: u8, contrast: u8) -> bool {
    brightness == NEUTRAL && contrast == NEUTRAL
}

/// What each channel value becomes.
pub(crate) fn curve(brightness: u8, contrast: u8) -> [u8; 256] {
    let gain = match contrast.min(100) {
        c if c <= 50 => f32::from(c) / 50.0,
        c => 1.0 + f32::from(c - 50) / 50.0 * 3.0,
    };
    let offset = (f32::from(brightness.min(100)) - 50.0) / 50.0 * 0.5;
    let mut table = [0u8; 256];
    for (value, out) in table.iter_mut().enumerate() {
        let v = value as f32 / 255.0;
        let adjusted = ((v - 0.5) * gain + 0.5 + offset).clamp(0.0, 1.0);
        *out = (adjusted * 255.0).round() as u8;
    }
    table
}

/// Apply brightness and contrast to straight-alpha RGBA pixels in place.
pub fn adjust_rgba(rgba: &mut [u8], brightness: u8, contrast: u8) {
    if is_neutral(brightness, contrast) {
        return;
    }
    let table = curve(brightness, contrast);
    for pixel in rgba.as_chunks_mut::<4>().0 {
        for channel in &mut pixel[..3] {
            *channel = table[usize::from(*channel)];
        }
    }
}

/// Make the light pixels of a black-and-white picture transparent, for
/// `TRANSPARENCY`: in a bitonal picture the background is the light colour
/// and the drawing shows through it. Straight-alpha RGBA, in place.
pub fn clear_background(rgba: &mut [u8]) {
    for pixel in rgba.as_chunks_mut::<4>().0 {
        let light = u16::from(pixel[0]) + u16::from(pixel[1]) + u16::from(pixel[2]) >= 3 * 128;
        if light {
            pixel[3] = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neutral_settings_change_nothing() {
        let mut pixels = vec![10, 20, 30, 255, 200, 150, 100, 7];
        let before = pixels.clone();
        adjust_rgba(&mut pixels, 50, 50);
        assert_eq!(pixels, before);
        let table = curve(50, 50);
        assert!((0..=255u8).all(|v| table[usize::from(v)] == v));
    }

    #[test]
    fn brightness_lightens_and_darkens_and_alpha_is_left_alone() {
        let mut lighter = vec![100, 100, 100, 77];
        adjust_rgba(&mut lighter, 100, 50);
        assert!(lighter[0] > 100 && lighter[3] == 77);
        let mut darker = vec![100, 100, 100, 77];
        adjust_rgba(&mut darker, 0, 50);
        assert!(darker[0] < 100 && darker[3] == 77);
        // The extremes are half a range away, and never wrap.
        let mut white = vec![250, 250, 250, 255];
        adjust_rgba(&mut white, 100, 50);
        assert_eq!(white[..3], [255, 255, 255]);
    }

    #[test]
    fn contrast_spreads_or_flattens_about_mid_grey() {
        let mut spread = vec![64, 192, 128, 255];
        adjust_rgba(&mut spread, 50, 100);
        assert!(spread[0] < 64 && spread[1] > 192);
        assert!((i32::from(spread[2]) - 128).abs() <= 2, "mid grey stays");
        let mut flat = vec![0, 255, 90, 255];
        adjust_rgba(&mut flat, 50, 0);
        assert!(flat[..3].iter().all(|c| (127..=128).contains(c)));
    }

    #[test]
    fn light_pixels_become_clear_and_dark_ones_stay() {
        let mut pixels = vec![
            0, 0, 0, 255, 255, 255, 255, 255, 200, 200, 200, 255, 90, 90, 90, 255,
        ];
        clear_background(&mut pixels);
        let alphas: Vec<u8> = pixels.chunks(4).map(|p| p[3]).collect();
        assert_eq!(alphas, vec![255, 0, 0, 255]);
        assert_eq!(pixels[4..7], [255, 255, 255], "colour is kept");
    }

    #[test]
    fn the_curve_never_goes_backwards() {
        for (b, c) in [(0, 0), (0, 100), (100, 0), (100, 100), (30, 80), (75, 20)] {
            let table = curve(b, c);
            assert!(table.windows(2).all(|w| w[0] <= w[1]), "{b} {c}");
        }
    }

    #[test]
    fn values_above_100_are_taken_as_100() {
        assert_eq!(curve(200, 200), curve(100, 100));
    }
}
