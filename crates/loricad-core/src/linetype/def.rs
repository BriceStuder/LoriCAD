//! A linetype definition kept outside any drawing (the content library,
//! issue #324): its `.lin` entry whole, text and shape elements included, and
//! whether its lengths are millimetres or inches. A drawing gets its dashes
//! (`for_drawing`), sized for its `MEASUREMENT`; the text and shapes wait
//! until linetypes can draw them.

use super::lin::{self, LinEntry};
use super::stock::{self, Stock};
use super::StrokeElement;

/// Millimetres in an inch.
const MM_PER_INCH: f64 = 25.4;

#[derive(Clone, Debug, PartialEq)]
pub struct LinetypeDef {
    pub name: String,
    pub description: String,
    /// The pattern line as a `.lin` file has it (`A,...`).
    pub source: String,
    /// Its dashes, gaps and dots, as written.
    pub elements: Vec<StrokeElement>,
    /// It had text or shape elements, which `elements` leaves out.
    pub complex: bool,
    /// Its lengths are millimetres (`acadiso.lin`), not inches (`acad.lin`).
    pub metric: bool,
}

impl LinetypeDef {
    pub fn from_entry(entry: &LinEntry, metric: bool) -> Self {
        Self {
            name: entry.name.clone(),
            description: entry.description.clone(),
            source: entry.source.clone(),
            elements: entry.elements.clone(),
            complex: entry.complex,
            metric,
        }
    }

    /// A stock definition (millimetres).
    pub fn from_stock(stock: &Stock) -> Self {
        let lengths: Vec<String> = stock.pattern.iter().map(|v| v.to_string()).collect();
        Self {
            name: stock.name.to_owned(),
            description: stock.description.to_owned(),
            source: format!("A,{}", lengths.join(",")),
            elements: stock
                .pattern
                .iter()
                .filter_map(|v| StrokeElement::from_dxf(*v))
                .collect(),
            complex: false,
            metric: true,
        }
    }

    /// Every stock definition, in the stock order.
    pub fn stock() -> Vec<Self> {
        stock::LIBRARY.iter().map(Self::from_stock).collect()
    }

    /// The entry as a `.lin` file writes it.
    pub fn to_lin(&self) -> String {
        if self.description.is_empty() {
            format!("*{}\n{}\n", self.name, self.source)
        } else {
            format!("*{},{}\n{}\n", self.name, self.description, self.source)
        }
    }

    /// The first entry of `.lin` text, its lengths in millimetres when
    /// `metric`.
    pub fn parse(text: &str, metric: bool) -> Option<Self> {
        let file = lin::parse(text);
        file.entries.first().map(|e| Self::from_entry(e, metric))
    }

    /// The dashes sized for a drawing whose `MEASUREMENT` is `metric`: as
    /// written where the units agree, otherwise multiplied by 25.4 (inches
    /// into millimetres) or divided by it, so a line looks the same on paper
    /// in either kind of drawing.
    pub fn for_drawing(&self, metric: bool) -> Vec<StrokeElement> {
        let factor = match (self.metric, metric) {
            (false, true) => MM_PER_INCH,
            (true, false) => 1.0 / MM_PER_INCH,
            _ => return self.elements.clone(),
        };
        self.elements
            .iter()
            .map(|e| match *e {
                StrokeElement::Dash(d) => StrokeElement::Dash(d * factor),
                StrokeElement::Gap(g) => StrokeElement::Gap(g * factor),
                StrokeElement::Dot => StrokeElement::Dot,
            })
            .collect()
    }
}

/// Whether `name` is one the app has without a library: the three special
/// records or a stock definition.
pub fn is_built_in(name: &str) -> bool {
    let name = name.trim();
    ["CONTINUOUS", "BYLAYER", "BYBLOCK"]
        .iter()
        .any(|n| n.eq_ignore_ascii_case(name))
        || stock::find(name).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAS: &str = "*GAS_LINE,Gas line ----GAS----GAS----\n\
        A,.5,-.2,[\"GAS\",STANDARD,S=.1,R=0.0,X=-0.1,Y=-.05],-.25\n";

    #[test]
    fn a_complex_entry_keeps_its_text_and_draws_its_dashes() {
        let def = LinetypeDef::parse(GAS, false).unwrap();
        assert!(def.complex);
        assert_eq!(
            def.elements,
            [
                StrokeElement::Dash(0.5),
                StrokeElement::Gap(0.2),
                StrokeElement::Gap(0.25)
            ]
        );
        assert_eq!(LinetypeDef::parse(&def.to_lin(), false), Some(def));
    }

    #[test]
    fn inches_are_sized_for_a_metric_drawing() {
        let def = LinetypeDef::parse("*D\nA,.5,-.25\n", false).unwrap();
        let metric = def.for_drawing(true);
        assert_eq!(
            metric,
            [StrokeElement::Dash(12.7), StrokeElement::Gap(6.35)]
        );
        assert_eq!(def.for_drawing(false), def.elements);
    }

    #[test]
    fn stock_definitions_read_back_and_are_built_in() {
        for def in LinetypeDef::stock() {
            assert!(is_built_in(&def.name), "{}", def.name);
            assert_eq!(LinetypeDef::parse(&def.to_lin(), true), Some(def));
        }
        assert!(is_built_in("continuous"));
        assert!(!is_built_in("GAS_LINE"));
    }
}
