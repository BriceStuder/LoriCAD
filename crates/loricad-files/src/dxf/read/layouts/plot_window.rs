//! The window a page setup plots, in a DXF: groups 48 and 49 are the X and Y
//! of its lower left corner, 140 and 141 those of its upper right one.

/// The window's two corners, `[x1, y1, x2, y2]`, from groups 48, 49, 140, 141.
///
/// LoriCAD once wrote the two X first, then the two Y, as no other program
/// does. Read in the right order, most of those windows are upside down or
/// flat, which AutoCAD never writes: they are then read in LoriCAD's old
/// order. One whose corners are still in order cannot be told from AutoCAD's
/// and is read as AutoCAD reads it.
pub(super) fn corners(groups: [Option<f64>; 4]) -> [Option<f64>; 4] {
    let [Some(a), Some(b), Some(c), Some(d)] = groups else {
        return groups;
    };
    let in_order = a < c && b < d;
    let old_is_a_window = a != b && c != d;
    if !in_order && old_is_a_window {
        [Some(a), Some(c), Some(b), Some(d)]
    } else {
        groups
    }
}

#[cfg(test)]
mod tests {
    use loricad_core::{Document, Entity, PlotArea, Point};

    fn window(first: (f64, f64), second: (f64, f64)) -> PlotArea {
        PlotArea::Window {
            first: Point::new(first.0, first.1),
            second: Point::new(second.0, second.1),
        }
    }

    /// An A4 sheet plotting `area`, with a printer and margins of its own.
    fn sheet(area: PlotArea) -> Document {
        let mut document = Document::default();
        document.add(Entity::Line {
            start: Point::new(0.0, 0.0),
            end: Point::new(10.0, 10.0),
        });
        let (mut layout, _) = document.new_layout("Sheet", 297.0, 210.0);
        layout.plot.device_name = "Office Printer.pc3".into();
        layout.plot.margins_mm = [4.0, 5.0, 6.0, 7.0];
        layout.plot.area = area;
        document.set_layouts(vec![layout]);
        document
    }

    fn written(area: PlotArea) -> String {
        let bytes = crate::dxf::write2000::write(&sheet(area)).unwrap().bytes;
        String::from_utf8(bytes).unwrap()
    }

    fn groups(window: [&str; 4]) -> String {
        let [a, b, c, d] = window;
        format!("\r\n 48\r\n{a}\r\n 49\r\n{b}\r\n140\r\n{c}\r\n141\r\n{d}\r\n")
    }

    /// Read the sheet back with these values in groups 48, 49, 140 and 141.
    fn read_with(values: [&str; 4]) -> PlotArea {
        let text = written(window((1.0, 2.0), (3.0, 4.0)));
        let ours = groups(["1", "2", "3", "4"]);
        assert_eq!(text.matches(&ours).count(), 1, "the sheet's window");
        let text = text.replace(&ours, &groups(values));
        let loaded = crate::dxf::read::read(text.as_bytes()).unwrap();
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        let plot = &loaded.document.layouts()[0].plot;
        assert_eq!(plot.device_name, "Office Printer.pc3");
        assert_eq!(plot.margins_mm, [4.0, 5.0, 6.0, 7.0]);
        plot.area.clone()
    }

    #[test]
    fn autocads_window_is_read_corner_by_corner() {
        // Two sheets of a drawing saved by AutoCAD.
        assert_eq!(
            read_with(["20.0", "20.0", "574.0", "400.0"]),
            window((20.0, 20.0), (574.0, 400.0))
        );
        assert_eq!(
            read_with(["0.0", "0.0", "594.0", "420.0"]),
            window((0.0, 0.0), (594.0, 420.0))
        );
    }

    #[test]
    fn a_window_is_written_lower_left_then_upper_right_and_comes_back() {
        let ordered = window((20.0, 30.0), (574.0, 400.0));
        for picked in [ordered.clone(), window((574.0, 30.0), (20.0, 400.0))] {
            let text = written(picked);
            assert!(text.contains(&groups(["20", "30", "574", "400"])));
            let loaded = crate::dxf::read::read(text.as_bytes()).unwrap();
            assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
            assert_eq!(loaded.document.layouts()[0].plot.area, ordered);
        }
    }

    #[test]
    fn a_window_in_loricads_old_order_is_recognized() {
        // x1, x2, y1, y2: flat, then upside down, when read corner by corner.
        assert_eq!(
            read_with(["0.0", "594.0", "0.0", "420.0"]),
            window((0.0, 0.0), (594.0, 420.0))
        );
        assert_eq!(
            read_with(["100.0", "900.0", "200.0", "700.0"]),
            window((100.0, 200.0), (900.0, 700.0))
        );
        // Picked from the top left to the bottom right.
        assert_eq!(
            read_with(["10.0", "300.0", "200.0", "20.0"]),
            window((10.0, 200.0), (300.0, 20.0))
        );
    }
}
