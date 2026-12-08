//! TABLESTYLE objects: the table styles of a DXF, named by the dictionary
//! that holds them. Each holds three cell styles (data, title, header, in
//! that order), each starting at its group 7 (the text style), with a fill
//! (283 says whether there is one, 63 its colour index) among others this
//! build does not read (borders, text colour, formats). Read from AutoCAD
//! 2018's own file (`private_material/TableRef1.dxf`): the one table style
//! with fills there gives the data row blue and the header row red, as the
//! file's block draws them.

use std::collections::HashMap;

use loricad_core::{Color, TableStyle};

use super::{decode, Importer, Record};

/// A cell style's fill colour from an AutoCAD colour index: 7 is the
/// foreground, 1 to 255 their colours, and by block, by layer or anything
/// else is no fill we can show.
fn fill_colour(index: i64) -> Option<Color> {
    match index {
        7 => Some(Color::Foreground),
        1..=255 => {
            let (r, g, b) = loricad_core::aci::aci_rgb(index as u8);
            Some(Color::Rgb(r, g, b))
        }
        _ => None,
    }
}

/// The style a TABLESTYLE record describes, called `name`.
fn style_of(record: &Record, name: &str) -> TableStyle {
    let mut style = TableStyle {
        name: name.to_owned(),
        ..TableStyle::standard()
    };
    let (mut in_style, mut versions) = (false, 0);
    // The cell style being read, and each one's fill switch and colour.
    let mut cell: Option<usize> = None;
    let mut on = [false; 3];
    let mut colour: [Option<i64>; 3] = [None; 3];
    for group in &record.groups {
        let value = group.value.trim();
        let flag = value == "1";
        match group.code {
            100 if value == "AcDbTableStyle" => in_style = true,
            // The first 280 is the version; the next is the title row's
            // suppression, and 281 the header row's.
            280 if in_style && cell.is_none() => {
                versions += 1;
                if versions > 1 {
                    style.title_suppressed = flag;
                }
            }
            281 if in_style && cell.is_none() => style.header_suppressed = flag,
            7 if in_style => cell = Some(cell.map_or(0, |c| c + 1)),
            140 if cell == Some(0) => {
                if let Some(h) = value.parse::<f64>().ok().filter(|h| *h > 0.0) {
                    style.text_height = h;
                }
            }
            283 => {
                if let Some(slot) = cell.and_then(|c| on.get_mut(c)) {
                    *slot = flag;
                }
            }
            63 => {
                if let Some(slot) = cell.and_then(|c| colour.get_mut(c)) {
                    *slot = value.parse().ok();
                }
            }
            _ => {}
        }
    }
    for i in 0..3 {
        style.cells[i].fill = if on[i] {
            colour[i].and_then(fill_colour)
        } else {
            None
        };
    }
    style
}

impl Importer {
    /// Reads the table styles and remembers the name of each by its handle
    /// (a table names its style by handle), before any table is read.
    pub(super) fn scan_table_styles(&mut self, records: &[Record]) {
        let mut dictionary: HashMap<&str, &str> = HashMap::new();
        for record in records.iter().filter(|r| r.name == "DICTIONARY") {
            let mut name = None;
            for group in &record.groups {
                match group.code {
                    3 => name = Some(group.value.as_str()),
                    350 | 360 => {
                        if let Some(name) = name.take() {
                            dictionary.insert(group.value.as_str(), name);
                        }
                    }
                    _ => {}
                }
            }
        }
        let mut table = self.document.table_styles().to_vec();
        let mut found = false;
        for record in records.iter().filter(|r| r.name == "TABLESTYLE") {
            let Some(handle) = record.text(5) else {
                continue;
            };
            let Some(name) = dictionary.get(handle).map(|n| decode(n)) else {
                continue;
            };
            let style = style_of(record, &name);
            match table
                .iter()
                .position(|s| s.name.eq_ignore_ascii_case(&name))
            {
                Some(i) => {
                    table[i] = TableStyle {
                        name: table[i].name.clone(),
                        ..style
                    }
                }
                None => table.push(style),
            }
            self.tables.styles.insert(handle.to_owned(), name);
            found = true;
        }
        if found {
            self.document.set_table_styles(table, "Standard");
        }
    }
}

#[cfg(test)]
mod tests {
    use loricad_core::{Color, Entity, RowKind};

    use crate::dxf::read::read;

    fn pairs(items: &[(i32, &str)]) -> String {
        items.iter().map(|(c, v)| format!("{c}\n{v}\n")).collect()
    }

    /// One cell style of a TABLESTYLE: its fill switch and colour index.
    fn cell_style(on: &str, colour: &str) -> String {
        pairs(&[
            (7, "Standard"),
            (140, "3.0"),
            (170, "5"),
            (62, "0"),
            (63, colour),
            (283, on),
            (90, "512"),
            (91, "0"),
            (1, ""),
        ])
    }

    /// A file with the style "Plan" (data blue, title none, header red) in
    /// the dictionary, and a 3 by 2 table in it.
    fn file(style_handle: &str, suppress_title: &str) -> Vec<u8> {
        let mut text = String::from("0\nSECTION\n2\nENTITIES\n");
        text.push_str(&pairs(&[
            (0, "ACAD_TABLE"),
            (8, "0"),
            (100, "AcDbBlockReference"),
            (2, "*T1"),
            (10, "0"),
            (20, "0"),
            (100, "AcDbTable"),
            (342, style_handle),
            (11, "1"),
            (21, "0"),
            (91, "3"),
            (92, "2"),
            (141, "8"),
            (141, "8"),
            (141, "8"),
            (142, "30"),
            (142, "30"),
        ]));
        text.push_str("0\nENDSEC\n0\nSECTION\n2\nOBJECTS\n");
        text.push_str(&pairs(&[
            (0, "DICTIONARY"),
            (5, "C"),
            (100, "AcDbDictionary"),
            (3, "Plan"),
            (350, "A1"),
        ]));
        text.push_str(&pairs(&[
            (0, "TABLESTYLE"),
            (5, "A1"),
            (100, "AcDbTableStyle"),
            (280, "0"),
            (3, ""),
            (70, "0"),
            (71, "0"),
            (40, "0.06"),
            (41, "0.06"),
            (280, suppress_title),
            (281, "0"),
        ]));
        text.push_str(&cell_style("1", "5"));
        text.push_str(&cell_style("0", "7"));
        text.push_str(&cell_style("1", "1"));
        text.push_str("0\nENDSEC\n0\nEOF\n");
        text.into_bytes()
    }

    #[test]
    fn a_style_comes_in_with_the_fills_of_its_cell_styles() {
        let loaded = read(&file("A1", "0")).unwrap();
        let style = loaded
            .document
            .table_styles()
            .iter()
            .find(|s| s.name == "Plan")
            .expect("the style comes in");
        assert_eq!(
            style.cell_style(RowKind::Data).fill,
            Some(Color::Rgb(0, 0, 255))
        );
        assert_eq!(style.cell_style(RowKind::Title).fill, None);
        assert_eq!(
            style.cell_style(RowKind::Header).fill,
            Some(Color::Rgb(255, 0, 0))
        );
        assert_eq!(style.text_height, 3.0);
        assert!(!style.title_suppressed);
    }

    #[test]
    fn a_table_is_in_its_style_and_filled_by_row() {
        let loaded = read(&file("A1", "0")).unwrap();
        let Entity::Table(t) = &loaded.document.objects()[0].entity else {
            panic!("not a table");
        };
        assert_eq!(t.style, "Plan");
        // Title, header, data.
        assert_eq!(t.fill_of(0, 0), None);
        assert_eq!(t.fill_of(1, 1), Some(Color::Rgb(255, 0, 0)));
        assert_eq!(t.fill_of(2, 0), Some(Color::Rgb(0, 0, 255)));
    }

    #[test]
    fn a_suppressed_title_makes_the_first_row_the_header() {
        let loaded = read(&file("A1", "1")).unwrap();
        let Entity::Table(t) = &loaded.document.objects()[0].entity else {
            panic!("not a table");
        };
        assert_eq!(t.fill_of(0, 0), Some(Color::Rgb(255, 0, 0)));
        assert_eq!(t.fill_of(1, 0), Some(Color::Rgb(0, 0, 255)));
    }

    #[test]
    fn a_table_naming_no_known_style_is_standard_and_unfilled() {
        let loaded = read(&file("FFFF", "0")).unwrap();
        let Entity::Table(t) = &loaded.document.objects()[0].entity else {
            panic!("not a table");
        };
        assert_eq!(t.style, "Standard");
        assert!(t.fills.is_empty());
    }
}
