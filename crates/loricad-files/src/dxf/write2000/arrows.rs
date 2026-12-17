//! The arrowheads of dimension styles, and of the dimensions that change
//! them. AutoCAD names an arrowhead by the block record of a block one unit
//! long, its tip at the origin: 342 (`DIMBLK`) for both ends, or 343 and 344
//! (`DIMBLK1`, `DIMBLK2`) with 173 (`DIMSAH`) when they differ. No block is
//! the closed filled arrowhead, or under 343 and 344 what 342 says. The blocks are those AutoCAD 2010 writes, and
//! like it only the ones in use are defined.

use std::collections::HashMap;

use loricad_core::{Arrow, BlockId, DimStyle, Document, Entity, Point};

use super::{block, dimension, hex, Handles};
use crate::dxf::dimstyle_codec::separate_arrows;
use crate::dxf::write::{finite, Out};
use crate::FileError;

const SEPARATE: i32 = 173;
/// `DIMBLK`, `DIMBLK1`, `DIMBLK2`.
const BLOCKS: [i32; 3] = [342, 343, 344];

/// AutoCAD's block for `arrow`; none for the closed filled one.
fn block_name(arrow: Arrow) -> Option<&'static str> {
    match arrow {
        Arrow::Closed => None,
        Arrow::Open => Some("_Open"),
        Arrow::Tick => Some("_Oblique"),
        Arrow::None => Some("_None"),
    }
}

/// What the block of `arrow` holds.
fn lines(arrow: Arrow) -> &'static [[f64; 4]] {
    const HALF: f64 = 1.0 / 6.0;
    match arrow {
        Arrow::Closed | Arrow::None => &[],
        Arrow::Open => &[
            [-1.0, HALF, 0.0, 0.0],
            [-1.0, -HALF, 0.0, 0.0],
            [0.0, 0.0, -1.0, 0.0],
        ],
        Arrow::Tick => &[[-0.5, -0.5, 0.5, 0.5]],
    }
}

/// The arrowheads `style` names by a block, in the order of [`BLOCKS`]; those
/// AutoCAD does not look at are `None`.
fn named(style: &DimStyle) -> [Option<Arrow>; 3] {
    if separate_arrows(style) {
        [None, Some(style.arrow), style.arrow2]
    } else {
        [Some(style.arrow), None, None]
    }
}

/// The blocks of the arrowheads a drawing uses.
#[derive(Default)]
pub(super) struct ArrowBlocks {
    /// Each arrowhead with a block, its block record, and whether the block
    /// is added here: the drawing may have one by that name already.
    records: Vec<(Arrow, u32, bool)>,
}

impl ArrowBlocks {
    /// `blocks` are the records of the drawing's own blocks.
    pub(super) fn new(
        document: &Document,
        blocks: &HashMap<BlockId, u32>,
        h: &mut Handles,
    ) -> Self {
        let of_dimensions = document.objects().iter().filter_map(|o| match &o.entity {
            Entity::Dimension(d) if dimension::is_written(&o.entity) => Some(&d.style),
            _ => None,
        });
        let used: Vec<Arrow> = document
            .dim_styles()
            .iter()
            .chain(of_dimensions)
            .flat_map(|style| named(style).into_iter().flatten())
            .collect();
        let records = Arrow::ALL
            .into_iter()
            .filter(|arrow| used.contains(arrow))
            .filter_map(|arrow| {
                let held = document.block_named(block_name(arrow)?);
                Some(match held.and_then(|b| blocks.get(&b.id)) {
                    Some(record) => (arrow, *record, false),
                    None => (arrow, h.next(), true),
                })
            })
            .collect();
        Self { records }
    }

    /// The name and block record of each block added to the drawing's own.
    pub(super) fn added(&self) -> impl Iterator<Item = (&'static str, u32)> + '_ {
        self.records
            .iter()
            .filter(|(_, _, added)| *added)
            .filter_map(|(arrow, record, _)| Some((block_name(*arrow)?, *record)))
    }

    /// The handle `arrow` is named by: 0, which is no block, for the closed
    /// filled one.
    fn handle(&self, arrow: Arrow) -> u32 {
        let mut all = self.records.iter();
        all.find(|(a, ..)| *a == arrow).map_or(0, |(_, r, _)| *r)
    }

    /// The groups of a DIMSTYLE record.
    pub(super) fn of_style(&self, style: &DimStyle) -> Vec<(i32, String)> {
        let mut pairs = vec![(SEPARATE, i32::from(separate_arrows(style)).to_string())];
        for (code, arrow) in BLOCKS.into_iter().zip(named(style)) {
            match arrow.map(|a| self.handle(a)) {
                None | Some(0) => {}
                Some(handle) => pairs.push((code, hex(handle))),
            }
        }
        pairs
    }

    /// What a dimension in `style` changes in `base`, as its extended data
    /// has it: the variable, then the code and text of its value. One whose
    /// arrowheads differ has no `DIMBLK` of its own, as when AutoCAD changes
    /// them: a closed filled one would be the style's `DIMBLK` otherwise.
    pub(super) fn changes(&self, style: &DimStyle, base: &DimStyle) -> Vec<(i32, i32, String)> {
        let mut found = Vec::new();
        let separate = separate_arrows(style);
        if separate != separate_arrows(base) {
            found.push((SEPARATE, 1070, i32::from(separate).to_string()));
        }
        let [both, first, second] = named(style);
        let mine = [both.or(Some(Arrow::Closed)), first, second];
        for (code, (mine, theirs)) in BLOCKS.into_iter().zip(mine.into_iter().zip(named(base))) {
            let Some(handle) = mine.map(|a| self.handle(a)) else {
                continue;
            };
            if handle != theirs.map_or(0, |a| self.handle(a)) {
                found.push((code, 1005, hex(handle)));
            }
        }
        found
    }

    /// The definitions of the blocks added.
    pub(super) fn write(&self, out: &mut Out, h: &mut Handles) -> Result<(), FileError> {
        for (arrow, record, added) in &self.records {
            let (Some(name), true) = (block_name(*arrow), *added) else {
                continue;
            };
            block(out, h, name, *record, |out, h| {
                for [x1, y1, x2, y2] in lines(*arrow) {
                    let ends = (Point::new(*x1, *y1), Point::new(*x2, *y2));
                    line(out, h.next(), *record, ends)?;
                }
                Ok(())
            })?;
        }
        Ok(())
    }
}

/// A line that takes the dimension's colour, linetype and lineweight.
fn line(out: &mut Out, handle: u32, owner: u32, (a, b): (Point, Point)) -> Result<(), FileError> {
    out.pair(0, "LINE");
    out.pair(5, hex(handle));
    out.pair(330, hex(owner));
    out.pair(100, "AcDbEntity");
    out.pair(8, 0);
    out.pair(6, "ByBlock");
    out.pair(62, 0);
    out.pair(370, -2);
    out.pair(100, "AcDbLine");
    out.point3(10, finite(a.x)?, finite(a.y)?, 0.0);
    out.point3(11, finite(b.x)?, finite(b.y)?, 0.0);
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use loricad_core::{BlockDef, Dimension, Insert};

    use super::*;
    use crate::dxf::{read, write2000};

    type Ends = (Arrow, Option<Arrow>);

    /// Every pair of arrowheads, a second one like the first left out.
    fn all_ends() -> Vec<Ends> {
        let seconds = |first: Arrow| {
            let others = Arrow::ALL.into_iter().filter(move |a| *a != first);
            std::iter::once(None).chain(others.map(Some))
        };
        Arrow::ALL
            .into_iter()
            .flat_map(|first| seconds(first).map(move |second| (first, second)))
            .collect()
    }

    fn style(name: &str, (arrow, arrow2): Ends) -> DimStyle {
        DimStyle {
            name: name.to_owned(),
            arrow,
            arrow2,
            ..DimStyle::default()
        }
    }

    fn ends(style: &DimStyle) -> Ends {
        (style.arrow, style.arrow2)
    }

    fn add_dimension(document: &mut Document, style: &DimStyle) {
        let p = Point::new;
        let d = Dimension::aligned(p(0.0, 0.0), p(40.0, 0.0), p(0.0, 10.0), style);
        document.add(Entity::Dimension(Box::new(d)));
    }

    fn text(document: &Document) -> String {
        String::from_utf8(write2000::write(document).unwrap().bytes).unwrap()
    }

    /// The drawing from its own file, which must leave nothing behind.
    fn read_back(document: &Document) -> Document {
        let loaded = read::read(text(document).as_bytes()).unwrap();
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        loaded.document
    }

    fn dimension_ends(document: &Document) -> Vec<Ends> {
        let styles = document.objects().iter().filter_map(|o| match &o.entity {
            Entity::Dimension(d) => Some(ends(&d.style)),
            _ => None,
        });
        styles.collect()
    }

    #[test]
    fn every_pair_of_arrowheads_of_a_style_survives() {
        let mut document = Document::default();
        for (i, ends) in all_ends().into_iter().enumerate() {
            let style = style(&format!("S{i}"), ends);
            document.set_dim_style(style.clone());
            add_dimension(&mut document, &style);
        }
        let back = read_back(&document);
        for (i, wanted) in all_ends().into_iter().enumerate() {
            let style = back.dim_style_named(&format!("S{i}")).unwrap();
            assert_eq!(ends(style), wanted);
        }
        assert_eq!(dimension_ends(&back), all_ends());
        assert!(back.blocks().is_empty(), "arrowheads are not blocks");
        assert_eq!(text(&back).matches("_Oblique").count(), 3, "written once");
    }

    #[test]
    fn one_dimension_keeps_its_arrowheads_whatever_its_styles() {
        for base in all_ends() {
            let mut document = Document::default();
            let named = style("Plans", base);
            document.set_dim_style(named.clone());
            for own in all_ends() {
                add_dimension(&mut document, &style("Plans", own));
            }
            let back = read_back(&document);
            assert_eq!(dimension_ends(&back), all_ends(), "in a style {base:?}");
            assert_eq!(ends(back.dim_style_named("Plans").unwrap()), base);
        }
    }

    #[test]
    fn only_the_blocks_in_use_are_defined() {
        let mut document = Document::default();
        add_dimension(&mut document, &style("Standard", (Arrow::Closed, None)));
        let plain = text(&document);
        for name in ["_Open", "_None", "_Oblique"] {
            assert!(!plain.contains(name), "{name}");
        }
        add_dimension(&mut document, &style("Standard", (Arrow::Open, None)));
        let open = text(&document);
        assert!(open.contains("_Open"));
        assert!(!open.contains("_None") && !open.contains("_Oblique"));
    }

    #[test]
    fn a_dimension_like_its_style_changes_nothing() {
        let blocks = ArrowBlocks {
            records: vec![(Arrow::Open, 0x2A, true)],
        };
        let open = style("A", (Arrow::Open, None));
        let closed = style("A", (Arrow::Closed, None));
        assert!(blocks.changes(&open, &open).is_empty());
        let same_twice = style("A", (Arrow::Open, Some(Arrow::Open)));
        assert!(blocks.changes(&same_twice, &open).is_empty());
        // No block is handle 0, as AutoCAD writes it.
        assert_eq!(
            blocks.changes(&closed, &open),
            [(342, 1005, "0".to_owned())]
        );
        assert_eq!(blocks.of_style(&closed), [(173, "0".to_owned())]);
        // AutoCAD would draw the second one open here if 342 were left out.
        let mixed = style("A", (Arrow::Open, Some(Arrow::Closed)));
        let named = [(173, 1070, "1"), (342, 1005, "0"), (343, 1005, "2A")];
        assert_eq!(
            blocks.changes(&mixed, &open),
            named.map(|(code, kind, value)| (code, kind, value.to_owned()))
        );
    }

    #[test]
    fn a_block_of_the_drawing_by_that_name_is_the_arrowhead() {
        let mut document = Document::default();
        let id = document.allocate_block_id();
        let drawn = Arc::new(BlockDef {
            id,
            name: "_OPEN".into(),
            base: Point::default(),
            description: String::new(),
            unit: Default::default(),
            entities: Vec::new(),
            dynamic: None,
        });
        document.push_block(drawn.clone());
        let insert = Insert::new(drawn, Point::new(5.0, 5.0));
        document.add(Entity::Insert(Box::new(insert)));
        add_dimension(&mut document, &style("Standard", (Arrow::Open, None)));
        assert!(!text(&document).contains("_Open"), "not defined twice");
        let back = read_back(&document);
        assert_eq!(dimension_ends(&back), [(Arrow::Open, None)]);
        assert_eq!(back.blocks().len(), 1, "the drawing places it");
    }
}
