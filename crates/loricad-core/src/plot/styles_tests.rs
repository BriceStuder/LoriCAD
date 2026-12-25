use super::*;
use crate::mtext::{BackgroundFill, MTextBackground};
use crate::plot::{plot_sheet, PlotSpace};
use crate::{Attr, Attributes, Color, Document, Entity, LayerId, LayoutId, MText, Point};
use crate::{TextStyleId, ViewportId};

const YELLOW: [u8; 3] = [255, 255, 0];
const WHITE: [u8; 3] = [255; 3];
const BLACK: [u8; 3] = [0; 3];

/// A yellow line, a white one, and a yellow text on a `behind` background,
/// in model space (seen by a layout's viewport) and on that layout's sheet.
fn drawing(behind: BackgroundFill) -> (Document, LayoutId) {
    let mut doc = Document::default();
    let (sheet, viewport): (_, ViewportId) = doc.add_new_layout("A", 297.0, 210.0);
    let Some(Entity::Viewport(mut view)) = doc.object(viewport).map(|o| o.entity.clone()) else {
        panic!("the new layout has a viewport");
    };
    view.view_center = Point::new(50.0, 50.0);
    view.scale = 1.0;
    doc.replace(viewport, Entity::Viewport(view));
    for space in [None, Some(sheet)] {
        doc.set_active_layout(space);
        let mut add = |entity, [r, g, b]: [u8; 3]| {
            let mut attrs = Attributes::on_layer(LayerId::DEFAULT);
            attrs.color = Attr::Set(Color::Rgb(r, g, b));
            doc.add_with(entity, attrs);
        };
        for (y, colour) in [(40.0, YELLOW), (45.0, WHITE)] {
            let (start, end) = (Point::new(40.0, y), Point::new(60.0, y));
            add(Entity::Line { start, end }, colour);
        }
        let at = Point::new(40.0, 55.0);
        let mut text = MText::new(at, 3.0, "135", TextStyleId::STANDARD);
        text.background = Some(MTextBackground {
            fill: behind,
            scale: 1.1,
        });
        add(Entity::MText(Box::new(text)), YELLOW);
    }
    doc.set_active_layout(None);
    (doc, sheet)
}

/// The colours of the paths, and of the fills with their roles.
type Colours = (Vec<[u8; 3]>, Vec<(FillRole, [u8; 3])>);

/// `space` plotted with `table`: the colours of its paths and of its fills.
fn plotted((mut doc, sheet): (Document, LayoutId), model: bool, table: &str) -> Colours {
    let mut plot = doc.model_plot().clone();
    plot.style_sheet = table.into();
    doc.set_model_plot(plot);
    let mut layouts = doc.layouts().to_vec();
    layouts[0].plot.style_sheet = table.into();
    doc.set_layouts(layouts);
    let space = match model {
        true => PlotSpace::Model,
        false => PlotSpace::Layout(sheet),
    };
    let sheet = plot_sheet(&doc, space).unwrap();
    (
        sheet.paths.iter().map(|p| p.rgb).collect(),
        sheet.fills.iter().map(|f| (f.role, f.rgb)).collect(),
    )
}

const YELLOW_FILL: BackgroundFill = BackgroundFill::Color(Color::Rgb(255, 255, 0));

#[test]
fn a_table_is_known_by_its_name_in_any_case() {
    for (name, table) in [
        ("", StyleTable::None),
        ("  ", StyleTable::None),
        ("acad.ctb", StyleTable::Acad),
        ("Monochrome.CTB", StyleTable::Monochrome),
        ("GRAYSCALE.ctb", StyleTable::Grayscale),
        ("bureau.ctb", StyleTable::Unknown),
        ("monochrome.stb", StyleTable::Unknown),
    ] {
        assert_eq!(StyleTable::named(name), table, "{name:?}");
    }
    for table in StyleTable::BUILT_IN {
        assert_eq!(StyleTable::named(table.file_name()), table);
    }
}

#[test]
fn no_table_acad_and_an_unknown_one_keep_the_drawings_colours() {
    for table in ["", "acad.ctb", "bureau.ctb", "office.stb"] {
        for model in [true, false] {
            let (paths, fills) = plotted(drawing(YELLOW_FILL), model, table);
            assert!(paths.contains(&YELLOW) && paths.contains(&WHITE), "{table}");
            assert!(fills.iter().all(|f| f.1 == YELLOW), "{table}");
        }
    }
}

#[test]
fn monochrome_is_black_everywhere_with_white_behind_the_words() {
    for behind in [YELLOW_FILL, BackgroundFill::Window] {
        for model in [true, false] {
            let (paths, fills) = plotted(drawing(behind), model, "Monochrome.ctb");
            // The layout has its own two lines and the two in its viewport.
            assert_eq!(paths, vec![BLACK; if model { 2 } else { 4 }]);
            assert_eq!(fills.len(), if model { 2 } else { 4 });
            for (role, rgb) in fills {
                let ink = role == FillRole::Ink;
                assert_eq!(rgb, if ink { BLACK } else { WHITE }, "{role:?}");
            }
        }
    }
}

#[test]
fn grayscale_follows_how_light_a_colour_looks() {
    let (paths, fills) = plotted(drawing(YELLOW_FILL), true, "grayscale.ctb");
    assert_eq!(paths, [[226; 3], WHITE]);
    assert!(fills.iter().all(|f| f.1 == [226; 3]));
    let greys = [[255, 0, 0], [0, 255, 0], [0, 0, 255], BLACK, WHITE].map(grey);
    assert_eq!(greys, [76, 150, 29, 0, 255]);
}

#[test]
fn a_table_is_left_out_when_plot_styles_are_off() {
    let (mut doc, sheet) = drawing(YELLOW_FILL);
    let mut plot = doc.model_plot().clone();
    plot.flags &= !flags::PLOT_PLOT_STYLES;
    doc.set_model_plot(plot);
    let (paths, _) = plotted((doc, sheet), true, "monochrome.ctb");
    assert_eq!(paths, [YELLOW, WHITE]);
}
