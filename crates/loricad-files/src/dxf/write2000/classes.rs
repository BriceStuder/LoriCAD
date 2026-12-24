//! The CLASSES section of the R2000 writer: the classes the drawing's
//! objects need beside the ones every file has.

use super::version::Version;
use super::Out;

/// What the CLASSES section is written from.
pub(super) struct Counts {
    /// Layouts, with the Model tab.
    pub layouts: usize,
    pub mleader_styles: usize,
    pub multileaders: usize,
    pub tables: usize,
    pub table_styles: usize,
    /// Clipped references, each with a filter.
    pub clips: usize,
    pub arc_lengths: usize,
    pub jogged_radii: usize,
    /// Image definitions, and the images that show them.
    pub images: (usize, usize),
    /// Scales of the annotation scale list.
    pub scales: usize,
}

/// The section. Files from 2004 on say how many objects each class has
/// (group 91): AutoCAD refuses one that does not.
pub(super) fn section(version: Version, counts: &Counts) -> Out {
    let mut classes = Out::new();
    classes.section("CLASSES");
    // (record name, class, application, flags, objects, is an entity)
    let mut all = vec![
        (
            "ACDBDICTIONARYWDFLT",
            "AcDbDictionaryWithDefault",
            "ObjectDBX Classes",
            0,
            1,
            0,
        ),
        (
            "ACDBPLACEHOLDER",
            "AcDbPlaceHolder",
            "ObjectDBX Classes",
            0,
            1,
            0,
        ),
        (
            "LAYOUT",
            "AcDbLayout",
            "ObjectDBX Classes",
            0,
            counts.layouts,
            0,
        ),
    ];
    if counts.multileaders > 0 {
        all.push((
            "MLEADERSTYLE",
            "AcDbMLeaderStyle",
            "ACDB_MLEADERSTYLE_CLASS",
            4095,
            counts.mleader_styles,
            0,
        ));
        all.push((
            "MULTILEADER",
            "AcDbMLeader",
            "ACDB_MLEADER_CLASS",
            1025,
            counts.multileaders,
            1,
        ));
    }
    if counts.tables > 0 {
        all.push((
            "ACAD_TABLE",
            "AcDbTable",
            "ObjectDBX Classes",
            1025,
            counts.tables,
            1,
        ));
        all.push((
            "TABLESTYLE",
            "AcDbTableStyle",
            "ObjectDBX Classes",
            4095,
            counts.table_styles,
            0,
        ));
    }
    if counts.clips > 0 {
        all.push((
            "SPATIAL_FILTER",
            "AcDbSpatialFilter",
            "ObjectDBX Classes",
            0,
            counts.clips,
            0,
        ));
    }
    if counts.scales > 0 {
        all.push((
            "SCALE",
            "AcDbScale",
            "ObjectDBX Classes",
            1153,
            counts.scales,
            0,
        ));
    }
    for (name, class, count) in [
        ("ARC_DIMENSION", "AcDbArcDimension", counts.arc_lengths),
        (
            "LARGE_RADIAL_DIMENSION",
            "AcDbRadialDimensionLarge",
            counts.jogged_radii,
        ),
    ] {
        if count > 0 {
            all.push((name, class, "ObjectDBX Classes", 1025, count, 1));
        }
    }
    let (definitions, images) = counts.images;
    if definitions > 0 {
        for (name, class, flags, count, entity) in [
            ("RASTERVARIABLES", "AcDbRasterVariables", 0, 1, 0),
            ("IMAGEDEF", "AcDbRasterImageDef", 0, definitions, 0),
            (
                "IMAGEDEF_REACTOR",
                "AcDbRasterImageDefReactor",
                1,
                images,
                0,
            ),
            ("IMAGE", "AcDbRasterImage", 2175, images, 1),
        ] {
            all.push((name, class, "ISM", flags, count, entity));
        }
    }
    for (name, class, app, flags, count, entity) in all {
        classes.pair(0, "CLASS");
        classes.pair(1, name);
        classes.pair(2, class);
        classes.pair(3, app);
        classes.pair(90, flags);
        if version > Version::R2000 {
            classes.pair(91, count);
        }
        classes.pair(280, 0);
        classes.pair(281, entity);
    }
    classes.end_section();
    classes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_class_is_counted_from_2004_on_and_none_before() {
        let counts = Counts {
            layouts: 2,
            mleader_styles: 0,
            multileaders: 0,
            tables: 0,
            table_styles: 0,
            clips: 0,
            arc_lengths: 0,
            jogged_radii: 0,
            images: (0, 0),
            scales: 0,
        };
        for (version, expected) in [
            (Version::R2000, 0),
            (Version::R2007, 3),
            (Version::R2010, 3),
        ] {
            let text = section(version, &counts).text;
            assert_eq!(text.matches("  0\r\nCLASS\r\n").count(), 3);
            assert_eq!(text.matches("\r\n 91\r\n").count(), expected);
        }
    }
}
