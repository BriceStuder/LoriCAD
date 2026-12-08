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
        FillChoice::Solid => {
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
pub fn picture_of(def: &PatternDef, side: f64) -> Picture {
    let pattern = HatchPattern::from_definition(
        &def.for_drawing(false),
        PatternType::Predefined,
        1.0,
        0.0,
        Point::default(),
    );
    drawn(pattern, side)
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

/// Paint the picture of pattern `def` (a library pattern's) into `rect`.
pub fn paint_def(painter: &Painter, rect: Rect, def: &PatternDef, color: Color32) {
    let side = side_for(rect.width());
    let key = format!("def {} {}", def.metric, def.to_pat());
    let picture = cached(key, side, || picture_of(def, side));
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
