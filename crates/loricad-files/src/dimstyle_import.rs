//! Dimension styles as the DXF and the DWG reader both see them: a record of
//! variables under their DXF group codes, with its text style and the names
//! of its arrowhead blocks, and what one dimension changes in such a record.
//! Each reader looks up its own handles; what the values mean together is
//! settled here, once.

use std::borrow::Cow;

use loricad_core::{Arrow, DimStyle, Document, TextStyleId};

use crate::dxf::dimstyle_codec::{apply, finish, install, Value};

/// `DIMSAH`: the two arrowheads are `DIMBLK1` and `DIMBLK2`, not `DIMBLK`.
const SEPARATE_ARROWS: i32 = 173;
/// `DIMTSZ`: above zero, ticks are drawn instead of arrowheads.
const TICK_SIZE: i32 = 142;

/// A DIMSTYLE record as a file holds it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct StyleRecord {
    pub name: String,
    /// The variables, one value each, in the order a record has them.
    pub vars: Vec<(i32, Value)>,
    /// `DIMTXSTY`.
    pub text_style: Option<TextStyleId>,
    /// The blocks of `DIMBLK`, `DIMBLK1` and `DIMBLK2`; `None` for the closed
    /// filled arrowhead, which has none.
    pub arrows: [Option<String>; 3],
}

/// What is put over a record: the changes of one dimension, or the groups a
/// DXF record holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Changes {
    pub vars: Vec<(i32, Value)>,
    pub text_style: Option<TextStyleId>,
    /// As in [`StyleRecord::arrows`], for those changed: an empty name is the
    /// closed filled arrowhead.
    pub arrows: [Option<String>; 3],
}

/// The arrowhead an arrowhead block stands for. No block is the closed filled
/// one; an arrowhead not drawn here (dot, box, a user's block...) falls back
/// to it.
fn arrow(block: Option<&str>) -> Arrow {
    // Before R2000 the record stores the name without its underscore.
    let name = block.map(|b| b.trim_start_matches('_').to_ascii_uppercase());
    match name.as_deref() {
        Some("OPEN") => Arrow::Open,
        Some("NONE") => Arrow::None,
        Some("ARCHTICK" | "OBLIQUE") => Arrow::Tick,
        _ => Arrow::Closed,
    }
}

impl StyleRecord {
    /// Whether `code` holds a number above zero.
    fn is_on(&self, code: i32) -> bool {
        self.vars.iter().any(|(c, v)| {
            *c == code
                && match v {
                    Value::Real(r) => *r > 0.0,
                    Value::Int(i) => *i > 0,
                    Value::Text(_) => false,
                }
        })
    }

    /// The record as a style.
    fn style(&self) -> DimStyle {
        let mut style = DimStyle {
            name: self.name.trim().to_owned(),
            text_style: self.text_style.unwrap_or(TextStyleId::STANDARD),
            ..DimStyle::default()
        };
        let [both, first, second] = self.arrows.each_ref().map(Option::as_deref);
        if self.is_on(SEPARATE_ARROWS) {
            // AutoCAD draws `DIMBLK` for one that has no block.
            let [first, second] = [first, second].map(|name| arrow(name.or(both)));
            style.arrow = first;
            style.arrow2 = (second != first).then_some(second);
        } else {
            style.arrow = arrow(both);
        }
        for (code, value) in &self.vars {
            apply(&mut style, *code, value);
        }
        if self.is_on(TICK_SIZE) {
            style.arrow2 = None;
        }
        finish(&mut style);
        style.sanitized()
    }

    /// The record with `changes` over it.
    pub(crate) fn with(mut self, changes: &Changes) -> Self {
        let own = self.vars.len();
        for (code, value) in &changes.vars {
            match self.vars.iter_mut().find(|(c, _)| c == code) {
                Some((_, v)) => v.clone_from(value),
                None => self.vars.push((*code, value.clone())),
            }
        }
        // Those the record lacks in the order a record has them.
        if let Some(added) = self.vars.get_mut(own..) {
            added.sort_by_key(|(code, _)| *code);
        }
        self.text_style = changes.text_style.or(self.text_style);
        for (arrow, changed) in self.arrows.iter_mut().zip(&changes.arrows) {
            if let Some(name) = changed {
                *arrow = Some(name.clone()).filter(|n| !n.is_empty());
            }
        }
        self
    }
}

/// A style of the drawing and the record it was made from, without which what
/// a dimension changes cannot be told from what the style settled.
struct Known {
    style: DimStyle,
    record: StyleRecord,
}

/// The dimension styles of a file, in its order.
#[derive(Default)]
pub(crate) struct StyleTable {
    known: Vec<Known>,
}

impl StyleTable {
    /// Add a record and give its position. One with no name is left out; one
    /// with the name of a record before it gives that one's position.
    pub(crate) fn push(&mut self, record: StyleRecord) -> Option<usize> {
        let style = record.style();
        if style.name.is_empty() {
            return None;
        }
        self.find(&style.name).or_else(|| {
            self.known.push(Known { style, record });
            Some(self.known.len() - 1)
        })
    }

    /// The position of the style called `name`, ignoring case.
    pub(crate) fn find(&self, name: &str) -> Option<usize> {
        let name = name.trim().to_lowercase();
        self.known
            .iter()
            .position(|k| k.style.name.to_lowercase() == name)
    }

    /// The style at `at` with what a dimension changes in it; with no style,
    /// the changes are made to the stock one. They are put in the style's
    /// record, which is then read as any other: variables that only mean
    /// something together (the plus and minus of a tolerance, the tick size
    /// and the arrowheads) are weighed together, wherever each comes from.
    pub(crate) fn changed(&self, at: Option<usize>, changes: &Changes) -> Cow<'_, DimStyle> {
        match at.and_then(|i| self.known.get(i)) {
            Some(known) if *changes == Changes::default() => Cow::Borrowed(&known.style),
            Some(known) => Cow::Owned(known.record.clone().with(changes).style()),
            None => {
                let stock = StyleRecord {
                    name: DimStyle::default().name,
                    ..StyleRecord::default()
                };
                Cow::Owned(stock.with(changes).style())
            }
        }
    }

    /// Put the styles in the drawing, `Standard` first and current.
    pub(crate) fn install(&self, document: &mut Document) {
        let styles = self.known.iter().map(|k| k.style.clone()).collect();
        install(document, styles);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(name: &str, vars: &[(i32, f64)], arrows: [Option<&str>; 3]) -> StyleRecord {
        StyleRecord {
            name: name.to_owned(),
            vars: reals(vars),
            text_style: None,
            arrows: arrows.map(|a| a.map(str::to_owned)),
        }
    }

    fn reals(vars: &[(i32, f64)]) -> Vec<(i32, Value)> {
        vars.iter().map(|(c, r)| (*c, Value::Real(*r))).collect()
    }

    /// `record`'s style with `vars` changed on one dimension.
    fn changed(record: StyleRecord, vars: &[(i32, f64)]) -> DimStyle {
        let changes = Changes {
            vars: reals(vars),
            ..Changes::default()
        };
        changed_by(record, &changes)
    }

    fn changed_by(record: StyleRecord, changes: &Changes) -> DimStyle {
        let mut table = StyleTable::default();
        let at = table.push(record);
        table.changed(at, changes).into_owned()
    }

    #[test]
    fn arrowheads_are_read_from_their_blocks() {
        let arrows = |vars: &[(i32, f64)], names| {
            let style = record("A", vars, names).style();
            (style.arrow, style.arrow2)
        };
        let alone = |name| arrows(&[], [Some(name), None, None]).0;
        assert_eq!(alone("_Open"), Arrow::Open);
        assert_eq!(alone("OBLIQUE"), Arrow::Tick);
        assert_eq!(alone("_Dot"), Arrow::Closed);
        assert_eq!(
            arrows(&[(173, 1.0)], [None, Some("_ArchTick"), Some("_None")]),
            (Arrow::Tick, Some(Arrow::None))
        );
    }

    #[test]
    fn a_tick_size_draws_ticks_at_both_ends() {
        let vars = [(173, 1.0), (142, 1.5)];
        let style = record("T", &vars, [None, Some("_Open"), Some("_Dot")]).style();
        assert_eq!((style.arrow, style.arrow2), (Arrow::Tick, None));
        assert_eq!(style.arrow_size, 1.5);
    }

    #[test]
    fn a_repeated_or_empty_name_is_left_out() {
        let mut table = StyleTable::default();
        assert_eq!(table.push(record("Plans", &[], [None; 3])), Some(0));
        assert_eq!(table.push(record("PLANS", &[], [None; 3])), Some(0));
        assert_eq!(table.push(record(" ", &[], [None; 3])), None);
        assert_eq!(table.find("plans"), Some(0));
        assert_eq!(table.known.len(), 1);
    }

    #[test]
    fn a_dimension_changes_only_what_it_overrides() {
        let plans = record(
            "Plans",
            &[(140, 2.5), (41, 3.0)],
            [Some("_Open"), None, None],
        );
        let style = changed(plans.clone(), &[(140, 5.0)]);
        assert_eq!((style.name.as_str(), style.text_height), ("Plans", 5.0));
        assert_eq!((style.arrow_size, style.arrow), (3.0, Arrow::Open));
        assert_eq!(changed(plans, &[]).text_height, 2.5);
        // With no style to change, the stock one.
        let changes = Changes {
            vars: reals(&[(271, 0.0)]),
            ..Changes::default()
        };
        let style = StyleTable::default().changed(None, &changes).into_owned();
        assert_eq!((style.name.as_str(), style.precision), ("Standard", 0));
    }

    #[test]
    fn an_override_is_weighed_with_the_styles_other_variables() {
        // A symmetrical tolerance whose plus changes is one no more.
        let plans = record("Plans", &[(47, 0.1), (48, 0.1), (71, 1.0)], [None; 3]);
        assert_eq!(changed(plans.clone(), &[]).tol_mode, 1);
        let style = changed(plans, &[(47, 0.2)]);
        assert_eq!(
            (style.tol_mode, style.tol_plus, style.tol_minus),
            (2, 0.2, 0.1)
        );
        // Fixed extension lines switched on: the length is the style's.
        let plans = record("Plans", &[(49, 1.5), (290, 0.0)], [None; 3]);
        assert_eq!(changed(plans.clone(), &[]).ext_fixed, None);
        assert_eq!(changed(plans, &[(290, 1.0)]).ext_fixed, Some(1.5));
        // Without its ticks the style's own arrowheads are back.
        let ticks = record(
            "Plans",
            &[(41, 3.0), (142, 1.0)],
            [Some("_Open"), None, None],
        );
        let style = changed(ticks, &[(142, 0.0)]);
        assert_eq!((style.arrow, style.arrow_size), (Arrow::Open, 3.0));
    }

    #[test]
    fn variables_the_record_lacks_are_put_in_its_order() {
        let plans = record("Plans", &[], [None; 3]);
        assert_eq!(changed(plans, &[(290, 0.0), (49, 1.5)]).ext_fixed, None);
    }

    #[test]
    fn arrowheads_changed_on_one_dimension() {
        let name = |n: &str| Some(n.to_owned());
        let plans = record("Plans", &[], [Some("_Open"), None, None]);
        let two = Changes {
            vars: reals(&[(173, 1.0)]),
            text_style: None,
            arrows: [None, name("_Oblique"), name("")],
        };
        let style = changed_by(plans.clone(), &two);
        assert_eq!(
            (style.arrow, style.arrow2),
            (Arrow::Tick, Some(Arrow::Open)),
            "one with no block is the style's"
        );
        // As AutoCAD makes the second one closed filled.
        let closed = Changes {
            arrows: [name(""), name("_Oblique"), name("")],
            ..two
        };
        let style = changed_by(plans.clone(), &closed);
        assert_eq!(
            (style.arrow, style.arrow2),
            (Arrow::Tick, Some(Arrow::Closed))
        );
        let closed = Changes {
            arrows: [name(""), None, None],
            ..Changes::default()
        };
        assert_eq!(changed_by(plans, &closed).arrow, Arrow::Closed);
    }
}
