//! Viewports of the layouts that were not current when AutoCAD saved a DXF.
//! It numbers the viewports (68 and 69) of the current layout only and
//! writes 0 in the others, where 68 = 0 then does not mean off.

use super::Record;

/// Bit of group 90: the viewport is off.
const OFF: i64 = 0x2_0000;

/// Whether the viewport shows its view.
pub(super) fn is_on(record: &Record) -> bool {
    let flags = record.int(90).unwrap_or(0);
    // LoriCAD once said off by 68 alone, but always numbered the viewport.
    flags & OFF == 0 && (record.int(68) != Some(0) || record.int(69) == Some(0))
}

/// Whether this is the viewport AutoCAD keeps for the sheet itself: number 1,
/// or, without numbers, the `first` of its layout if it shows the sheet as it
/// is. (The layout's group 331 is no help: it names the last active one.)
pub(super) fn is_sheet_wide(record: &Record, first: bool) -> bool {
    let same = |a, b| match (record.number(a), record.number(b)) {
        (Some(a), Some(b)) => (a - b).abs() <= 1e-6 * a.abs().max(1.0),
        _ => false,
    };
    match record.int(69) {
        Some(1) => true,
        Some(0) => first && same(10, 12) && same(20, 22) && same(41, 45),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use loricad_core::{Document, Viewport};

    /// A sheet with two viewports, the second one off.
    fn sheet() -> String {
        let mut document = Document::default();
        let (layout, viewport) = document.new_layout("Sheet", 594.0, 420.0);
        let id = layout.id;
        document.set_layouts(vec![layout]);
        let off = Viewport {
            on: false,
            ..viewport.clone()
        };
        document.push_viewport(id, viewport);
        document.push_viewport(id, off);
        let bytes = crate::dxf::write2000::write(&document).unwrap().bytes;
        String::from_utf8(bytes).unwrap()
    }

    /// Change group `code` of the viewport at `index`, the sheet-wide first.
    fn set(text: &str, index: usize, code: i32, value: &str) -> String {
        let mut parts: Vec<String> = text.split("AcDbViewport\r\n").map(str::to_owned).collect();
        assert_eq!(parts.len(), 4, "the sheet-wide viewport and two others");
        let mut lines: Vec<&str> = parts[index + 1].split("\r\n").collect();
        let at = (0..lines.len())
            .step_by(2)
            .find(|&i| lines[i].trim() == code.to_string())
            .unwrap();
        lines[at + 1] = value;
        let changed = lines.join("\r\n");
        parts[index + 1] = changed;
        parts.join("AcDbViewport\r\n")
    }

    /// Whether each viewport read is on.
    fn read(text: &str) -> Vec<bool> {
        let loaded = crate::dxf::read::read(text.as_bytes()).unwrap();
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        let id = loaded.document.layouts()[0].id;
        let viewports = loaded.document.viewports(id);
        viewports.iter().map(|(_, v)| v.on).collect()
    }

    /// The sheet as AutoCAD saves it when another layout is current.
    fn not_current() -> String {
        let mut text = sheet();
        for index in 0..3 {
            text = set(&set(&text, index, 68, "0"), index, 69, "0");
        }
        text
    }

    #[test]
    fn a_layout_that_was_not_current_keeps_its_viewports_on() {
        assert_eq!(read(&not_current()), [true, false]);
    }

    #[test]
    fn a_first_viewport_that_shows_the_model_is_not_the_sheets() {
        // Without numbers, only the sheet-wide one shows the sheet as it is.
        let text = set(&not_current(), 0, 45, "19000.0");
        assert_eq!(read(&text), [true, true, false]);
    }

    #[test]
    fn a_viewport_off_is_written_as_autocad_does_and_comes_back() {
        assert_eq!(read(&sheet()), [true, false]);
        // By the number alone, as LoriCAD wrote it before.
        assert_eq!(read(&set(&sheet(), 2, 90, "0")), [true, false]);
        // By the flag alone.
        assert_eq!(read(&set(&sheet(), 2, 68, "3")), [true, false]);
        // On, but out of the screen when the drawing was saved.
        assert_eq!(read(&set(&sheet(), 1, 68, "-1")), [true, false]);
    }
}
