//! Pattern definitions: the `.pat` text format and the patterns built in.
//!
//! ```text
//! *pattern-name, description
//! angle, x-origin,y-origin, delta-x,delta-y, dash-1,dash-2,...
//! ```
//!
//! `delta-x` slides each copy along the line and `delta-y` is the distance
//! between copies, so a line's step is `(delta-x, delta-y)` turned by its
//! angle. Positive dashes draw, negative ones skip and zero is a dot.

/// One line of a pattern definition, as written in a `.pat` file.
#[derive(Clone, Debug, PartialEq)]
pub struct PatternDefLine {
    /// Degrees.
    pub angle: f64,
    pub origin: (f64, f64),
    pub delta: (f64, f64),
    pub dashes: Vec<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PatternDef {
    pub name: String,
    pub description: String,
    pub lines: Vec<PatternDefLine>,
    /// The definition's sizes are millimetres (`acadiso.pat`), not inches
    /// (`acad.pat`).
    pub metric: bool,
}

/// Millimetres in an inch.
const MM_PER_INCH: f64 = 25.4;

impl PatternDef {
    /// The definition sized for a drawing whose `MEASUREMENT` is `metric`:
    /// the same where the units agree, otherwise its offsets, origins and
    /// dashes multiplied by 25.4 (inches into millimetres) or divided by it,
    /// so a pattern looks the same size on paper in either kind of drawing.
    pub fn for_drawing(&self, metric: bool) -> PatternDef {
        let factor = match (self.metric, metric) {
            (false, true) => MM_PER_INCH,
            (true, false) => 1.0 / MM_PER_INCH,
            _ => return self.clone(),
        };
        PatternDef {
            lines: self
                .lines
                .iter()
                .map(|l| PatternDefLine {
                    angle: l.angle,
                    origin: (l.origin.0 * factor, l.origin.1 * factor),
                    delta: (l.delta.0 * factor, l.delta.1 * factor),
                    dashes: l.dashes.iter().map(|d| d * factor).collect(),
                })
                .collect(),
            metric,
            ..self.clone()
        }
    }

    /// The definition as `.pat` text (one pattern; the unit is not written,
    /// as a `.pat` file does not say it).
    pub fn to_pat(&self) -> String {
        let mut text = format!("*{}", self.name);
        if !self.description.is_empty() {
            text.push_str(", ");
            text.push_str(&self.description);
        }
        text.push('\n');
        for l in &self.lines {
            let mut numbers = vec![l.angle, l.origin.0, l.origin.1, l.delta.0, l.delta.1];
            numbers.extend(&l.dashes);
            let numbers: Vec<String> = numbers.iter().map(|n| n.to_string()).collect();
            text.push_str(&numbers.join(","));
            text.push('\n');
        }
        text
    }
}

/// Whether `name` (any case) is a fill or pattern that is built in: SOLID,
/// USER, `_USER` or one of [`builtin`]'s.
pub fn is_built_in(name: &str) -> bool {
    let name = name.trim();
    ["SOLID", "USER", "_USER"]
        .iter()
        .any(|n| n.eq_ignore_ascii_case(name))
        || builtin().find(name).is_some()
}

/// A set of pattern definitions, looked up by name ignoring case.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PatternCatalog {
    pub patterns: Vec<PatternDef>,
}

/// Longest pattern name AutoCAD allows.
pub const MAX_NAME: usize = 31;
/// Most dashes one definition line may have in a file read here.
const MAX_DASHES: usize = 64;
/// Most lines one pattern may have.
const MAX_LINES: usize = 64;

impl PatternCatalog {
    /// Reads `.pat` text. Comments (`;` to the end of the line) and blank
    /// lines are ignored; a pattern or line that is not valid is left out.
    pub fn parse(text: &str) -> Self {
        let mut patterns: Vec<PatternDef> = Vec::new();
        let mut open: Option<PatternDef> = None;
        for raw in text.lines() {
            let line = raw.split(';').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            if let Some(header) = line.strip_prefix('*') {
                patterns.extend(open.take());
                let (name, description) = match header.split_once(',') {
                    Some((n, d)) => (n.trim(), d.trim()),
                    None => (header.trim(), ""),
                };
                open = (!name.is_empty() && name.len() <= MAX_NAME).then(|| PatternDef {
                    name: name.to_owned(),
                    description: description.to_owned(),
                    lines: Vec::new(),
                    metric: false,
                });
            } else if let Some(def) = open.as_mut() {
                match parse_line(line) {
                    Some(l) if def.lines.len() < MAX_LINES => def.lines.push(l),
                    _ => open = None,
                }
            }
        }
        patterns.extend(open);
        patterns.retain(|p| !p.lines.is_empty());
        Self { patterns }
    }

    /// Marks every pattern as written in millimetres (an `acadiso.pat`-style
    /// file).
    pub fn in_millimetres(mut self) -> Self {
        for p in &mut self.patterns {
            p.metric = true;
        }
        self
    }

    pub fn find(&self, name: &str) -> Option<&PatternDef> {
        self.patterns
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(name))
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.patterns.iter().map(|p| p.name.as_str())
    }
}

fn parse_line(line: &str) -> Option<PatternDefLine> {
    let numbers: Vec<f64> = line
        .split(',')
        .map(|s| s.trim().parse::<f64>().ok().filter(|v| v.is_finite()))
        .collect::<Option<_>>()?;
    if numbers.len() < 5 || numbers.len() - 5 > MAX_DASHES {
        return None;
    }
    Some(PatternDefLine {
        angle: numbers[0],
        origin: (numbers[1], numbers[2]),
        delta: (numbers[3], numbers[4]),
        dashes: numbers[5..].to_vec(),
    })
}

/// The patterns built in: a starting set in AutoCAD's imperial units
/// (`acad.pat`), where scale 1 draws `ANSI31` lines an eighth of an inch
/// apart, then the metric ones. Each is sized for the drawing with
/// [`PatternDef::for_drawing`]. Solid fill is not a pattern and is not listed.
pub fn builtin() -> &'static PatternCatalog {
    use std::sync::OnceLock;
    static CATALOG: OnceLock<PatternCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let mut catalog = PatternCatalog::parse(BUILTIN);
        let metric = PatternCatalog::parse(BUILTIN_METRIC).in_millimetres();
        catalog.patterns.extend(metric.patterns);
        catalog
    })
}

/// Built-in patterns whose sizes are millimetres.
const BUILTIN_METRIC: &str = "\
*STANDARD, Horizontal lines 2 mm apart
0, 0,0, 0,2
";

const BUILTIN: &str = "\
*ANGLE, Angle steel
0, 0,0, 0,.275, .2,-.075
90, 0,0, 0,.275, .2,-.075

*ANSI31, ANSI Iron, Brick, Stone masonry
45, 0,0, 0,.125

*ANSI32, ANSI Steel
45, 0,0, 0,.375
45, .176776695,0, 0,.375

*ANSI37, ANSI Lead, Zinc, Magnesium, Sound/Heat/Elec Insulation
45, 0,0, 0,.125
135, 0,0, 0,.125

*LINE, Parallel horizontal lines
0, 0,0, 0,.125

*NET, Horizontal / vertical grid
0, 0,0, 0,.125
90, 0,0, 0,.125

*NET3, Network pattern 0-60-120
0, 0,0, 0,.125
60, 0,0, 0,.125
120, 0,0, 0,.125
";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pat_file_reads_with_comments_dashes_and_blank_lines() {
        let text = "\
;; a comment
*DASHY, Dashed lines ; trailing
0, 0,0, 0,1, 3,-1,0,-1

*TWO, Two lines
45, 0,0, 0,.125
135, 0,0, 0,.125
";
        let catalog = PatternCatalog::parse(text);
        assert_eq!(catalog.names().collect::<Vec<_>>(), ["DASHY", "TWO"]);
        let dashy = catalog.find("dashy").unwrap();
        assert_eq!(dashy.description, "Dashed lines");
        assert_eq!(dashy.lines[0].dashes, [3.0, -1.0, 0.0, -1.0]);
        assert_eq!(catalog.find("TWO").unwrap().lines.len(), 2);
    }

    #[test]
    fn bad_patterns_are_left_out_and_the_rest_read() {
        let text = "\
*BAD, Not numbers
0, 0,0, x,1

*LONGNAME_LONGNAME_LONGNAME_LONGNAME, too long
0, 0,0, 0,1

*SHORT, Too few numbers
0, 0,0, 1

*GOOD, Fine
0, 0,0, 0,1
";
        let catalog = PatternCatalog::parse(text);
        assert_eq!(catalog.names().collect::<Vec<_>>(), ["GOOD"]);
    }

    #[test]
    fn the_built_in_patterns_are_there() {
        let catalog = builtin();
        for name in ["ANSI31", "ansi32", "LINE", "NET"] {
            assert!(catalog.find(name).is_some(), "{name}");
        }
        assert_eq!(catalog.find("ANSI37").unwrap().lines.len(), 2);
    }

    #[test]
    fn a_definition_reads_back_from_its_pat_text() {
        let text = "*DASHY, Dashed lines\n30, 1,2.5, 0.5,1, 3,-1,0\n90, 0,0, 0,0.25\n";
        let def = PatternCatalog::parse(text).patterns.remove(0);
        let again = PatternCatalog::parse(&def.to_pat()).patterns.remove(0);
        assert_eq!(again, def);
        assert!(is_built_in("solid") && is_built_in("_user") && is_built_in("ansi31"));
        assert!(!is_built_in("DASHY"));
    }

    #[test]
    fn standard_is_metric_lines_two_millimetres_apart() {
        let standard = builtin().find("Standard").unwrap();
        assert!(standard.metric);
        assert!(!builtin().find("ANSI31").unwrap().metric);
        assert_eq!(standard.lines.len(), 1);
        assert_eq!(standard.lines[0].angle, 0.0);
        assert_eq!(standard.lines[0].delta, (0.0, 2.0));
    }

    #[test]
    fn a_pattern_is_sized_for_the_kind_of_drawing() {
        let text = "*DASHY, Dashed\n30, 1,2, 0.5,1, 3,-1\n";
        let inch = &PatternCatalog::parse(text).patterns[0];
        assert_eq!(&inch.for_drawing(false), inch);
        let mm = inch.for_drawing(true);
        assert!(mm.metric);
        let l = &mm.lines[0];
        assert_eq!(l.angle, 30.0);
        assert_eq!(l.origin, (25.4, 50.8));
        assert_eq!(l.delta, (12.7, 25.4));
        assert!((l.dashes[0] - 76.2).abs() < 1e-12 && l.dashes[1] == -25.4);
        let back = mm.for_drawing(false);
        assert!(!back.metric);
        assert!((back.lines[0].delta.1 - 1.0).abs() < 1e-12);
        let standard = builtin().find("STANDARD").unwrap();
        assert!((standard.for_drawing(false).lines[0].delta.1 - 2.0 / 25.4).abs() < 1e-12);
    }
}
