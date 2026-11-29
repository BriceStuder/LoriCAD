//! Cleaning up a scanned picture: grey, invert, threshold, despeckle, smooth
//! and erase. Each works in place on straight-alpha RGBA pixels, rows from the
//! top, and never changes the picture's size, so a picture's place on the
//! drawing is the same before and after.
//!
//! Most scans are dark line work on a light ground, so "dark" is a luminance
//! under half and the background is the light colour.

/// The luminance of a pixel, 0 to 255 (Rec. 601 weights).
fn luma(p: &[u8]) -> u32 {
    (u32::from(p[0]) * 299 + u32::from(p[1]) * 587 + u32::from(p[2]) * 114) / 1000
}

/// Replace every colour by its grey.
pub fn grey(rgba: &mut [u8]) {
    for p in rgba.as_chunks_mut::<4>().0 {
        let l = luma(p) as u8;
        p[..3].fill(l);
    }
}

/// Swap light and dark: each colour channel becomes its complement.
pub fn invert(rgba: &mut [u8]) {
    for p in rgba.as_chunks_mut::<4>().0 {
        for channel in &mut p[..3] {
            *channel = 255 - *channel;
        }
    }
}

/// Black and white: pixels lighter than `level` (0 to 255) become white, the
/// rest black.
pub fn threshold(rgba: &mut [u8], level: u8) {
    for p in rgba.as_chunks_mut::<4>().0 {
        let v = if luma(p) > u32::from(level) { 255 } else { 0 };
        p[..3].fill(v);
    }
}

/// Make dark specks light: every group of touching dark pixels (eight ways)
/// of no more than `largest` pixels becomes the colour of the ground, which
/// is taken to be white. Lines and letters, which are bigger, stay.
pub fn despeckle(rgba: &mut [u8], width: u32, height: u32, largest: u32) {
    let (w, h) = (width as usize, height as usize);
    if w == 0 || h == 0 || rgba.len() < w * h * 4 {
        return;
    }
    let dark = |i: usize| luma(&rgba[i * 4..i * 4 + 4]) < 128;
    let mut seen = vec![false; w * h];
    let mut stack: Vec<usize> = Vec::new();
    let mut group: Vec<usize> = Vec::new();
    let mut speckled: Vec<usize> = Vec::new();
    for start in 0..w * h {
        if seen[start] || !dark(start) {
            continue;
        }
        group.clear();
        stack.push(start);
        seen[start] = true;
        let mut big = false;
        while let Some(i) = stack.pop() {
            if !big {
                group.push(i);
                big = group.len() > largest as usize;
                if big {
                    // Past the limit: keep walking only to mark the rest seen.
                    group.clear();
                }
            }
            let (x, y) = (i % w, i / w);
            for dy in -1i64..=1 {
                for dx in -1i64..=1 {
                    let (nx, ny) = (x as i64 + dx, y as i64 + dy);
                    if nx < 0 || ny < 0 || nx >= w as i64 || ny >= h as i64 {
                        continue;
                    }
                    let n = ny as usize * w + nx as usize;
                    if !seen[n] && dark(n) {
                        seen[n] = true;
                        stack.push(n);
                    }
                }
            }
        }
        if !big {
            speckled.extend_from_slice(&group);
        }
    }
    for i in speckled {
        rgba[i * 4..i * 4 + 3].fill(255);
    }
}

/// Smooth the picture with a 3 x 3 median on each colour channel, which
/// removes single-pixel noise and keeps edges.
pub fn smooth(rgba: &mut [u8], width: u32, height: u32) {
    let (w, h) = (width as usize, height as usize);
    if w == 0 || h == 0 || rgba.len() < w * h * 4 {
        return;
    }
    let source = rgba.to_vec();
    for y in 0..h {
        for x in 0..w {
            for channel in 0..3 {
                let mut around = [0u8; 9];
                let mut n = 0;
                for dy in -1i64..=1 {
                    for dx in -1i64..=1 {
                        let (nx, ny) = (x as i64 + dx, y as i64 + dy);
                        if nx >= 0 && ny >= 0 && nx < w as i64 && ny < h as i64 {
                            around[n] = source[(ny as usize * w + nx as usize) * 4 + channel];
                            n += 1;
                        }
                    }
                }
                around[..n].sort_unstable();
                rgba[(y * w + x) * 4 + channel] = around[n / 2];
            }
        }
    }
}

/// The colour of the picture's ground: white when its edge is mostly light,
/// else black. What an eraser paints.
pub fn ground(rgba: &[u8], width: u32, height: u32) -> [u8; 3] {
    let (w, h) = (width as usize, height as usize);
    if w == 0 || h == 0 || rgba.len() < w * h * 4 {
        return [255; 3];
    }
    let mut light = 0usize;
    let mut total = 0usize;
    let mut look = |x: usize, y: usize| {
        total += 1;
        if luma(&rgba[(y * w + x) * 4..(y * w + x) * 4 + 4]) >= 128 {
            light += 1;
        }
    };
    for x in 0..w {
        look(x, 0);
        look(x, h - 1);
    }
    for y in 1..h.saturating_sub(1) {
        look(0, y);
        look(w - 1, y);
    }
    if light * 2 >= total {
        [255; 3]
    } else {
        [0; 3]
    }
}

/// Paint `fill` over the pixels inside `polygon`, or outside it when
/// `outside`. The polygon is in the picture's grid: x to the right, y down,
/// a pixel's centre at (column + 0.5, row + 0.5).
pub fn erase(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    polygon: &[(f64, f64)],
    outside: bool,
    fill: [u8; 3],
) {
    let inside = crate::polygon_mask(width, height, polygon);
    for (p, inside) in rgba.as_chunks_mut::<4>().0.iter_mut().zip(inside) {
        if inside != outside {
            p[..3].copy_from_slice(&fill);
            p[3] = 255;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(rows: &[&str]) -> (Vec<u8>, u32, u32) {
        let h = rows.len() as u32;
        let w = rows[0].len() as u32;
        let mut rgba = Vec::new();
        for row in rows {
            for c in row.chars() {
                let v = if c == '#' { 0 } else { 255 };
                rgba.extend_from_slice(&[v, v, v, 255]);
            }
        }
        (rgba, w, h)
    }

    fn show(rgba: &[u8], width: u32) -> Vec<String> {
        rgba.chunks(width as usize * 4)
            .map(|row| {
                row.chunks(4)
                    .map(|p| if p[0] < 128 { '#' } else { '.' })
                    .collect()
            })
            .collect()
    }

    #[test]
    fn grey_invert_and_threshold_do_what_they_say() {
        let mut p = vec![200, 100, 50, 255];
        grey(&mut p);
        assert_eq!(p[0], p[1]);
        assert_eq!(p[1], p[2]);
        let mut p = vec![10, 20, 30, 77];
        invert(&mut p);
        assert_eq!(p, [245, 235, 225, 77], "alpha is left alone");
        let mut p = vec![100, 100, 100, 255, 160, 160, 160, 255];
        threshold(&mut p, 128);
        assert_eq!(p, [0, 0, 0, 255, 255, 255, 255, 255]);
    }

    #[test]
    fn specks_go_and_lines_stay() {
        let (mut rgba, w, h) = grid(&[
            "..........",
            ".#........",
            "..........",
            "...#####..",
            "..........",
            "......##..",
            "......##..",
            "..........",
        ]);
        despeckle(&mut rgba, w, h, 3);
        assert_eq!(
            show(&rgba, w),
            [
                "..........",
                "..........",
                "..........",
                "...#####..",
                "..........",
                "......##..",
                "......##..",
                "..........",
            ]
        );
    }

    #[test]
    fn a_diagonal_touch_joins_a_group() {
        let (mut rgba, w, h) = grid(&["#...", ".#..", "..#.", "...."]);
        despeckle(&mut rgba, w, h, 2);
        assert_eq!(
            show(&rgba, w)[0],
            "#...",
            "three touching pixels are a line"
        );
        despeckle(&mut rgba, w, h, 3);
        assert_eq!(show(&rgba, w)[0], "....");
    }

    #[test]
    fn smoothing_removes_a_lone_pixel_and_keeps_an_edge() {
        let (mut rgba, w, h) = grid(&["......", "..#...", "......", "......"]);
        smooth(&mut rgba, w, h);
        assert!(show(&rgba, w).iter().all(|r| !r.contains('#')));
        let (mut edge, w, h) = grid(&["###...", "###...", "###..."]);
        smooth(&mut edge, w, h);
        assert_eq!(show(&edge, w)[1], "###...");
    }

    #[test]
    fn the_ground_is_the_colour_of_the_edge() {
        let (light, w, h) = grid(&["..#.", ".##.", "...."]);
        assert_eq!(ground(&light, w, h), [255; 3]);
        let (mut dark, w, h) = grid(&["....", ".##.", "...."]);
        invert(&mut dark);
        assert_eq!(ground(&dark, w, h), [0; 3]);
    }

    #[test]
    fn erasing_paints_the_inside_or_the_outside() {
        let (mut a, w, h) = grid(&["####", "####", "####", "####"]);
        erase(
            &mut a,
            w,
            h,
            &[(1.0, 1.0), (3.0, 1.0), (3.0, 3.0), (1.0, 3.0)],
            false,
            [255; 3],
        );
        assert_eq!(show(&a, w), ["####", "#..#", "#..#", "####"]);
        let (mut b, w, h) = grid(&["####", "####", "####", "####"]);
        erase(
            &mut b,
            w,
            h,
            &[(1.0, 1.0), (3.0, 1.0), (3.0, 3.0), (1.0, 3.0)],
            true,
            [255; 3],
        );
        assert_eq!(show(&b, w), ["....", ".##.", ".##.", "...."]);
    }
}
