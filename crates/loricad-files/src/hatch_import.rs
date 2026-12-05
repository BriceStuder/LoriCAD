use loricad_core::hatch::{builtin, PatternLine, PatternType};
use loricad_core::Point;

/// Where a named pattern's origin must have been, if it is one we know:
/// AutoCAD bakes it into the line bases.
pub(crate) fn origin_of(
    name: &str,
    kind: PatternType,
    scale: f64,
    angle: f64,
    lines: &[PatternLine],
) -> Point {
    let known = builtin()
        .find(name)
        .filter(|d| kind == PatternType::Predefined && d.lines.len() == lines.len() && scale > 0.0);
    let (Some(def), Some(first)) = (known, lines.first()) else {
        return Point::default();
    };
    let own = def.lines[0].origin;
    let local = Point::new(own.0 * scale, own.1 * scale).rotated(Point::default(), angle);
    Point::new(first.base.x - local.x, first.base.y - local.y)
}
