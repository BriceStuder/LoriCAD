//! What the geometry property tests share: small helpers, a tolerance that
//! grows with the size of the numbers, and the strategies that make shapes.

#![allow(dead_code)]

use std::f64::consts::TAU;

use loricad_core::{Entity, Point};
use proptest::prelude::*;

pub fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

pub fn dist(a: Point, b: Point) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

pub fn along(from: Point, angle: f64, length: f64) -> Point {
    p(from.x + angle.cos() * length, from.y + angle.sin() * length)
}

/// How near two results must be: a millionth of the size of the numbers.
pub fn tol(scale: f64) -> f64 {
    1e-6 * (1.0 + scale.abs())
}

/// Distance from `q` to the infinite line through `a` and `b`.
pub fn to_carrier(a: Point, b: Point, q: Point) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    ((q.x - a.x) * dy - (q.y - a.y) * dx).abs() / dx.hypot(dy)
}

pub fn ends(e: &Entity) -> Option<(Point, Point)> {
    match e {
        Entity::Line { start, end } => Some((*start, *end)),
        Entity::Arc {
            center,
            radius,
            start,
            end,
        } => Some((
            along(*center, *start, *radius),
            along(*center, *end, *radius),
        )),
        _ => None,
    }
}

pub fn coordinate() -> impl Strategy<Value = f64> {
    -2000.0..2000.0
}

pub fn point() -> impl Strategy<Value = Point> {
    (coordinate(), coordinate()).prop_map(|(x, y)| p(x, y))
}

pub fn angle() -> impl Strategy<Value = f64> {
    0.0..TAU
}

/// A line from a point, at an angle, of a length.
pub fn line() -> impl Strategy<Value = (Point, Point)> {
    (point(), angle(), 0.5..800.0).prop_map(|(a, turn, length)| (a, along(a, turn, length)))
}

/// An arc: centre, radius, start angle and a sweep short of a full turn.
pub fn arc() -> impl Strategy<Value = (Point, f64, f64, f64)> {
    (point(), 1.0..500.0, angle(), 0.2..(TAU - 0.2))
}

pub fn arc_entity(center: Point, radius: f64, start: f64, sweep: f64) -> Entity {
    Entity::Arc {
        center,
        radius,
        start,
        end: (start + sweep) % TAU,
    }
}
