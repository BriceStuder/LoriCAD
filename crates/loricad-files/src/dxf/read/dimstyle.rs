//! The DIMSTYLE table, and the variables one dimension changes in its style
//! (`ACAD`/`DSTYLE` extended data). Both name text styles and arrowhead
//! blocks by handle; what the values come to is `dimstyle_import`'s, shared
//! with the DWG reader.

use std::collections::HashMap;

use loricad_core::TextStyleId;

use super::{decode, text, Group, Importer, Record};
use crate::dimstyle_import::{Changes, StyleRecord, StyleTable};
use crate::dxf::dimstyle_codec::Value;

/// What AutoCAD leaves out of a DIMSTYLE record: a variable at AutoCAD's own
/// default, which is inches whatever the drawing is in. These are the values
/// of `Standard` in a DWG, where a record holds them all, and in an R12 DXF,
/// where AutoCAD writes them all. The two texts (3, 4) are empty.
const LEFT_OUT: &[(i32, f64)] = &[
    (40, 1.0),
    (41, 0.18),
    (42, 0.0625),
    (43, 0.38),
    (44, 0.18),
    (45, 0.0),
    (47, 0.0),
    (48, 0.0),
    (49, 1.0),
    (69, 0.0),
    (71, 0.0),
    (72, 0.0),
    (73, 1.0),
    (74, 1.0),
    (75, 0.0),
    (76, 0.0),
    (77, 0.0),
    (78, 0.0),
    (90, 0.0),
    (140, 0.18),
    (141, 0.09),
    (142, 0.0),
    (143, 25.4),
    (144, 1.0),
    (146, 1.0),
    (147, 0.09),
    (170, 0.0),
    (171, 2.0),
    (172, 0.0),
    (174, 0.0),
    (179, 0.0),
    (271, 4.0),
    (272, 4.0),
    (275, 0.0),
    (277, 2.0),
    (278, 46.0),
    (279, 0.0),
    (280, 0.0),
    (281, 0.0),
    (282, 0.0),
    (283, 1.0),
    (289, 3.0),
    (290, 0.0),
];

/// What the dimensions of a file need besides their own records.
#[derive(Default)]
pub(super) struct Styles {
    pub(super) table: StyleTable,
    /// Block names by the handle of their BLOCK_RECORD, for arrowheads.
    blocks: HashMap<String, String>,
}

impl Styles {
    /// The style variables in `pairs` of a group code and its value. An
    /// arrowhead is a block's handle (342 to 344), or its name in R12 (5 to
    /// 7); a handle that names nothing is the closed filled arrowhead, or the
    /// `Standard` text style.
    fn changes<'a>(
        &self,
        pairs: impl Iterator<Item = (i32, &'a str)>,
        text_styles: &text::Styles,
    ) -> Changes {
        let mut changes = Changes::default();
        for (code, value) in pairs {
            match code {
                3 | 4 => changes.vars.push((code, Value::Text(decode(value)))),
                5 => changes.arrows[0] = Some(decode(value)),
                6 => changes.arrows[1] = Some(decode(value)),
                7 => changes.arrows[2] = Some(decode(value)),
                340 => {
                    let style = text_styles.by_handle.get(value).copied();
                    changes.text_style = Some(style.unwrap_or(TextStyleId::STANDARD));
                }
                342 => changes.arrows[0] = Some(self.block(value)),
                343 => changes.arrows[1] = Some(self.block(value)),
                344 => changes.arrows[2] = Some(self.block(value)),
                _ => {
                    if let Ok(number) = value.trim().parse() {
                        changes.vars.push((code, Value::Real(number)));
                    }
                }
            }
        }
        changes
    }

    fn block(&self, handle: &str) -> String {
        self.blocks.get(handle).cloned().unwrap_or_default()
    }
}

/// The variables a DIMSTYLE record holds. Its flags are under 70, as
/// `DIMTFILLCLR` is, which comes after `DIMTFILL` (69); its extended data is
/// not variables.
fn variables(record: &Record) -> impl Iterator<Item = (i32, &str)> {
    let mut fill = false;
    record
        .groups
        .iter()
        .take_while(|g| g.code != 1001)
        .filter(move |g| {
            fill |= g.code == 69;
            g.code != 70 || fill
        })
        .map(|g| (g.code, g.value.as_str()))
}

/// The variables `groups` override: the pairs inside `ACAD` / `DSTYLE`
/// extended data.
pub(super) fn overrides(groups: &[Group]) -> Vec<(i32, &str)> {
    let mut found = Vec::new();
    let start = groups.windows(3).position(|w| {
        (w[0].code == 1001 && w[0].value == "ACAD")
            && (w[1].code == 1000 && w[1].value.trim() == "DSTYLE")
            && (w[2].code == 1002 && w[2].value == "{")
    });
    let mut rest = start.map_or(&[][..], |at| &groups[at + 3..]);
    while let [first, value, after @ ..] = rest {
        if first.code == 1002 && first.value == "}" {
            break;
        }
        rest = &rest[1..];
        // Each variable is its code in a 1070 group, then its value.
        if first.code == 1070 {
            if let Ok(code) = first.value.trim().parse() {
                found.push((code, value.value.as_str()));
            }
            rest = after;
        }
    }
    found
}

impl Importer {
    /// The DIMSTYLE table, read after the text styles it names and before
    /// the entities that name its styles.
    pub(super) fn scan_dim_styles(&mut self, records: &[Record]) {
        for record in records.iter().filter(|r| r.name == "BLOCK_RECORD") {
            if let (Some(handle), Some(name)) = (record.text(5), record.text(2)) {
                let name = decode(name);
                self.dim_styles.blocks.insert(handle.to_owned(), name);
            }
        }
        for record in records.iter().filter(|r| r.name == "DIMSTYLE") {
            let Some(name) = record.text(2) else {
                continue;
            };
            let held = self
                .dim_styles
                .changes(variables(record), &self.text_styles);
            let left_out = StyleRecord {
                name: decode(name),
                vars: LEFT_OUT
                    .iter()
                    .map(|(code, value)| (*code, Value::Real(*value)))
                    .collect(),
                ..StyleRecord::default()
            };
            self.dim_styles.table.push(left_out.with(&held));
        }
    }

    /// What the dimension `record` changes in its style.
    pub(super) fn dim_overrides(&self, record: &Record) -> Changes {
        let pairs = overrides(&record.groups).into_iter();
        self.dim_styles.changes(pairs, &self.text_styles)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dxf::dimstyle_codec::codes;
    use loricad_core::{Arrow, DimStyle, Document, Entity};

    fn group(code: i32, value: &str) -> Group {
        Group {
            code,
            value: value.to_owned(),
        }
    }

    #[test]
    fn overrides_are_the_pairs_inside_the_dstyle_braces() {
        let groups = vec![
            group(3, "Standard"),
            group(1001, "ACAD"),
            group(1000, "DSTYLE"),
            group(1002, "{"),
            group(1070, "140"),
            group(1040, "5.5"),
            group(1070, "77"),
            group(1070, "0"),
            group(1070, "3"),
            group(1000, "<> mm"),
            group(1070, "343"),
            group(1005, "2E7"),
            group(1002, "}"),
            group(1001, "OTHER"),
            group(1070, "41"),
            group(1040, "9.0"),
        ];
        assert_eq!(
            overrides(&groups),
            [(140, "5.5"), (77, "0"), (3, "<> mm"), (343, "2E7")]
        );
        assert!(overrides(&[group(1001, "ACAD"), group(1000, "OTHER")]).is_empty());
    }

    #[test]
    fn every_variable_kept_has_a_value_when_left_out() {
        for (code, _) in codes(&DimStyle::default()) {
            let known = LEFT_OUT.iter().any(|(c, _)| *c == code);
            assert!(known || matches!(code, 3 | 4), "{code}");
        }
    }

    /// The tables AutoCAD writes, cut to what matters: `styles` in the
    /// DIMSTYLE table, and a horizontal dimension in `named` with `own` after
    /// its style.
    fn drawing(styles: &str, named: &str, own: &str) -> Document {
        let text = format!(
            "0\nSECTION\n2\nTABLES\n\
             0\nTABLE\n2\nSTYLE\n0\nSTYLE\n5\n11\n2\nStandard\n3\ntxt\n\
             0\nSTYLE\n5\n2E0\n2\nArial\n3\narial.ttf\n0\nENDTAB\n\
             0\nTABLE\n2\nDIMSTYLE\n{styles}0\nENDTAB\n\
             0\nTABLE\n2\nBLOCK_RECORD\n0\nBLOCK_RECORD\n5\n2DB\n2\n_Oblique\n\
             0\nBLOCK_RECORD\n5\n2E9\n2\n_None\n0\nENDTAB\n0\nENDSEC\n\
             0\nSECTION\n2\nENTITIES\n0\nDIMENSION\n8\n0\n100\nAcDbDimension\n\
             10\n40\n20\n10\n{named}100\nAcDbAlignedDimension\n13\n0\n23\n0\n\
             14\n40\n24\n0\n100\nAcDbRotatedDimension\n{own}0\nENDSEC\n0\nEOF\n"
        );
        super::super::read(text.as_bytes()).unwrap().document
    }

    fn of_dimension(document: &Document) -> DimStyle {
        match &document.objects()[0].entity {
            Entity::Dimension(d) => d.style.clone(),
            other => panic!("{other:?}"),
        }
    }

    fn text_style_name(document: &Document, style: &DimStyle) -> String {
        document.text_style(style.text_style).unwrap().name.clone()
    }

    #[test]
    fn a_variable_left_out_has_autocads_value_not_ours() {
        // All that AutoCAD 2010 writes of its `Standard`.
        let standard = "0\nDIMSTYLE\n105\n2B6\n2\nStandard\n70\n0\n340\n11\n";
        let style = of_dimension(&drawing(standard, "3\nStandard\n", ""));
        assert_eq!(
            (style.text_height, style.arrow_size, style.text_gap),
            (0.18, 0.18, 0.09)
        );
        assert_eq!((style.text_above, style.precision), (0, 4));
        assert!(style.inside_horizontal && style.outside_horizontal);
        assert_eq!(style.ext_fixed, None);
        // A length for fixed extension lines does not switch them on.
        let length = "0\nDIMSTYLE\n2\nCREAO\n70\n0\n49\n1.25\n140\n2.5\n";
        let style = of_dimension(&drawing(length, "3\nCREAO\n", ""));
        assert_eq!((style.ext_fixed, style.text_height), (None, 2.5));
        let on = format!("{length}290\n1\n");
        let style = of_dimension(&drawing(&on, "3\nCREAO\n", ""));
        assert_eq!(style.ext_fixed, Some(1.25));
    }

    #[test]
    fn a_dimension_in_no_style_of_the_table_has_the_stock_one() {
        let standard = "0\nDIMSTYLE\n2\nStandard\n70\n0\n140\n7.0\n";
        for named in ["3\nGone\n", ""] {
            let style = of_dimension(&drawing(standard, named, ""));
            assert_eq!(style, DimStyle::default());
        }
    }

    #[test]
    fn handles_name_the_text_style_and_the_arrowheads() {
        let archi = "0\nDIMSTYLE\n2\nArchi\n70\n0\n4\n in\n340\n2E0\n342\n2DB\n";
        let document = drawing(archi, "3\nArchi\n", "");
        let style = of_dimension(&document);
        assert_eq!((style.arrow, style.arrow2), (Arrow::Tick, None));
        assert_eq!(style.alt_post, " in", "the space is part of it");
        assert_eq!(text_style_name(&document, &style), "Arial");
        assert_eq!(document.dim_style_named("Archi"), Some(&style));
        // Two arrowheads, the first with no block, then one gone missing.
        let two = "0\nDIMSTYLE\n2\nDeux\n70\n0\n173\n1\n344\n2E9\n";
        let style = of_dimension(&drawing(two, "3\nDeux\n", ""));
        assert_eq!(
            (style.arrow, style.arrow2),
            (Arrow::Closed, Some(Arrow::None))
        );
        let lost = "0\nDIMSTYLE\n2\nLost\n70\n0\n340\nFF\n342\nFF\n";
        let document = drawing(lost, "3\nLost\n", "");
        let style = of_dimension(&document);
        assert_eq!(style.arrow, Arrow::Closed);
        assert_eq!(text_style_name(&document, &style), "Standard");
    }

    #[test]
    fn r12_names_its_arrowheads() {
        let archi = "0\nDIMSTYLE\n2\nARCHI\n70\n0\n5\nOBLIQUE\n6\n\n7\n\n";
        let style = of_dimension(&drawing(archi, "3\nARCHI\n", ""));
        assert_eq!(style.arrow, Arrow::Tick);
    }

    #[test]
    fn a_dimension_changes_its_arrowheads_and_text_style() {
        let plans = "0\nDIMSTYLE\n2\nPlans\n70\n0\n140\n2.5\n342\n2DB\n";
        let own = "1001\nACAD\n1000\nDSTYLE\n1002\n{\n1070\n173\n1070\n1\n\
                   1070\n344\n1005\n2E9\n1070\n340\n1005\n2E0\n\
                   1070\n3\n1000\n suffixe\n1002\n}\n";
        let document = drawing(plans, "3\nPlans\n", own);
        let style = of_dimension(&document);
        assert_eq!(
            (style.arrow, style.arrow2),
            (Arrow::Tick, Some(Arrow::None))
        );
        assert_eq!(text_style_name(&document, &style), "Arial");
        assert_eq!((style.post.as_str(), style.text_height), (" suffixe", 2.5));
        let plans = document.dim_style_named("Plans").unwrap();
        assert_eq!(plans.arrow, Arrow::Tick);
    }
}
