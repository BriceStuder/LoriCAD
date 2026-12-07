//! ACAD_TABLE entities: AutoCAD's table. The record holds its shape (group
//! 91 rows, 92 columns, a 141 for the height of each row and a 142 for the
//! width of each column), the first corner (10) and the direction the
//! columns run (11). What each cell says is read from the anonymous block
//! (`*T1`...) the table is drawn with, whose text is put in the cell it lies
//! in, so no cell record needs reading. The cell codes are not read at all
//! (merged cells, formatting, borders, colours, formulas and data links are
//! lost), and a table with no usable block comes in empty.
//!
//! Written from what the DXF reference says and ezdxf's reader reads; no
//! AutoCAD file with a table was at hand, so nothing here has been checked
//! against one (see `docs/parking_lot.md`, "Checks still owed").

use std::collections::{HashMap, HashSet};

use loricad_core::table::{MAX_CELL_BYTES, MAX_COLUMNS, MAX_ROWS};
use loricad_core::{Entity, Point, Table, TextStyleId};

use super::{decode, Importer, Record};

/// A line of text drawn in a table's block.
struct Piece {
    at: Point,
    height: f64,
    text: String,
}

/// What the importer keeps for tables.
#[derive(Default)]
pub(super) struct Tables {
    /// The text each table block draws, by lower-cased block name.
    blocks: HashMap<String, Vec<Piece>>,
    /// Tables read.
    read: u64,
    /// Text pieces that lay outside every cell and were left out.
    unplaced: u64,
}

impl Tables {
    pub(super) fn warnings(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.read > 0 {
            out.push(format!(
                "{} read as a grid of rows, columns and text: merged cells, formatting, borders, colours and formulas are not kept.",
                crate::plural(self.read, "table")
            ));
        }
        if self.unplaced > 0 {
            out.push(format!(
                "{} outside a table's cells left out.",
                crate::plural(self.unplaced, "piece of text")
            ));
        }
        out
    }
}

/// The text of a TEXT or MTEXT record as plain words on one line.
fn words(record: &Record) -> String {
    let raw = if record.name == "MTEXT" {
        let mut all: String = record
            .groups
            .iter()
            .filter(|g| g.code == 3)
            .map(|g| g.value.as_str())
            .collect();
        all.push_str(record.text(1).unwrap_or(""));
        all
    } else {
        record.text(1).unwrap_or("").to_owned()
    };
    plain(&decode(&raw))
}

/// MTEXT formatting taken out: `\P` and `\~` become spaces, the codes that
/// end in a semicolon (`\A1;`, `\fArial|b0;`, `\H2.5;`) and the braces go.
fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('P' | 'p' | '~') => out.push(' '),
                Some('\\') => out.push('\\'),
                Some('{') => out.push('{'),
                Some('}') => out.push('}'),
                Some('L' | 'l' | 'O' | 'o' | 'K' | 'k') | None => {}
                Some(_) => {
                    for next in chars.by_ref() {
                        if next == ';' {
                            break;
                        }
                    }
                }
            },
            '{' | '}' => {}
            '\n' | '\r' => out.push(' '),
            c => out.push(c),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Importer {
    /// Reads the text of the blocks the file's tables are drawn with, before
    /// any table is read.
    pub(super) fn scan_tables(&mut self, records: &[Record]) {
        let wanted: HashSet<String> = records
            .iter()
            .filter(|r| r.name == "ACAD_TABLE")
            .filter_map(|r| r.text(2))
            .map(|n| decode(n).to_lowercase())
            .collect();
        if wanted.is_empty() {
            return;
        }
        let mut current: Option<String> = None;
        for record in records {
            match record.name.as_str() {
                "BLOCK" => {
                    current = record
                        .text(2)
                        .map(|n| decode(n).to_lowercase())
                        .filter(|n| wanted.contains(n));
                }
                "ENDBLK" => current = None,
                "TEXT" | "MTEXT" => {
                    let (Some(name), Some(at)) = (&current, Self::point(record, 10, 20)) else {
                        continue;
                    };
                    let text = words(record);
                    if !text.is_empty() {
                        let height = record.number(40).filter(|h| *h > 0.0).unwrap_or(0.0);
                        self.tables
                            .blocks
                            .entry(name.clone())
                            .or_default()
                            .push(Piece { at, height, text });
                    }
                }
                _ => {}
            }
        }
    }

    /// An ACAD_TABLE entity: into the drawing, or counted by why not.
    pub(super) fn table(&mut self, record: &Record) {
        let Some(table) = self.read_table(record) else {
            self.skip("ACAD_TABLE (no readable shape)");
            return;
        };
        self.tables.read += 1;
        self.add(record, Entity::Table(Box::new(table)));
    }

    fn read_table(&mut self, record: &Record) -> Option<Table> {
        let origin = Self::point(record, 10, 20)?;
        let sizes = |code: i32| -> Vec<f64> {
            record
                .groups
                .iter()
                .filter(|g| g.code == code)
                .filter_map(|g| g.value.trim().parse().ok())
                .collect()
        };
        let (rows, columns) = (sizes(141), sizes(142));
        let counted = |code: i32| record.int(code).and_then(|n| usize::try_from(n).ok());
        if rows.is_empty()
            || columns.is_empty()
            || rows.len() > MAX_ROWS
            || columns.len() > MAX_COLUMNS
            || counted(91).is_some_and(|n| n != rows.len())
            || counted(92).is_some_and(|n| n != columns.len())
        {
            return None;
        }
        let direction = (
            record.number(11).unwrap_or(1.0),
            record.number(21).unwrap_or(0.0),
        );
        let rotation = if direction.0 == 0.0 && direction.1 == 0.0 {
            0.0
        } else {
            direction.1.atan2(direction.0)
        };
        let pieces = record
            .text(2)
            .map(|n| decode(n).to_lowercase())
            .and_then(|n| self.tables.blocks.get(&n));
        let height = pieces
            .and_then(|p| p.iter().map(|p| p.height).find(|h| *h > 0.0))
            .unwrap_or(2.5);
        let mut table = Table {
            origin,
            rotation,
            cells: vec![String::new(); rows.len() * columns.len()],
            columns,
            rows,
            text_height: height,
            text_style: TextStyleId::STANDARD,
            style: loricad_core::TableStyle::standard().name,
            merges: Vec::new(),
        };
        let mut unplaced = 0;
        for piece in pieces.into_iter().flatten() {
            let Some((row, column)) = table.cell_containing(piece.at) else {
                unplaced += 1;
                continue;
            };
            let slot = &mut table.cells[row * table.columns.len() + column];
            if !slot.is_empty() {
                slot.push(' ');
            }
            slot.push_str(&piece.text);
            if slot.len() > MAX_CELL_BYTES {
                let mut end = MAX_CELL_BYTES;
                while !slot.is_char_boundary(end) {
                    end -= 1;
                }
                slot.truncate(end);
            }
        }
        self.tables.unplaced += unplaced;
        table.validate().ok().map(|()| table)
    }
}

#[cfg(test)]
mod tests {
    use loricad_core::Entity;

    use crate::dxf::read::read;

    fn pairs(items: &[(i32, &str)]) -> String {
        items.iter().map(|(c, v)| format!("{c}\n{v}\n")).collect()
    }

    /// A 2 by 3 table at (10, 50), 8 high rows and 30 wide columns, drawn
    /// with two pieces of text in its block.
    fn file(extra_text: &str) -> Vec<u8> {
        let mut text = String::from("0\nSECTION\n2\nBLOCKS\n");
        text.push_str(&pairs(&[(0, "BLOCK"), (8, "0"), (2, "*T1"), (70, "1")]));
        text.push_str(&pairs(&[
            (0, "MTEXT"),
            (8, "0"),
            (10, "12"),
            (20, "46"),
            (40, "2.5"),
            (1, "\\fArial|b0;Door\\P{\\C1;one}"),
        ]));
        text.push_str(&pairs(&[
            (0, "TEXT"),
            (8, "0"),
            (10, "75"),
            (20, "38"),
            (40, "2.5"),
            (1, "Oak"),
        ]));
        text.push_str(extra_text);
        text.push_str("0\nENDBLK\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n");
        text.push_str(&pairs(&[
            (0, "ACAD_TABLE"),
            (8, "0"),
            (100, "AcDbBlockReference"),
            (2, "*T1"),
            (10, "10"),
            (20, "50"),
            (100, "AcDbTable"),
            (11, "1"),
            (21, "0"),
            (91, "2"),
            (92, "3"),
            (141, "8"),
            (141, "8"),
            (142, "30"),
            (142, "30"),
            (142, "30"),
        ]));
        text.push_str("0\nENDSEC\n0\nEOF\n");
        text.into_bytes()
    }

    #[test]
    fn a_table_comes_in_with_its_shape_and_the_text_in_each_cell() {
        let loaded = read(&file("")).unwrap();
        let objects = loaded.document.objects();
        assert_eq!(objects.len(), 1);
        let Entity::Table(t) = &objects[0].entity else {
            panic!("not a table: {:?}", objects[0].entity);
        };
        assert_eq!((t.rows.len(), t.columns.len()), (2, 3));
        assert_eq!(t.cell(0, 0), Some("Door one"));
        assert_eq!(t.cell(1, 2), Some("Oak"));
        assert_eq!(t.cell(0, 1), Some(""));
        assert_eq!(t.text_height, 2.5);
        assert!(loaded.warnings.iter().any(|n| n.contains("1 table read")));
    }

    #[test]
    fn text_outside_every_cell_is_left_out_and_counted() {
        let stray = pairs(&[
            (0, "TEXT"),
            (8, "0"),
            (10, "500"),
            (20, "500"),
            (40, "2.5"),
            (1, "Far"),
        ]);
        let loaded = read(&file(&stray)).unwrap();
        let Entity::Table(t) = &loaded.document.objects()[0].entity else {
            panic!("not a table");
        };
        assert!(t.cells.iter().all(|c| c != "Far"));
        assert!(loaded
            .warnings
            .iter()
            .any(|n| n.contains("outside a table's cells")));
    }

    #[test]
    fn a_table_whose_counts_disagree_is_skipped_by_name() {
        let bytes = String::from_utf8(file(""))
            .unwrap()
            .replace("91\n2\n", "91\n5\n")
            .into_bytes();
        let loaded = read(&bytes).unwrap();
        assert!(loaded.document.objects().is_empty());
        assert!(loaded.warnings.iter().any(|n| n.contains("ACAD_TABLE")));
    }
}
