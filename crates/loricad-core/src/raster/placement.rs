//! The size an attached picture starts at.

use crate::InsertUnits;

use super::settings::RasterUnits;

/// The size of one pixel in drawing units when a picture is attached at scale
/// 1, as AutoCAD does it: a picture that carries its resolution is attached at
/// its real size, one pixel being an inch divided by the dots per inch, in the
/// drawing's unit; any other picture (no resolution, or a drawing with no
/// unit) has one pixel to a drawing unit.
///
/// The unit is the one `RASTERVARIABLES` names, or else the drawing's own
/// `INSUNITS`.
pub fn attach_pixel_size(
    dpi: Option<(f64, f64)>,
    insert_units: InsertUnits,
    raster_units: RasterUnits,
) -> (f64, f64) {
    const NATURAL: (f64, f64) = (1.0, 1.0);
    let metres_per_unit = raster_units
        .millimetres()
        .map(|mm| mm / 1000.0)
        .or_else(|| insert_units.metres());
    let (Some((dpi_x, dpi_y)), Some(unit)) = (dpi, metres_per_unit) else {
        return NATURAL;
    };
    let usable = |v: f64| v.is_finite() && v > 0.0;
    if !usable(dpi_x) || !usable(dpi_y) || !usable(unit) {
        return NATURAL;
    }
    let (x, y) = (0.0254 / dpi_x / unit, 0.0254 / dpi_y / unit);
    if usable(x) && usable(y) {
        (x, y)
    } else {
        NATURAL
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn units(code: i64) -> InsertUnits {
        InsertUnits::from_code(code).unwrap()
    }

    #[test]
    fn a_picture_with_a_resolution_is_attached_at_its_real_size() {
        // 254 dpi is 0.1 mm a pixel; the drawing is in millimetres (code 4).
        let (x, y) = attach_pixel_size(Some((254.0, 254.0)), units(4), RasterUnits::None);
        assert!((x - 0.1).abs() < 1e-12 && (y - 0.1).abs() < 1e-12);
        // 96 dpi in inches (code 1).
        let (x, _) = attach_pixel_size(Some((96.0, 96.0)), units(1), RasterUnits::None);
        assert!((x - 1.0 / 96.0).abs() < 1e-12);
    }

    #[test]
    fn the_raster_unit_wins_over_the_drawings() {
        let (x, _) = attach_pixel_size(
            Some((254.0, 254.0)),
            InsertUnits::UNITLESS,
            RasterUnits::Millimeter,
        );
        assert!((x - 0.1).abs() < 1e-12);
        let (x, _) = attach_pixel_size(Some((254.0, 254.0)), units(6), RasterUnits::Millimeter);
        assert!((x - 0.1).abs() < 1e-12, "not metres: {x}");
    }

    #[test]
    fn with_no_resolution_or_no_unit_a_pixel_is_a_unit() {
        let natural = (1.0, 1.0);
        assert_eq!(
            attach_pixel_size(None, units(4), RasterUnits::None),
            natural
        );
        assert_eq!(
            attach_pixel_size(Some((96.0, 96.0)), InsertUnits::UNITLESS, RasterUnits::None),
            natural
        );
        for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(
                attach_pixel_size(Some((bad, 96.0)), units(4), RasterUnits::None),
                natural
            );
        }
    }
}
