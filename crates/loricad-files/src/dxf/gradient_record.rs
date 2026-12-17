//! A hatch's gradient in an R2000 file from AutoCAD, which has no groups for
//! it (450 to 470 came with R2004). AutoCAD fills the hatch solid and keeps the gradient
//! in the hatch's extension dictionary: an `ACAD_XREC_ROUNDTRIP` record named
//! `Gradient1` that holds, in little-endian binary data:
//!
//! - its length in bytes, then 2, 1 and 0 (the last two are groups 450, 451);
//! - the angle (460), the shift (461), whether it has one colour (452) and
//!   the tint (462);
//! - the number of stops (453) and for each its position (463) and colour: 24
//!   for the bytes it takes, 1, the colour as 0xC2RRGGBB, and 12 bytes of 0;
//! - the length of the name (470) with its final 0, then the name.

use loricad_core::hatch::HatchGradient;

/// The entry of the extension dictionary.
pub(super) const ENTRY: &str = "ACAD_XREC_ROUNDTRIP";
/// What the record calls the gradient.
pub(super) const NAME: &str = "Gradient1";
/// The bytes of one stop.
const STOP: usize = 32;

/// The gradient in the record's data, if it is one this app can keep.
pub(super) fn decode(data: &[u8]) -> Option<HatchGradient> {
    let int = |at: usize| {
        let bytes = data.get(at..at.checked_add(4)?)?;
        Some(u32::from_le_bytes(bytes.try_into().ok()?) as usize)
    };
    let number = |at: usize| {
        let bytes = data.get(at..at.checked_add(8)?)?;
        Some(f64::from_le_bytes(bytes.try_into().ok()?)).filter(|v| v.is_finite())
    };
    if int(0)? != data.len() || int(8)? != 1 {
        return None;
    }
    let count = int(44)?;
    let name_at = count.checked_mul(STOP)?.checked_add(48)?;
    // Checked before anything is kept for the stops.
    let name_length = int(name_at)?;
    let mut colors = Vec::with_capacity(count);
    for stop in 0..count {
        let at = 48 + stop * STOP;
        if int(at + 8)? != 24 {
            return None;
        }
        let [blue, green, red, kind] = int(at + 16)?.to_le_bytes()[..4] else {
            return None;
        };
        let rgb = match kind {
            0xC2 => [red, green, blue],
            0xC3 => loricad_core::aci::aci_rgb(blue).into(),
            _ => return None,
        };
        colors.push((number(at)?, rgb));
    }
    let name = data.get(name_at + 4..(name_at + 4).checked_add(name_length)?)?;
    let name = std::str::from_utf8(name.strip_suffix(&[0])?).ok()?;
    Some(HatchGradient {
        name: name.to_owned(),
        angle: number(16)?,
        shift: number(24)?,
        one_color: int(32)? != 0,
        tint: number(36)?,
        colors,
    })
}

/// The bytes of hexadecimal digits.
pub(super) fn bytes_of(hex: &str) -> Option<Vec<u8>> {
    let digit = |c: &u8| char::from(*c).to_digit(16);
    let (pairs, rest) = hex.as_bytes().as_chunks::<2>();
    if !rest.is_empty() {
        return None;
    }
    pairs
        .iter()
        .map(|[high, low]| u8::try_from(digit(high)? * 16 + digit(low)?).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use loricad_core::hatch::{
        HatchBoundary, HatchEntity, HatchFill, HatchLoop, HatchLoopFlags, HatchPolyline,
    };
    use loricad_core::{Document, Entity, Point};

    use super::*;

    /// What AutoCAD 2000 keeps of a linear, a turned cylindrical and a
    /// one-colour gradient, and what it says of them in its 2010 file.
    fn autocads() -> [(&'static str, HatchGradient); 3] {
        let gradient = |name: &str, angle, one_color, first, second| HatchGradient {
            name: name.to_owned(),
            angle,
            shift: 0.0,
            one_color,
            tint: 1.0,
            colors: vec![(0.0, first), (1.0, second)],
        };
        [
            (
                "7B0000000200000001000000000000000000000000000000000000000000000000000000\
                 000000000000F03F0200000000000000000000001800000001000000FF0000C200000000\
                 0000000000000000000000000000F03F180000000100000000FFFFC20000000000000000\
                 00000000070000004C494E45415200",
                gradient("LINEAR", 0.0, false, [0, 0, 255], [255, 255, 0]),
            ),
            (
                "7D000000020000000100000000000000182D4454FB21E93F000000000000000000000000\
                 000000000000F03F0200000000000000000000001800000001000000241FEDC200000000\
                 0000000000000000000000000000F03F1800000001000000FFFF00C20000000000000000\
                 000000000900000043594C494E44455200",
                gradient(
                    "CYLINDER",
                    std::f64::consts::FRAC_PI_4,
                    false,
                    [237, 31, 36],
                    [0, 255, 255],
                ),
            ),
            (
                "7B0000000200000001000000000000000000000000000000000000000000000001000000\
                 000000000000F03F02000000000000000000000018000000010000007271F2C200000000\
                 0000000000000000000000000000F03F1800000001000000FFFFFFC20000000000000000\
                 00000000070000004C494E45415200",
                gradient("LINEAR", 0.0, true, [242, 113, 114], [255, 255, 255]),
            ),
        ]
    }

    #[test]
    fn autocads_records_are_read() {
        for (hex, gradient) in autocads() {
            assert_eq!(decode(&bytes_of(hex).unwrap()), Some(gradient));
        }
    }

    #[test]
    fn a_damaged_record_is_no_gradient() {
        let data = bytes_of(autocads()[0].0).unwrap();
        for cut in 0..data.len() {
            assert_eq!(decode(&data[..cut]), None);
        }
        let mut many = data;
        many[44..48].fill(0xFF);
        assert_eq!(decode(&many), None);
        assert_eq!(bytes_of("7"), None);
        assert_eq!(bytes_of("7G"), None);
    }

    fn hatch(gradient: HatchGradient) -> Entity {
        let corners = [(0.0, 0.0), (4.0, 0.0), (4.0, 2.0), (0.0, 2.0)];
        let boundary = HatchBoundary::Polyline(HatchPolyline {
            vertices: corners.map(|(x, y)| Point::new(x, y)).to_vec(),
            bulges: Vec::new(),
            closed: true,
        });
        let outer = HatchLoop {
            boundary,
            flags: HatchLoopFlags(1),
            sources: Vec::new(),
        };
        let fill = HatchFill::Gradient(gradient);
        Entity::Hatch(Box::new(HatchEntity::new(vec![outer], fill)))
    }

    fn gradients_in(bytes: &[u8]) -> Vec<HatchGradient> {
        let loaded = crate::dxf::read::read(bytes).unwrap();
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        let hatches = loaded
            .document
            .objects()
            .iter()
            .filter_map(|o| match &o.entity {
                Entity::Hatch(h) => Some(&h.fill),
                _ => None,
            });
        hatches
            .filter_map(|fill| match fill {
                HatchFill::Gradient(g) => Some(g.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_gradient_is_written_in_a_2007_file_and_comes_back() {
        let mut document = Document::default();
        let expected = autocads().map(|(_, gradient)| gradient);
        for gradient in &expected {
            document.add(hatch(gradient.clone()));
        }
        let bytes = crate::dxf::write2000::write(&document).unwrap().bytes;
        assert!(String::from_utf8_lossy(&bytes).contains("AC1021"));
        assert_eq!(gradients_in(&bytes), expected);
    }

    #[test]
    fn a_gradient_autocad_keeps_beside_a_solid_hatch_is_found() {
        let (hex, gradient) = &autocads()[1];
        let dxf = format!(
            "0\nSECTION\n2\nENTITIES\n0\nHATCH\n5\n2F7\n102\n{{ACAD_XDICTIONARY\n360\n392\n\
             102\n}}\n100\nAcDbEntity\n8\n0\n62\n240\n100\nAcDbHatch\n10\n0\n20\n0\n30\n0\n\
             210\n0\n220\n0\n230\n1\n2\nSOLID\n70\n1\n71\n0\n91\n1\n92\n3\n72\n0\n73\n1\n\
             93\n3\n10\n0\n20\n0\n10\n4\n20\n0\n10\n4\n20\n2\n97\n0\n75\n0\n76\n1\n98\n0\n\
             0\nENDSEC\n0\nSECTION\n2\nOBJECTS\n0\nDICTIONARY\n5\n392\n330\n2F7\n\
             100\nAcDbDictionary\n280\n1\n281\n1\n3\nACAD_XREC_ROUNDTRIP\n360\n393\n\
             0\nXRECORD\n5\n393\n330\n392\n100\nAcDbXrecord\n280\n1\n102\nGradient1\n\
             1004\n{hex}\n0\nENDSEC\n0\nEOF\n"
        );
        assert_eq!(gradients_in(dxf.as_bytes()), std::slice::from_ref(gradient));
    }
}
