//! The unit settings in a DXF header: `$LUNITS`, `$LUPREC`, `$AUNITS`,
//! `$AUPREC`, `$ANGDIR`, `$ANGBASE`, `$INSUNITS` and `$MEASUREMENT`.

use loricad_core::{AngleFormat, InsertUnits, LengthFormat, Units};

/// The header variables to write, as (name, group code, value). `$INSUNITS`
/// and `$MEASUREMENT` are not among them: R12 has no such variables, so the
/// writer says the insertion units were left out, and a metric drawing is
/// always written as R2000.
pub(super) fn header(units: &Units) -> [(&'static str, i32, String); 6] {
    [
        ("$LUNITS", 70, units.length.code().to_string()),
        ("$LUPREC", 70, units.length_precision.to_string()),
        ("$AUNITS", 70, units.angle.code().to_string()),
        ("$AUPREC", 70, units.angle_precision.to_string()),
        ("$ANGDIR", 70, i32::from(units.clockwise).to_string()),
        ("$ANGBASE", 50, units.base_angle.to_degrees().to_string()),
    ]
}

/// The units a header's groups (code, value) set. What is missing or unusable
/// keeps its default. Also whether the file's `$MEASUREMENT` disagreed with
/// its unit: the drawing takes the one its unit gives ([`Units::metric`]).
pub(super) fn read_header<'a>(groups: impl Iterator<Item = (i32, &'a str)>) -> (Units, bool) {
    let mut units = Units::default();
    let mut measurement = None;
    let mut variable = "";
    for (code, value) in groups {
        if code == 9 {
            variable = value;
            continue;
        }
        let int = || value.parse::<i64>().ok();
        match variable {
            "$LUNITS" => {
                units.length = int()
                    .and_then(LengthFormat::from_code)
                    .unwrap_or(units.length)
            }
            "$LUPREC" => units.length_precision = precision(value, units.length_precision),
            "$AUNITS" => {
                units.angle = int()
                    .and_then(AngleFormat::from_code)
                    .unwrap_or(units.angle)
            }
            "$AUPREC" => units.angle_precision = precision(value, units.angle_precision),
            "$ANGDIR" => units.clockwise = int() == Some(1),
            "$ANGBASE" => {
                if let Some(degrees) = value.parse::<f64>().ok().filter(|v| v.is_finite()) {
                    units.base_angle = degrees.to_radians();
                }
            }
            "$INSUNITS" => {
                units.insert = int()
                    .and_then(InsertUnits::from_code)
                    .unwrap_or(units.insert)
            }
            "$MEASUREMENT" => measurement = int().map(|m| m == 1),
            _ => {}
        }
        // A variable's value is the one group after its name.
        variable = "";
    }
    let units = units.sanitized();
    let disagrees = measurement.is_some_and(|metric| metric != units.metric());
    (units, disagrees)
}

fn precision(value: &str, otherwise: u8) -> u8 {
    value.parse().unwrap_or(otherwise)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_header_sets_the_units() {
        let groups = [
            (9, "$ACADVER"),
            (1, "AC1027"),
            (9, "$LUNITS"),
            (70, "4"),
            (9, "$LUPREC"),
            (70, "3"),
            (9, "$AUNITS"),
            (70, "1"),
            (9, "$AUPREC"),
            (70, "2"),
            (9, "$ANGDIR"),
            (70, "1"),
            (9, "$ANGBASE"),
            (50, "90.0"),
            (9, "$INSUNITS"),
            (70, "4"),
            (9, "$MEASUREMENT"),
            (70, "1"),
        ];
        let (units, corrected) = read_header(groups.into_iter());
        assert_eq!(units.length, LengthFormat::Architectural);
        assert_eq!((units.length_precision, units.angle_precision), (3, 2));
        assert_eq!(units.angle, AngleFormat::DegreesMinutesSeconds);
        assert!(units.clockwise);
        assert!((units.base_angle - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
        assert_eq!(units.insert.code(), 4);
        assert!(units.metric() && !corrected);
    }

    #[test]
    fn a_measurement_that_disagrees_with_the_unit_is_replaced() {
        let read = |insunits: &'static str, measurement: &'static str| {
            let groups = [
                (9, "$INSUNITS"),
                (70, insunits),
                (9, "$MEASUREMENT"),
                (70, measurement),
            ];
            let (units, corrected) = read_header(groups.into_iter());
            (units.metric(), corrected)
        };
        assert_eq!(read("4", "0"), (true, true), "millimetres, imperial sizes");
        assert_eq!(read("1", "1"), (false, true), "inches, ISO sizes");
        assert_eq!(read("0", "0"), (true, true), "unitless takes the ISO sizes");
        assert_eq!(read("1", "0"), (false, false));
        let unitless = [(9, "$INSUNITS"), (70, "0")];
        assert!(!read_header(unitless.into_iter()).1, "none said");
    }

    #[test]
    fn missing_or_bad_values_keep_the_defaults() {
        let groups = [(9, "$LUNITS"), (70, "99"), (9, "$LUPREC"), (70, "x")];
        assert_eq!(read_header(groups.into_iter()).0, Units::default());
        assert_eq!(read_header(std::iter::empty()).0, Units::default());
    }

    #[test]
    fn written_variables_read_back() {
        let units = Units {
            length: LengthFormat::Engineering,
            length_precision: 5,
            angle: AngleFormat::Gradians,
            angle_precision: 1,
            clockwise: true,
            base_angle: 1.0,
            ..Units::default()
        };
        let header = header(&units);
        let groups = header
            .iter()
            .flat_map(|(name, code, value)| [(9, name.to_string()), (*code, value.clone())]);
        let groups: Vec<_> = groups.collect();
        let (back, _) = read_header(groups.iter().map(|(c, v)| (*c, v.as_str())));
        assert_eq!(back.length, units.length);
        assert_eq!(back.angle, units.angle);
        assert_eq!(back.clockwise, units.clockwise);
        assert!((back.base_angle - 1.0).abs() < 1e-9);
        assert_eq!((back.length_precision, back.angle_precision), (5, 1));
    }

    #[test]
    fn a_drawing_with_a_unit_is_saved_as_dxf_2000_and_keeps_it() {
        for (code, metric) in [(4, true), (1, false)] {
            let mut document = loricad_core::Document::default();
            document.set_units(Units {
                insert: InsertUnits::from_code(code).unwrap(),
                ..Units::default()
            });
            // A blank drawing would otherwise go to R12, which has no INSUNITS.
            let encoded = super::super::write::write(&document).unwrap();
            let text = String::from_utf8_lossy(&encoded.bytes).into_owned();
            assert!(text.contains("AC1015"));
            let measurement = format!("$MEASUREMENT\r\n 70\r\n{}\r\n", u8::from(metric));
            assert!(text.contains(&measurement), "{code}");
            let loaded = super::super::read::read(&encoded.bytes).unwrap();
            assert_eq!(loaded.document.units().insert.code(), code);
            assert_eq!(loaded.document.units().metric(), metric);
            assert!(!loaded.measurement_corrected);
        }
        let unitless = loricad_core::Document::default();
        let encoded = super::super::write::write(&unitless).unwrap();
        assert!(String::from_utf8_lossy(&encoded.bytes).contains("AC1009"));
    }
}
