//! A raster picture on a plotted sheet.

use crate::plot::{clip_polyline, PlotPath, PlotSheet};
use crate::{Bounds, Document, Point};

/// A raster picture of the sheet, painted under every path and fill: its
/// pixel grid mapped to sheet millimetres, with what to show of it.
#[derive(Clone, Debug, PartialEq)]
pub struct PlotPicture {
    /// The definition's saved path; the sheet's `folder` resolves a relative one.
    pub file: String,
    pub size_px: (u32, u32),
    /// Where pixel (0, 0), the picture's lower left corner, lies.
    pub origin: Point,
    /// Millimetres along the sheet of one pixel to the right, and one up.
    pub u: Point,
    pub v: Point,
    /// What shows of it, in the picture's own pixels (`None`: all of it).
    pub clip: Option<crate::ImageClip>,
    /// The part of the sheet it may paint on (a viewport's window).
    pub window: Bounds,
    pub brightness: u8,
    pub contrast: u8,
    pub fade: u8,
    pub transparent: bool,
    /// Drawn over the lines (`DRAWORDER`), not under them.
    pub over: bool,
    /// The clean-up steps applied to the file's pixels first.
    pub ops: Vec<crate::PixelOp>,
}

impl PlotPicture {
    /// The corners of the whole picture on the sheet, in order.
    pub fn corners(&self) -> [Point; 4] {
        let (w, h) = (f64::from(self.size_px.0), f64::from(self.size_px.1));
        let at = |x: f64, y: f64| {
            Point::new(
                self.origin.x + self.u.x * x + self.v.x * y,
                self.origin.y + self.u.y * x + self.v.y * y,
            )
        };
        [at(0.0, 0.0), at(w, 0.0), at(w, h), at(0.0, h)]
    }
}

/// A picture and, when the drawing's frame setting plots it, its frame.
pub(super) fn add_picture(
    sheet: &mut PlotSheet,
    document: &Document,
    image: &crate::ImageEntity,
    (rgb, width, object_over): ([u8; 3], f64, bool),
    view: (&dyn Fn(Point) -> Point, &Bounds, &Bounds),
) {
    let (to_paper, frame, _) = view;
    if !image.show {
        return;
    }
    let origin = to_paper(image.insertion);
    let along = |step: Point| {
        let far = to_paper(Point::new(
            image.insertion.x + step.x,
            image.insertion.y + step.y,
        ));
        Point::new(far.x - origin.x, far.y - origin.y)
    };
    if document.raster_def(image.def).is_some_and(|d| d.loaded) {
        sheet.pictures.push(PlotPicture {
            file: document
                .raster_def(image.def)
                .map(|d| d.path.clone())
                .unwrap_or_default(),
            size_px: image.size_px,
            origin,
            u: along(image.u),
            v: along(image.v),
            clip: image.clipping.then(|| image.clip.clone()).flatten(),
            window: *frame,
            brightness: image.brightness,
            contrast: image.contrast,
            fade: image.fade,
            transparent: image.transparency,
            over: object_over,
            ops: image.ops.clone(),
        });
    }
    if document.raster_settings().frame == crate::ImageFrameMode::DisplayAndPlot {
        let outline: Vec<Point> = image.outline().into_iter().map(to_paper).collect();
        for (points, closed) in clip_polyline(&outline, true, frame) {
            sheet.paths.push(PlotPath {
                points,
                closed,
                rgb,
                width,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::plot::{plot_sheet, PlotSpace};
    use crate::{
        Document, Entity, ImageEntity, ImageFrameMode, PlotArea, PlotScale, PlotSettings, Point,
        RasterImageDef, RasterImageDefId, RasterResolutionUnits,
    };

    /// A model-space drawing with a 100 x 50 picture at (10, 20), one pixel
    /// to a unit, plotted at 1:1 on A4 landscape from the lower left corner.
    fn drawing(loaded: bool) -> Document {
        drawing_with(loaded, |_| {})
    }

    fn drawing_with(loaded: bool, change: impl FnOnce(&mut ImageEntity)) -> Document {
        let mut doc = Document::default();
        doc.push_raster_def(RasterImageDef {
            id: RasterImageDefId(1),
            name: "plan".into(),
            path: "plan.png".into(),
            size_px: (100, 50),
            pixel_size: (1.0, 1.0),
            loaded,
            resolution_units: RasterResolutionUnits::None,
        });
        let mut image = ImageEntity::new(
            RasterImageDefId(1),
            Point::new(10.0, 20.0),
            Point::new(1.0, 0.0),
            Point::new(0.0, 1.0),
            (100, 50),
        )
        .unwrap();
        change(&mut image);
        doc.add(Entity::Image(Box::new(image)));
        let mut plot: PlotSettings = doc.model_plot().clone();
        plot.area = PlotArea::Window {
            first: Point::new(0.0, 0.0),
            second: Point::new(297.0, 210.0),
        };
        plot.scale = PlotScale::Custom {
            paper_units: 1.0,
            drawing_units: 1.0,
        };
        plot.origin_mm = Point::new(0.0, 0.0);
        plot.flags &= !crate::plot_settings::flags::PLOT_CENTERED;
        doc.set_model_plot(plot);
        doc
    }

    #[test]
    fn a_picture_is_placed_on_the_sheet_at_the_plot_scale_and_its_frame_plots() {
        let sheet = plot_sheet(&drawing(true), PlotSpace::Model).unwrap();
        assert_eq!(sheet.pictures.len(), 1);
        let picture = &sheet.pictures[0];
        assert_eq!(picture.file, "plan.png");
        assert_eq!(picture.size_px, (100, 50));
        let [a, b, c, _] = picture.corners();
        assert!((c.x - a.x - 100.0).abs() < 1e-6 && (c.y - a.y - 50.0).abs() < 1e-6);
        assert!((b.x - a.x - 100.0).abs() < 1e-6 && (b.y - a.y).abs() < 1e-6);
        assert_eq!(sheet.paths.len(), 1, "the frame is plotted by default");
    }

    #[test]
    fn the_frame_setting_decides_whether_the_frame_plots() {
        for (mode, paths) in [
            (ImageFrameMode::Hidden, 0),
            (ImageFrameMode::DisplayOnly, 0),
            (ImageFrameMode::DisplayAndPlot, 1),
        ] {
            let mut doc = drawing(true);
            let mut settings = doc.raster_settings();
            settings.frame = mode;
            doc.set_raster_settings(settings);
            let sheet = plot_sheet(&doc, PlotSpace::Model).unwrap();
            assert_eq!(sheet.paths.len(), paths, "{mode:?}");
            assert_eq!(
                sheet.pictures.len(),
                1,
                "the picture plots whatever the frame"
            );
        }
    }

    #[test]
    fn an_unloaded_picture_is_not_plotted_and_a_hidden_one_neither() {
        let sheet = plot_sheet(&drawing(false), PlotSpace::Model).unwrap();
        assert!(sheet.pictures.is_empty());
        let doc = drawing_with(true, |i| i.show = false);
        let sheet = plot_sheet(&doc, PlotSpace::Model).unwrap();
        assert!(sheet.pictures.is_empty() && sheet.paths.is_empty());
    }

    #[test]
    fn a_picture_plots_over_the_lines_only_when_it_is_drawn_after_them() {
        let mut doc = drawing(true);
        assert!(plot_sheet(&doc, PlotSpace::Model).unwrap().pictures[0].over);
        doc.add(Entity::Line {
            start: Point::new(0.0, 0.0),
            end: Point::new(5.0, 5.0),
        });
        assert!(!plot_sheet(&doc, PlotSpace::Model).unwrap().pictures[0].over);
    }

    #[test]
    fn the_picture_keeps_its_levels_and_clip_for_the_writers() {
        let doc = drawing_with(true, |i| {
            i.brightness = 70;
            i.contrast = 30;
            i.fade = 20;
            i.transparency = true;
        });
        let picture = &plot_sheet(&doc, PlotSpace::Model).unwrap().pictures[0];
        assert_eq!(
            (
                picture.brightness,
                picture.contrast,
                picture.fade,
                picture.transparent
            ),
            (70, 30, 20, true)
        );
        assert!(picture.clip.is_none(), "no clip while clipping is off");
    }
}
