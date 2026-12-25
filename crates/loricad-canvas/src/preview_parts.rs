//! A picture of a few objects that need not be in the drawing (a block
//! reference about to be placed), drawn as [`crate::preview`] draws a
//! drawing, with some of them in a colour of their own: the attribute value
//! being typed in the insert dialog stands out this way.

use loricad_core::plot::{FillRole, PlotFill};
use loricad_core::plot_model::plot_objects;
use loricad_core::{Bounds, Document, Object};

use crate::preview::{render_sheet_in, window, Palette, Preview, PreviewError, SHEET_WIDTH};

/// `objects` and `marked` framed together, `marked` painted over the rest in
/// `mark`. `None` when there is nothing with a size to frame.
pub fn render_marked(
    document: &Document,
    objects: &[Object],
    marked: &[Object],
    mark: [u8; 3],
    palette: Palette,
) -> Result<Option<Preview>, PreviewError> {
    let bounds = objects
        .iter()
        .chain(marked)
        .map(Object::bounds)
        .filter(|b| b.min.x.is_finite() && b.max.x.is_finite())
        .reduce(Bounds::union);
    let Some(bounds) = bounds else {
        return Ok(None);
    };
    let region = window(bounds).ok_or(PreviewError::Extents)?;
    let mut sheet =
        plot_objects(document, objects, region, SHEET_WIDTH).map_err(PreviewError::Plot)?;
    let over = plot_objects(document, marked, region, SHEET_WIDTH).map_err(PreviewError::Plot)?;
    let before = sheet.paths.len();
    sheet.paths.extend(over.paths.into_iter().map(|mut p| {
        p.rgb = mark;
        p
    }));
    sheet.fills.extend(over.fills.into_iter().map(|f| PlotFill {
        rgb: if f.role == FillRole::Paper {
            f.rgb
        } else {
            mark
        },
        after: f.after + before,
        ..f
    }));
    Ok(Some(render_sheet_in(&sheet, palette)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use loricad_core::{Attributes, Entity, EntityId, LayerId, Point};

    fn line(id: u64, a: (f64, f64), b: (f64, f64)) -> Object {
        Object::new(
            EntityId(id),
            Entity::Line {
                start: Point::new(a.0, a.1),
                end: Point::new(b.0, b.1),
            },
            Attributes::on_layer(LayerId::DEFAULT),
            None,
        )
    }

    /// Some pixel is mostly `rgb` (lines are anti-aliased, so blended a
    /// little with the background).
    fn has(p: &Preview, rgb: [u8; 3]) -> bool {
        p.rgba
            .chunks(4)
            .any(|px| (0..3).all(|i| px[i].abs_diff(rgb[i]) <= 40))
    }

    #[test]
    fn marked_objects_are_painted_in_their_colour_over_the_others() {
        let doc = Document::default();
        let mark = [40, 200, 160];
        let shown = render_marked(
            &doc,
            &[line(1, (0.0, 0.0), (10.0, 0.0))],
            &[line(2, (0.0, 5.0), (10.0, 5.0))],
            mark,
            Palette::Dark,
        )
        .unwrap()
        .unwrap();
        assert!(has(&shown, mark), "the marked line is in the mark colour");
        assert!(has(&shown, [255, 255, 255]), "the other is drawn as usual");
    }

    #[test]
    fn nothing_to_frame_is_no_picture() {
        let doc = Document::default();
        assert_eq!(
            render_marked(&doc, &[], &[], [0; 3], Palette::Dark).unwrap(),
            None
        );
    }
}
