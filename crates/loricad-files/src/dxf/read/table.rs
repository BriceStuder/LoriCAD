//! ACAD_TABLE entities: AutoCAD's table. The record holds its shape (group
//! 91 rows, 92 columns, a 141 for the height of each row and a 142 for the
//! width of each column), the first corner (10) and the direction the
//! columns run (11). What each cell says is read from the anonymous block
//! (`*T1`...) the table is drawn with, whose text is put in the cell it lies
//! in. The cell records after the sizes (one per cell, row by row, each
//! starting at group 171) give two more things: the merges (175 and 176 are
//! the columns and rows the block covers, on its top left cell; 173 is 1 on a
//! cell a merge covers) and each cell's alignment (170, 1 to 9; AutoCAD's
//! Standard style puts a cell with none at the middle centre). Formatting,
//! borders, colours, rotated text, number formats, formulas and data links
//! are lost, and a table with no usable block comes in empty.
//!
//! Checked against the six tables of an AutoCAD 2018 file (the merged title,
//! the nine alignments); the tests use small hand-made records in the same
//! form (see `docs/parking_lot.md`, "Checks still owed").

use std::collections::{HashMap, HashSet};

use loricad_core::table::{MAX_CELL_BYTES, MAX_COLUMNS, MAX_ROWS};
use loricad_core::{CellAlign, Entity, Point, Table, TextStyleId};

use super::{decode, Importer, Record};

/// A line of text drawn in a table's block.
struct Piece {
    /// Where it is in the block, from the block's base point: the table's
    /// first corner is the origin and the rows run down the negative y.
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
    /// Merged blocks the cell records named that did not fit the table.
    refused_merges: u64,
    /// The name of each table style by its handle (see `table_style.rs`).
    pub(super) styles: HashMap<String, String>,
}

impl Tables {
    pub(super) fn warnings(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.read > 0 {
            out.push(format!(
                "{} read as a grid of rows, columns and text, with merged cells and cell alignment: formatting, borders, colours, rotated text, number formats and formulas are not kept.",
                crate::plural(self.read, "table")
            ));
        }
        if self.refused_merges > 0 {
            out.push(format!(
                "{} that did not fit its table left out.",
                crate::plural(self.refused_merges, "merged block")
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
        let mut base = Point::new(0.0, 0.0);
        for record in records {
            match record.name.as_str() {
                "BLOCK" => {
                    current = record
                        .text(2)
                        .map(|n| decode(n).to_lowercase())
                        .filter(|n| wanted.contains(n));
                    base = Self::point(record, 10, 20).unwrap_or_else(|| Point::new(0.0, 0.0));
                }
                "ENDBLK" => current = None,
                "TEXT" | "MTEXT" => {
                    let (Some(name), Some(at)) = (&current, Self::point(record, 10, 20)) else {
                        continue;
                    };
                    let at = Point::new(at.x - base.x, at.y - base.y);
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
            aligns: Vec::new(),
            fills: Vec::new(),
            borders: None,
        };
        let mut unplaced = 0;
        for piece in pieces.into_iter().flatten() {
            // The block is placed at the table's first corner and turned
            // with it; its y runs up where the rows run down.
            let spot = table.point_at(piece.at.x, -piece.at.y);
            let Some((row, column)) = table.cell_containing(spot) else {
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
        let mut table = self.with_cell_records(table, record);
        // The table's style, by the handle it names, gives its fills.
        let style = record
            .text(342)
            .and_then(|handle| self.tables.styles.get(handle))
            .and_then(|name| self.document.table_style(name));
        if let Some(style) = style {
            table.fills = style.fills_for(&table);
            table.borders = style.borders_for();
            table.style = style.name.clone();
        }
        table.validate().ok().map(|()| table)
    }

    /// `table` with the alignments and merges the record's cell records say.
    /// Without one record for every cell, it is returned as it is.
    fn with_cell_records(&mut self, mut table: Table, record: &Record) -> Table {
        let columns = table.columns.len();
        let cells = cell_records(record);
        if cells.len() < table.rows.len() * columns {
            return table;
        }
        table.aligns = cells
            .iter()
            .take(table.cells.len())
            .map(|c| c.align.unwrap_or(CellAlign::MiddleCenter))
            .collect();
        for (at, cell) in cells.iter().enumerate().take(table.cells.len()) {
            if cell.covered || (cell.across <= 1 && cell.down <= 1) {
                continue;
            }
            let (row, column) = (at / columns, at % columns);
            let last = (row + cell.down.max(1) - 1, column + cell.across.max(1) - 1);
            match table.with_merged((row, column), last) {
                Ok(merged) => table = merged,
                Err(_) => self.tables.refused_merges += 1,
            }
        }
        table
    }
}

/// What one cell record says of the cell.
struct CellRecord {
    align: Option<CellAlign>,
    /// Columns and rows its block covers (1 when it is not merged).
    across: usize,
    down: usize,
    /// A merged block covers it.
    covered: bool,
}

/// The cell records of a table, in order: each starts at a group 171, and
/// its own 170, 173, 175 and 176 are the first of each in it.
fn cell_records(record: &Record) -> Vec<CellRecord> {
    let mut cells: Vec<CellRecord> = Vec::new();
    let mut seen: HashSet<i32> = HashSet::new();
    for group in &record.groups {
        if group.code == 171 {
            cells.push(CellRecord {
                align: None,
                across: 1,
                down: 1,
                covered: false,
            });
            seen.clear();
            continue;
        }
        let Some(cell) = cells.last_mut() else {
            continue;
        };
        if !matches!(group.code, 170 | 173 | 175 | 176) || !seen.insert(group.code) {
            continue;
        }
        let Ok(value) = group.value.trim().parse::<i64>() else {
            continue;
        };
        let size = || usize::try_from(value).unwrap_or(1).max(1);
        match group.code {
            170 => cell.align = CellAlign::from_code(value),
            173 => cell.covered = value == 1,
            175 => cell.across = size(),
            _ => cell.down = size(),
        }
    }
    cells
}

#[cfg(test)]
mod tests {
    use loricad_core::table::Merge;
    use loricad_core::{CellAlign, Entity};

    use crate::dxf::read::read;

    fn pairs(items: &[(i32, &str)]) -> String {
        items.iter().map(|(c, v)| format!("{c}\n{v}\n")).collect()
    }

    /// A 2 by 3 table at (10, 50), 8 high rows and 30 wide columns, drawn
    /// with two pieces of text in its block, whose points are from the
    /// table's first corner with y up, as AutoCAD writes them.
    fn file(extra_text: &str) -> Vec<u8> {
        file_with_cells(extra_text, "")
    }

    /// One cell record as AutoCAD writes it: its type, flags, `merged` (1 on
    /// a covered cell), the columns and rows its block covers and, when it
    /// has one of its own, its alignment.
    fn cell(align: Option<i32>, across: i32, merged: i32) -> String {
        let (across, merged) = (across.to_string(), merged.to_string());
        let mut items = vec![
            (171, "1"),
            (172, "0"),
            (173, merged.as_str()),
            (174, "0"),
            (175, across.as_str()),
            (176, "1"),
            (91, "262144"),
            (178, "0"),
            (145, "0.0"),
        ];
        let align = align.map(|a| a.to_string());
        if let Some(a) = align.as_deref() {
            items.push((170, a));
        }
        items.extend([
            (92, "0"),
            (301, "CELL_VALUE"),
            (93, "6"),
            (304, "ACVALUE_END"),
        ]);
        pairs(&items)
    }

    /// [`file`] with `cells` after the table's sizes.
    fn file_with_cells(extra_text: &str, cells: &str) -> Vec<u8> {
        let mut text = String::from("0\nSECTION\n2\nBLOCKS\n");
        text.push_str(&pairs(&[(0, "BLOCK"), (8, "0"), (2, "*T1"), (70, "1")]));
        text.push_str(&pairs(&[
            (0, "MTEXT"),
            (8, "0"),
            (10, "2"),
            (20, "-4"),
            (40, "2.5"),
            (1, "\\fArial|b0;Door\\P{\\C1;one}"),
        ]));
        text.push_str(&pairs(&[
            (0, "TEXT"),
            (8, "0"),
            (10, "65"),
            (20, "-12"),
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
        text.push_str(cells);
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
        assert!(t.merges.is_empty() && t.aligns.is_empty());
        assert!(loaded.warnings.iter().any(|n| n.contains("1 table read")));
    }

    /// The cell records of the 2 by 3 table: a title across the top row and
    /// three aligned cells below it.
    fn merged_title_cells(across: i32) -> String {
        [
            cell(Some(2), across, 0),
            cell(None, 1, 1),
            cell(None, 1, 1),
            cell(Some(4), 1, 0),
            cell(None, 1, 0),
            cell(Some(9), 1, 0),
        ]
        .concat()
    }

    #[test]
    fn the_cell_records_give_the_merges_and_each_cells_alignment() {
        let loaded = read(&file_with_cells("", &merged_title_cells(3))).unwrap();
        let Entity::Table(t) = &loaded.document.objects()[0].entity else {
            panic!("not a table");
        };
        assert_eq!(
            t.merges,
            [Merge {
                row: 0,
                column: 0,
                rows: 1,
                columns: 3
            }]
        );
        assert_eq!(t.cell(0, 0), Some("Door one"));
        assert_eq!(t.align_of(0, 0), CellAlign::TopCenter);
        assert_eq!(t.align_of(1, 0), CellAlign::MiddleLeft);
        assert_eq!(t.align_of(1, 1), CellAlign::MiddleCenter);
        assert_eq!(t.align_of(1, 2), CellAlign::BottomRight);
    }

    #[test]
    fn text_in_a_covered_cell_joins_the_blocks_top_left_cell() {
        let drawn_in_the_middle = pairs(&[
            (0, "TEXT"),
            (8, "0"),
            (10, "35"),
            (20, "-4"),
            (40, "2.5"),
            (1, "Two"),
        ]);
        let loaded = read(&file_with_cells(
            &drawn_in_the_middle,
            &merged_title_cells(3),
        ))
        .unwrap();
        let Entity::Table(t) = &loaded.document.objects()[0].entity else {
            panic!("not a table");
        };
        assert_eq!(t.cell(0, 0), Some("Door one Two"));
        assert_eq!(t.cell(0, 1), Some(""));
    }

    #[test]
    fn a_block_wider_than_the_table_is_left_out_and_said() {
        let loaded = read(&file_with_cells("", &merged_title_cells(5))).unwrap();
        let Entity::Table(t) = &loaded.document.objects()[0].entity else {
            panic!("not a table");
        };
        assert!(t.merges.is_empty());
        assert_eq!(t.align_of(1, 2), CellAlign::BottomRight);
        assert!(loaded.warnings.iter().any(|n| n.contains("merged block")));
    }

    #[test]
    fn a_table_with_too_few_cell_records_keeps_neither() {
        let few = [cell(Some(2), 3, 0), cell(None, 1, 1)].concat();
        let loaded = read(&file_with_cells("", &few)).unwrap();
        let Entity::Table(t) = &loaded.document.objects()[0].entity else {
            panic!("not a table");
        };
        assert!(t.merges.is_empty() && t.aligns.is_empty());
        assert_eq!(t.cell(1, 2), Some("Oak"));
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
