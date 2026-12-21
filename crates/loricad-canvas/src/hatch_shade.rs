//! Gradient fills as triangles with a colour at each corner, for the tiles
//! and the GPU alike. The colours come from `loricad_core::hatch::Shade`;
//! both renderers blend linearly between corners, so a gradient that does
//! not change evenly is drawn on a mesh refined to a 48th of its box.

use loricad_core::hatch::{refine, HatchGradient, Shade};
use loricad_core::Point;

use crate::hatch_cache::SolidMesh;

/// Triangles in drawing coordinates, each with the colour of its corners.
pub struct Shaded {
    pub triangles: Vec<[Point; 3]>,
    pub colors: Vec<[[u8; 3]; 3]>,
}

/// The triangles of `mesh` in drawing coordinates.
pub(crate) fn triangles(mesh: &SolidMesh) -> Option<Vec<[Point; 3]>> {
    let at = |i: u32| {
        let v = mesh.vertices.get(i as usize)?;
        let (x, y) = (f64::from(v[0]), f64::from(v[1]));
        Some(Point::new(mesh.origin.x + x, mesh.origin.y + y))
    };
    mesh.indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|&[a, b, c]| Some([at(a)?, at(b)?, at(c)?]))
        .collect()
}

/// `gradient` laid over the area `fill`, drawn on `triangles` (which cover
/// it); `None` when it has no colour or no area.
pub(crate) fn shade(
    gradient: &HatchGradient,
    fill: &[Vec<Point>],
    triangles: Vec<[Point; 3]>,
) -> Option<Shaded> {
    let shade = Shade::new(gradient, fill)?;
    let triangles = if shade.is_even() {
        triangles
    } else {
        refine(&triangles, shade.fineness())
    };
    let colors = triangles
        .iter()
        .map(|t| t.map(|p| shade.color_at(p)))
        .collect();
    Some(Shaded { triangles, colors })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient(name: &str) -> HatchGradient {
        HatchGradient {
            name: name.to_owned(),
            angle: 0.0,
            shift: 0.0,
            one_color: false,
            tint: 0.0,
            colors: vec![(0.0, [0, 0, 255]), (1.0, [255, 255, 0])],
        }
    }

    fn square() -> (Vec<Vec<Point>>, Vec<[Point; 3]>) {
        let [a, b, c, d] =
            [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)].map(|(x, y)| Point::new(x, y));
        (vec![vec![a, b, c, d]], vec![[a, b, c], [a, c, d]])
    }

    #[test]
    fn linear_keeps_the_mesh_and_colours_its_corners() {
        let (fill, triangles) = square();
        let shaded = shade(&gradient("LINEAR"), &fill, triangles).unwrap();
        assert_eq!(shaded.triangles.len(), 2);
        assert_eq!(
            shaded.colors[0],
            [[0, 0, 255], [255, 255, 0], [255, 255, 0]]
        );
    }

    #[test]
    fn curved_kinds_are_refined() {
        let (fill, triangles) = square();
        let shaded = shade(&gradient("CYLINDER"), &fill, triangles).unwrap();
        assert!(shaded.triangles.len() > 1000);
        assert_eq!(shaded.triangles.len(), shaded.colors.len());
    }
}
