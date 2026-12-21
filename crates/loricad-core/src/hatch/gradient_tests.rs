use super::*;

const BLUE: [u8; 3] = [0, 0, 255];
const YELLOW: [u8; 3] = [255, 255, 0];

fn gradient(name: &str, angle: f64) -> HatchGradient {
    HatchGradient {
        name: name.to_owned(),
        angle,
        shift: 0.0,
        one_color: false,
        tint: 0.0,
        colors: vec![(0.0, BLUE), (1.0, YELLOW)],
    }
}

fn square(x: f64, y: f64, side: f64) -> Vec<Vec<Point>> {
    vec![vec![
        Point::new(x, y),
        Point::new(x + side, y),
        Point::new(x + side, y + side),
        Point::new(x, y + side),
    ]]
}

/// Points of the unit square, and the way from blue to yellow AutoCAD drew
/// there (the red channel of its plot of a blue-to-yellow square, angle 0,
/// centred), read from the gradients of a drawing made in AutoCAD.
const POINTS: [(f64, f64); 6] = [
    (0.1, 0.5),
    (0.3, 0.2),
    (0.5, 0.5),
    (0.7, 0.9),
    (0.95, 0.05),
    (0.25, 0.75),
];
const AUTOCAD: [(&str, [f64; 6]); 5] = [
    ("LINEAR", [0.094, 0.302, 0.498, 0.698, 0.953, 0.251]),
    ("CYLINDER", [0.286, 0.792, 0.996, 0.788, 0.141, 0.71]),
    ("INVCYLINDER", [0.71, 0.204, 0.0, 0.204, 0.859, 0.286]),
    (
        "INVHEMISPHERICAL",
        [0.471, 0.114, 0.286, 0.882, 0.251, 0.678],
    ),
    ("INVCURVED", [0.376, 0.082, 0.286, 0.859, 0.118, 0.643]),
];

#[test]
fn measured_kinds_match_autocad() {
    // Far from the origin and not of unit size, to show the box is used.
    let (x0, y0, side) = (1000.0, -40.0, 50.0);
    for (name, expected) in AUTOCAD {
        let shade = Shade::new(&gradient(name, 0.0), &square(x0, y0, side)).unwrap();
        assert!(shade.measured(), "{name}");
        for ((x, y), want) in POINTS.iter().zip(expected) {
            let got = shade.amount(Point::new(x0 + x * side, y0 + y * side));
            assert!(
                (got - want).abs() < 0.06,
                "{name} at ({x}, {y}): {got} vs {want}"
            );
            let rgb = shade.color_at(Point::new(x0 + x * side, y0 + y * side));
            assert!((f64::from(rgb[0]) / 255.0 - want).abs() < 0.06, "{name}");
        }
    }
}

#[test]
fn names_and_inversion() {
    assert_eq!(
        GradientKind::from_name("LINEAR"),
        (GradientKind::Linear, false)
    );
    assert_eq!(
        GradientKind::from_name("invcurved"),
        (GradientKind::Curved, true)
    );
    assert_eq!(
        GradientKind::from_name("INVSPHERICAL"),
        (GradientKind::Spherical, true)
    );
    assert_eq!(
        GradientKind::from_name("MYSTERY"),
        (GradientKind::Linear, false)
    );
    // A kind and its inverse add up to the whole way at every point.
    let fill = square(0.0, 0.0, 10.0);
    for kind in ["CYLINDER", "SPHERICAL", "HEMISPHERICAL", "CURVED"] {
        let plain = Shade::new(&gradient(kind, 0.0), &fill).unwrap();
        let inverse = Shade::new(&gradient(&format!("INV{kind}"), 0.0), &fill).unwrap();
        for (x, y) in POINTS {
            let p = Point::new(x * 10.0, y * 10.0);
            assert!(
                (plain.amount(p) + inverse.amount(p) - 1.0).abs() < 1e-12,
                "{kind}"
            );
        }
    }
}

#[test]
fn spherical_is_brightest_in_the_middle() {
    let shade = Shade::new(&gradient("SPHERICAL", 0.0), &square(0.0, 0.0, 2.0)).unwrap();
    assert_eq!(shade.color_at(Point::new(1.0, 1.0)), YELLOW);
    assert_eq!(shade.color_at(Point::new(0.0, 1.0)), BLUE);
    assert!(!shade.measured());
}

#[test]
fn a_turned_linear_gradient_runs_along_its_angle() {
    let shade = Shade::new(&gradient("LINEAR", FRAC_PI_2), &square(0.0, 0.0, 4.0)).unwrap();
    assert!(shade.amount(Point::new(2.0, 0.0)).abs() < 1e-9);
    assert!((shade.amount(Point::new(2.0, 4.0)) - 1.0).abs() < 1e-9);
    assert!((shade.amount(Point::new(0.0, 2.0)) - 0.5).abs() < 1e-9);
    assert!(!shade.measured());
}

#[test]
fn a_shift_moves_the_middle_left() {
    let mut g = gradient("CYLINDER", 0.0);
    g.shift = 1.0;
    let shade = Shade::new(&g, &square(0.0, 0.0, 4.0)).unwrap();
    assert!((shade.amount(Point::new(1.0, 2.0)) - 1.0).abs() < 1e-9);
    assert!(!shade.is_even());
}

#[test]
fn one_colour_takes_its_second_from_the_tint() {
    assert_eq!(tinted([200, 100, 0], 0.0), [0, 0, 0]);
    assert_eq!(tinted([200, 100, 0], 0.5), [200, 100, 0]);
    assert_eq!(tinted([200, 100, 0], 1.0), [255, 255, 255]);
    let mut g = gradient("LINEAR", 0.0);
    g.one_color = true;
    g.tint = 1.0;
    g.colors = vec![(0.0, [200, 100, 0])];
    let shade = Shade::new(&g, &square(0.0, 0.0, 1.0)).unwrap();
    assert_eq!(shade.color_at(Point::new(1.0, 0.5)), [255, 255, 255]);
}

#[test]
fn nothing_to_shade() {
    assert!(Shade::new(&gradient("LINEAR", 0.0), &[]).is_none());
    let mut g = gradient("LINEAR", 0.0);
    g.colors.clear();
    assert!(Shade::new(&g, &square(0.0, 0.0, 1.0)).is_none());
}

#[test]
fn refine_keeps_the_area_and_shortens_the_edges() {
    let t = [[
        Point::new(0.0, 0.0),
        Point::new(10.0, 0.0),
        Point::new(0.0, 10.0),
    ]];
    let area = |t: &[Point; 3]| {
        ((t[1].x - t[0].x) * (t[2].y - t[0].y) - (t[2].x - t[0].x) * (t[1].y - t[0].y)) / 2.0
    };
    let fine = refine(&t, 1.0);
    let total: f64 = fine.iter().map(area).sum();
    assert!((total - 50.0).abs() < 1e-9);
    assert!(fine.iter().all(|t| area(t) > 0.0));
    for t in &fine {
        for i in 0..3 {
            let (a, b) = (t[i], t[(i + 1) % 3]);
            assert!((a.x - b.x).hypot(a.y - b.y) <= 1.0 + 1e-9);
        }
    }
    assert!(refine(&t, 1e-6).len() <= MAX_REFINED);
    assert_eq!(refine(&t, f64::NAN).len(), 1);
}
