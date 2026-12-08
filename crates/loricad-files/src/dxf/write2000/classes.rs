//! The CLASSES section of the R2000 writer: the classes the drawing's
//! objects need beside the ones every file has.

use super::Out;

/// What the CLASSES section is written from.
pub(super) struct Counts {
    /// Layouts, with the Model tab.
    pub layouts: usize,
    pub mleader_styles: usize,
    pub multileaders: usize,
    pub tables: usize,
    pub table_styles: usize,
}

/// The section. Files from 2004 on say how many objects each class has
/// (group 91), which is written whenever the drawing has multileaders or
/// tables (they make the file AutoCAD 2008's).
pub(super) fn section(counts: &Counts) -> Out {
    let mut classes = Out::new();
    classes.section("CLASSES");
    let counted = counts.multileaders > 0 || counts.tables > 0;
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
    for (name, class, app, flags, count, entity) in all {
        classes.pair(0, "CLASS");
        classes.pair(1, name);
        classes.pair(2, class);
        classes.pair(3, app);
        classes.pair(90, flags);
        if counted {
            classes.pair(91, count);
        }
        classes.pair(280, 0);
        classes.pair(281, entity);
    }
    classes.end_section();
    classes
}
