//! Finding how much a scanned page is turned from square.
//!
//! The dark pixels of text and drawn lines lie in rows. At the right angle
//! those rows line up, so the dark pixels fall into few, crowded bands: the
//! angle that makes the bands most uneven (the sum of squares of the band
//! counts) is the page's skew.

/// The most dark pixels looked at: more are thinned evenly.
const MOST_POINTS: usize = 200_000;
/// How far either way the page may be turned, in degrees.
const MOST_DEGREES: f64 = 15.0;

/// The angle, in degrees, the page's lines are turned counterclockwise as it
/// is seen (lines rising to the right are positive), from `-15` to `15`.
/// Turn the picture by the opposite to square it. `None` when there is too
/// little dark line work to tell, or no angle stands out.
pub fn estimate_skew(rgba: &[u8], width: u32, height: u32) -> Option<f64> {
    let (w, h) = (width as usize, height as usize);
    if w < 8 || h < 8 || rgba.len() < w * h * 4 {
        return None;
    }
    let mut dark: Vec<(f64, f64)> = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let p = &rgba[(y * w + x) * 4..(y * w + x) * 4 + 4];
            let luma =
                (u32::from(p[0]) * 299 + u32::from(p[1]) * 587 + u32::from(p[2]) * 114) / 1000;
            if p[3] > 0 && luma < 128 {
                dark.push((x as f64, y as f64));
            }
        }
    }
    if dark.len() < 50 {
        return None;
    }
    if dark.len() > MOST_POINTS {
        let every = dark.len().div_ceil(MOST_POINTS);
        dark = dark.into_iter().step_by(every).collect();
    }
    let reach = (w + h) as f64;
    let score = |degrees: f64| -> f64 {
        // Image rows run down, so a line turned counterclockwise as seen
        // falls to the left; shear each point onto the row it would have.
        let slope = (-degrees).to_radians().tan();
        let bands = (h as f64 + reach) as usize + 2;
        let mut count = vec![0u32; bands];
        for &(x, y) in &dark {
            let row = y - x * slope + reach / 2.0;
            if row >= 0.0 && (row as usize) < bands {
                count[row as usize] += 1;
            }
        }
        count.iter().map(|c| f64::from(*c) * f64::from(*c)).sum()
    };
    let mut best = (0.0f64, f64::MIN);
    let mut total = 0.0;
    let mut tried = 0.0;
    let mut degrees = -MOST_DEGREES;
    while degrees <= MOST_DEGREES + 1e-9 {
        let s = score(degrees);
        total += s;
        tried += 1.0;
        if s > best.1 {
            best = (degrees, s);
        }
        degrees += 0.5;
    }
    // Nothing stands out against the angles all about it.
    if best.1 < 1.3 * (total / tried) {
        return None;
    }
    let mut fine = best;
    let mut degrees = best.0 - 0.5;
    while degrees <= best.0 + 0.5 + 1e-9 {
        let s = score(degrees);
        if s > fine.1 {
            fine = (degrees, s);
        }
        degrees += 0.05;
    }
    Some(fine.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Horizontal lines (and a few short ones) turned `degrees`
    /// counterclockwise as seen, on a white page.
    fn page(degrees: f64) -> (Vec<u8>, u32, u32) {
        let (w, h) = (500usize, 400usize);
        let mut rgba = vec![255u8; w * h * 4];
        let slope = degrees.to_radians().tan();
        for line in 0..9 {
            let y0 = 60.0 + line as f64 * 35.0;
            for x in 0..w {
                // Image rows run down: a line rising to the right has y falling.
                let y = (y0 - x as f64 * slope).round();
                if y >= 0.0 && (y as usize) < h {
                    let at = (y as usize * w + x) * 4;
                    rgba[at..at + 3].fill(0);
                }
            }
        }
        (rgba, w as u32, h as u32)
    }

    #[test]
    fn the_angle_of_a_turned_page_is_found() {
        for degrees in [0.0, 3.0, -4.5, 9.0, -12.0] {
            let (rgba, w, h) = page(degrees);
            let found = estimate_skew(&rgba, w, h).unwrap_or_else(|| panic!("none for {degrees}"));
            assert!((found - degrees).abs() < 0.3, "{degrees}: found {found}");
        }
    }

    #[test]
    fn a_blank_page_or_noise_has_no_skew_to_report() {
        assert_eq!(estimate_skew(&vec![255u8; 100 * 100 * 4], 100, 100), None);
        let mut noise = vec![255u8; 200 * 200 * 4];
        let mut seed = 12345u32;
        for p in noise.as_chunks_mut::<4>().0 {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            if seed >> 28 < 2 {
                p[..3].fill(0);
            }
        }
        assert_eq!(estimate_skew(&noise, 200, 200), None);
    }
}
