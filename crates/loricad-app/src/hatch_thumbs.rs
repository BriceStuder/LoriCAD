//! The pictures of the patterns in the Hatch Creation tab: each pattern drawn
//! in a square by the hatch code itself (`loricad_core::hatch`), so a picture
//! is what the pattern really draws. Kept per pattern and size, since they
//! never change.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use eframe::egui::{pos2, Color32, Painter, Rect, Stroke};
use loricad_core::hatch::{
    builtin, loops_and_sources, HatchEntity, HatchFill, HatchLimits, HatchPattern, PatternDef,
    PatternError, PatternType,
};
use loricad_core::{Entity, Point};

use crate::hatch_memory::FillChoice;

/// What a picture draws, in a unit square (y up).
#[derive(Debug, Default, PartialEq)]
pub struct Picture {
    pub solid: bool,
    pub strokes: Vec<[Point; 2]>,
    pub dots: Vec<Point>,
}

/// How many pattern units the side of a picture shows: few enough that a
/// small picture is not a grey blur, as in AutoCAD's gallery.
pub fn side_for(pixels: f32) -> f64 {
    if pixels < 40.0 {
        0.6
    } else {
        1.0
    }
}

/// `fill` drawn in a square `side` pattern units wide, at scale 1 and angle
/// 0 (a user-defined fill: lines a tenth of the side apart). The units are
/// inches: a metric pattern is sized as in an inch drawing, so every picture
/// shows its pattern at the same size on paper.
pub fn picture(fill: &FillChoice, side: f64) -> Picture {
    let pattern = match fill {
        FillChoice::Solid | FillChoice::Gradient(_) => {
            return Picture {
                solid: true,
                ..Picture::default()
            }
        }
        FillChoice::UserDefined => {
            HatchPattern::user_defined(side / 10.0, 0.0, false, Point::default())
        }
        FillChoice::Named(name) => match builtin().find(name) {
            Some(def) => return picture_of(def, side),
            None => return Picture::default(),
        },
    };
    drawn(pattern, side)
}

/// `def` drawn as [`picture`] draws a named pattern: a library pattern, say.
/// A pattern too coarse to show a few repeats in the square (blockwork at
/// 200 mm, say) is drawn smaller, so the picture still says what it is.
pub fn picture_of(def: &PatternDef, side: f64) -> Picture {
    picture_sized(def, side, false)
}

/// `def` drawn at its real size when `true_size`, however coarse it is;
/// otherwise as [`picture_of`] draws it.
fn picture_sized(def: &PatternDef, side: f64, true_size: bool) -> Picture {
    let inches = def.for_drawing(false);
    let scale = if true_size {
        1.0
    } else {
        fit_scale(&inches, side)
    };
    let pattern = HatchPattern::from_definition(
        &inches,
        PatternType::Predefined,
        scale,
        0.0,
        Point::default(),
    );
    drawn(pattern, side)
}

/// How many repeats of a pattern a picture shows at least.
const REPEATS: f64 = 3.0;

/// The scale that fits [`REPEATS`] repeats of `def` in a square `side` wide:
/// 1 when they already fit. A repeat is the larger of a line family's
/// spacing and the length of its dash sequence.
fn fit_scale(def: &PatternDef, side: f64) -> f64 {
    let repeat = def
        .lines
        .iter()
        .map(|l| {
            let dashes: f64 = l.dashes.iter().map(|d| d.abs()).sum();
            l.delta.1.abs().max(dashes)
        })
        .fold(0.0, f64::max);
    if repeat * REPEATS > side {
        side / (repeat * REPEATS)
    } else {
        1.0
    }
}

fn drawn(pattern: Result<HatchPattern, PatternError>, side: f64) -> Picture {
    let Ok(pattern) = pattern else {
        return Picture::default();
    };
    let square = Entity::Rectangle {
        min: Point::new(0.0, 0.0),
        max: Point::new(side, side),
    };
    let Ok((loops, _)) = loops_and_sources(&[square], 1e-9) else {
        return Picture::default();
    };
    let loops = loops.into_iter().map(|(l, _)| l).collect();
    let hatch = HatchEntity::new(loops, HatchFill::Pattern(pattern));
    let Ok(drawn) = hatch.evaluate(side * 1e-6, &HatchLimits::preview()) else {
        return Picture::default();
    };
    let unit = |p: Point| Point::new(p.x / side, p.y / side);
    Picture {
        solid: false,
        strokes: drawn
            .strokes
            .iter()
            .map(|[a, b]| [unit(*a), unit(*b)])
            .collect(),
        dots: drawn.dots.iter().map(|p| unit(*p)).collect(),
    }
}

type Cache = Mutex<HashMap<(String, u64), Arc<Picture>>>;

/// A picture, kept once made: by `key`, which says what it shows.
fn cached(key: String, side: f64, make: impl FnOnce() -> Picture) -> Arc<Picture> {
    static CACHE: OnceLock<Cache> = OnceLock::new();
    let key = (key, side.to_bits());
    let cache = CACHE.get_or_init(Cache::default);
    if let Some(found) = cache.lock().ok().and_then(|c| c.get(&key).cloned()) {
        return found;
    }
    let made = Arc::new(make());
    if let Ok(mut c) = cache.lock() {
        c.insert(key, made.clone());
    }
    made
}

/// Paint `fill`'s picture into `rect`, in `color`.
pub fn paint(painter: &Painter, rect: Rect, fill: &FillChoice, color: Color32) {
    let side = side_for(rect.width());
    let picture = cached(format!("{fill:?}"), side, || picture(fill, side));
    paint_picture(painter, rect, &picture, color);
}

/// Paint the picture of pattern `def` (a library pattern's) into `rect`; at
/// its real size when `true_size`, else a coarse one drawn smaller.
pub fn paint_def(painter: &Painter, rect: Rect, def: &PatternDef, color: Color32, true_size: bool) {
    let side = side_for(rect.width());
    let key = format!("def {} {true_size} {}", def.metric, def.to_pat());
    let picture = cached(key, side, || picture_sized(def, side, true_size));
    paint_picture(painter, rect, &picture, color);
}

fn paint_picture(painter: &Painter, rect: Rect, picture: &Picture, color: Color32) {
    if picture.solid {
        painter.rect_filled(rect, 0.0, color);
        return;
    }
    let painter = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
    let at = |p: Point| {
        pos2(
            rect.left() + p.x as f32 * rect.width(),
            rect.bottom() - p.y as f32 * rect.height(),
        )
    };
    let stroke = Stroke::new(1.0, color);
    for [a, b] in &picture.strokes {
        painter.line_segment([at(*a), at(*b)], stroke);
    }
    for p in &picture.dots {
        painter.circle_filled(at(*p), 0.8, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pattern_draws_something_inside_its_square() {
        let mut fills = vec![FillChoice::UserDefined];
        fills.extend(builtin().names().map(|n| FillChoice::Named(n.to_owned())));
        for fill in fills {
            for side in [side_for(30.0), side_for(64.0)] {
                let p = picture(&fill, side);
                assert!(!p.solid);
                assert!(!p.strokes.is_empty(), "{fill:?} draws nothing");
                let inside = |q: &Point| {
                    (-1e-6..=1.0 + 1e-6).contains(&q.x) && (-1e-6..=1.0 + 1e-6).contains(&q.y)
                };
                assert!(p.strokes.iter().flatten().all(inside), "{fill:?}");
            }
        }
        assert!(picture(&FillChoice::Solid, 1.0).solid);
    }

    #[test]
    fn a_coarse_pattern_is_drawn_smaller_to_show_a_few_repeats() {
        let blocks = loricad_core::hatch::PatternCatalog::parse(
            "*BLOCKS, 390 x 190
0, 0,0, 0,200
90, 0,0, 200,200, 200,-200
",
        )
        .in_millimetres();
        let def = &blocks.patterns[0];
        // 200 mm is about 7.9 inches, far wider than the square.
        let p = picture_of(def, 1.0);
        let horizontal = p.strokes.iter().filter(|[a, b]| a.y == b.y).count();
        assert!(horizontal >= 3, "{horizontal} rows of blocks");
        // A fine pattern keeps its size.
        let fine = builtin()
            .find("ANSI31")
            .cloned()
            .map(|d| fit_scale(&d, 1.0));
        assert_eq!(fine, Some(1.0));
        // At its real size, it shows one joint at most.
        let real = picture_sized(def, 1.0, true);
        assert!(real.strokes.iter().filter(|[a, b]| a.y == b.y).count() <= 1);
    }

    #[test]
    fn ansi31_is_diagonal_lines_an_eighth_apart() {
        let p = picture(&FillChoice::Named("ANSI31".into()), 1.0);
        assert!(p
            .strokes
            .iter()
            .all(|[a, b]| { ((b.y - a.y) - (b.x - a.x)).abs() < 1e-9 }));
        // An eighth of a unit apart across 45°: about 11 lines in the square.
        assert!((10..=13).contains(&p.strokes.len()), "{}", p.strokes.len());
    }
}
