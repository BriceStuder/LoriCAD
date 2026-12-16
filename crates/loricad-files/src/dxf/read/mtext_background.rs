//! The background of an `MTEXT`: groups 90, 63, 421 and 45 from R2004 on, and
//! in an R2000 file, which has no such groups, AutoCAD's extended data.

use loricad_core::mtext::{BackgroundFill, MTextBackground};
use loricad_core::Color;

use super::{aci_color, true_color, Group, Record};

/// What a background says of itself, in either form.
#[derive(Default)]
struct Found {
    flags: i64,
    scale: Option<f64>,
    color: Option<Color>,
}

pub(super) fn background(record: &Record) -> Option<MTextBackground> {
    let found = own_groups(record)
        .or_else(|| extended(&record.groups))
        .filter(|found| found.flags & 3 != 0)?;
    // 1 is a colour of its own and 2 the window's; AutoCAD writes 3 for the
    // window's, with a colour that means nothing.
    let fill = match (found.flags & 3, found.color) {
        (1, Some(color)) => BackgroundFill::Color(color),
        _ => BackgroundFill::Window,
    };
    let scale = found.scale.filter(|s| *s >= 1.0).unwrap_or(1.5);
    Some(MTextBackground { fill, scale })
}

fn own_groups(record: &Record) -> Option<Found> {
    let index = || record.int(63).map(|index| aci_color(index.abs()));
    Some(Found {
        flags: record.int(90)?,
        scale: record.number(45),
        color: record.int(421).map(true_color).or_else(index),
    })
}

/// The `ACAD_MTEXT_BBRT` list of the `ACAD` extended data: each value after
/// the number, in a 1070 group, of the group it stands for.
fn extended(groups: &[Group]) -> Option<Found> {
    let acad = groups
        .iter()
        .position(|g| g.code == 1001 && g.value == "ACAD")?;
    let data = &groups[acad + 1..];
    let data = &data[..data
        .iter()
        .position(|g| g.code == 1001)
        .unwrap_or(data.len())];
    let start = data
        .iter()
        .position(|g| g.code == 1000 && g.value == "ACAD_MTEXT_BBRT")?;
    let mut found = Found::default();
    for [code, value] in data[start + 1..].as_chunks::<2>().0 {
        if code.code != 1070 {
            break;
        }
        let value = value.value.trim();
        match code.value.trim() {
            "91" => found.flags = value.parse().unwrap_or(0),
            "46" => found.scale = value.parse().ok(),
            "64" => found.color = value.parse().ok().and_then(packed),
            _ => {}
        }
    }
    Some(found)
}

/// A colour packed in 32 bits: its kind, then red, green and blue, or the
/// index.
fn packed(value: i64) -> Option<Color> {
    match (value >> 24) & 0xFF {
        0xC2 => Some(true_color(value)),
        0xC3 => Some(aci_color(value & 0xFF)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use loricad_core::{Document, Entity, MText, Point, TextStyleId};

    use super::*;

    /// The background of the only text of a file.
    fn read(dxf: &[u8]) -> Option<MTextBackground> {
        let loaded = crate::dxf::read::read(dxf).unwrap();
        let mut texts = loaded
            .document
            .objects()
            .iter()
            .filter_map(|o| match &o.entity {
                Entity::MText(text) => Some(text.background),
                _ => None,
            });
        let first = texts.next().expect("a multiline text");
        assert!(texts.next().is_none(), "only one");
        first
    }

    /// A text followed by these groups.
    fn with(groups: &str) -> Option<MTextBackground> {
        let head = "0\nSECTION\n2\nENTITIES\n0\nMTEXT\n10\n0\n20\n0\n40\n2\n1\nx\n";
        read(format!("{head}{groups}0\nENDSEC\n0\nEOF\n").as_bytes())
    }

    fn written(background: Option<MTextBackground>) -> String {
        let mut text = MText::new(Point::new(0.0, 0.0), 2.5, "x", TextStyleId::STANDARD);
        text.background = background;
        let mut document = Document::default();
        document.add(Entity::MText(Box::new(text)));
        let bytes = crate::dxf::write2000::write(&document).unwrap().bytes;
        String::from_utf8(bytes).unwrap()
    }

    fn window(scale: f64) -> Option<MTextBackground> {
        let fill = BackgroundFill::Window;
        Some(MTextBackground { fill, scale })
    }

    fn color(color: Color, scale: f64) -> Option<MTextBackground> {
        let fill = BackgroundFill::Color(color);
        Some(MTextBackground { fill, scale })
    }

    #[test]
    fn autocads_groups_from_2004_on_are_read() {
        // The drawing's background, whatever the colour left beside it.
        assert_eq!(with("90\n3\n63\n256\n45\n1.5\n441\n0\n"), window(1.5));
        let gray = "90\n3\n63\n9\n421\n13158600\n45\n1.1\n441\n0\n";
        assert_eq!(with(gray), window(1.1));
        let red = Color::Rgb(255, 0, 0);
        assert_eq!(with("90\n1\n63\n1\n45\n1.2\n"), color(red, 1.2));
        let exact = Color::Rgb(200, 100, 50);
        assert_eq!(
            with("90\n1\n63\n30\n421\n13132850\n45\n1.2\n"),
            color(exact, 1.2)
        );
        assert_eq!(with("90\n0\n"), None);
        assert_eq!(with(""), None);
    }

    /// The extended data of a text saved by AutoCAD as DXF 2000.
    fn autocad_2000(flags: &str, packed: &str) -> String {
        format!(
            "1001\nACAD\n1000\nMTEXTBEGIN\n1070\n73\n1070\n1\n1070\n44\n1040\n1.0\n\
             1070\n74\n1070\n0\n1000\nMTEXTEND\n1000\nACAD_MTEXT_BBRT\n\
             1070\n91\n1071\n{flags}\n1070\n46\n1040\n1.1\n1070\n64\n1071\n{packed}\n\
             1070\n65\n1000\n\n1070\n66\n1000\n\n1070\n442\n1071\n0\n1000\nACAD_MTEXT_BERT\n"
        )
    }

    #[test]
    fn autocads_extended_data_in_a_2000_file_is_read() {
        assert_eq!(with(&autocad_2000("3", "-1027028792")), window(1.1));
        assert_eq!(with(&autocad_2000("3", "-1073741824")), window(1.1));
        let gray = Color::Rgb(200, 200, 200);
        assert_eq!(with(&autocad_2000("1", "-1027028792")), color(gray, 1.1));
        let red = Color::Rgb(255, 0, 0);
        assert_eq!(with(&autocad_2000("1", "-1023410175")), color(red, 1.1));
        assert_eq!(with(&autocad_2000("0", "-1073741824")), None);
    }

    #[test]
    fn a_background_is_written_as_autocad_2000_does_and_comes_back() {
        for background in [
            window(1.1),
            color(Color::Rgb(12, 34, 56), 1.5),
            color(Color::Foreground, 2.0),
        ] {
            let text = written(background);
            let start = text.find("\r\nMTEXT\r\n").unwrap();
            let entity = &text[start..];
            let entity = &entity[..entity.find("\r\n  0\r\n").unwrap()];
            // An R2000 MTEXT has no group 90: AutoCAD refuses the file.
            assert!(!entity.contains("\r\n 90\r\n"), "{entity}");
            assert!(entity.contains("1000\r\nACAD_MTEXT_BBRT\r\n1070\r\n91\r\n1071\r\n"));
            assert!(entity.ends_with("1000\r\nACAD_MTEXT_BERT"), "{entity}");
            assert_eq!(read(text.as_bytes()), background);
        }
        assert!(!written(None).contains("ACAD_MTEXT_BBRT"));
    }
}
