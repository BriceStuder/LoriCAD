//! The questions BPARAMETER asks that do not depend on the kind of parameter:
//! its name and label, whether it shows, how many grips, and its value set.
//! Distances are in the block's units and angles are typed in degrees and
//! kept in radians.

use loricad_commands::{Answer, Cancelled, Editor, NumberOptions, Options, Wording};
use loricad_core::block::{DynamicBlock, DynamicValueSet};
use loricad_ui::key;

pub(super) const EPS: f64 = 1e-9;

/// What a parameter's value measures.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Quantity {
    Distance,
    Angle,
}

/// A word that fills a field of a prompt ("distance", "angle"), translated
/// under its own context.
pub(super) fn word(text: &str) -> Wording {
    Wording::in_context("word", text)
}

/// `text`, a `key!` with a `%{field}` for each of `parts`, as a wording.
pub(super) fn worded(text: &str, parts: &[(&str, Wording)]) -> Wording {
    let wording = Wording::new(text, &[]);
    parts
        .iter()
        .fold(wording, |w, (name, part)| w.part(name, part.clone()))
}

impl Quantity {
    fn word(self) -> Wording {
        word(match self {
            Quantity::Distance => "distance",
            Quantity::Angle => "angle",
        })
    }

    /// A number as typed, in the block's unit.
    fn stored(self, typed: f64) -> f64 {
        match self {
            Quantity::Distance => typed,
            Quantity::Angle => typed.to_radians(),
        }
    }
}

/// The first `{prefix}N` (N from 1) that `taken` does not hold, ignoring case.
pub(super) fn free_name(prefix: &str, taken: &[&str]) -> String {
    (1..)
        .map(|n| format!("{prefix}{n}"))
        .find(|name| !taken.iter().any(|t| t.eq_ignore_ascii_case(name)))
        .unwrap_or_default()
}

/// A line where Enter takes `default`. `message` is a `key!` ending in
/// `<%{default}>`, which shows "`<none>`" for an empty default.
pub(super) fn ask_line(
    ed: &Editor,
    message: impl Into<Wording>,
    default: &str,
) -> Result<String, Cancelled> {
    let mut said = message.into();
    if default.is_empty() {
        said = said.part("default", Wording::plain(key!("none")));
    } else {
        said.values.push(("default".to_owned(), default.to_owned()));
    }
    match ed.ask_string(Options::<String>::from_wording(said))? {
        Answer::Value(text) => Ok(text.trim().to_owned()),
        Answer::Enter | Answer::Keyword(_) => Ok(default.to_owned()),
    }
}

/// A name nothing else in `taken` has, asked again until it is one.
pub(super) fn ask_name(
    ed: &Editor,
    message: impl Into<Wording> + Clone,
    default: &str,
    taken: &[&str],
) -> Result<String, Cancelled> {
    loop {
        let name = ask_line(ed, message.clone(), default)?;
        if name.is_empty() || name.contains(char::is_whitespace) {
            ed.say(key!("A name cannot be empty or contain spaces."));
        } else if taken.iter().any(|t| t.eq_ignore_ascii_case(&name)) {
            ed.say(Wording::new(
                key!("The name \"%{name}\" is already used."),
                &[("name", &name)],
            ));
        } else {
            return Ok(name);
        }
    }
}

/// Asks `message` (a `key!` of the caller) with Yes and No as its options.
pub(super) fn ask_yes_no(ed: &Editor, message: &str, default_yes: bool) -> Result<bool, Cancelled> {
    let default = if default_yes { "Yes" } else { "No" };
    let options = Options::<String>::new(message)
        .keyword("Yes", "Y")
        .keyword("No", "N")
        .default(default.to_owned());
    Ok(ed.get_keyword(options)? == "Yes")
}

/// The numbers of a typed list, sorted and without repeats; why not, if any
/// is not a finite number.
pub(super) fn parse_list(text: &str) -> Result<Vec<f64>, Wording> {
    let mut values = Vec::new();
    for part in text.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        match part.parse::<f64>() {
            Ok(v) if v.is_finite() => values.push(v),
            _ => {
                return Err(Wording::new(
                    key!("\"%{part}\" is not a number."),
                    &[("part", part)],
                ))
            }
        }
    }
    values.sort_by(f64::total_cmp);
    values.dedup();
    if values.is_empty() {
        Err(Wording::plain(key!("Enter at least one value.")))
    } else {
        Ok(values)
    }
}

/// The value set a parameter takes, asked as `None`, `List` or `Increment`.
/// A list always holds `default`, the value of the block as drawn.
pub(super) fn ask_value_set(
    ed: &Editor,
    quantity: Quantity,
    default: f64,
) -> Result<DynamicValueSet, Cancelled> {
    let word = quantity.word();
    let question = match quantity {
        Quantity::Distance => key!("Enter distance value set type"),
        Quantity::Angle => key!("Enter angle value set type"),
    };
    let options = Options::<String>::new(question)
        .keyword("None", "N")
        .keyword("List", "L")
        .keyword("Increment", "I")
        .default("None".to_owned());
    match ed.get_keyword(options)?.as_str() {
        "List" => loop {
            let text = ed.get_string(Options::<String>::from_wording(worded(
                key!("Enter list of %{word} values (separated by commas)"),
                &[("word", word.clone())],
            )))?;
            match parse_list(&text) {
                Ok(typed) => {
                    let mut values: Vec<f64> =
                        typed.into_iter().map(|v| quantity.stored(v)).collect();
                    if !values.iter().any(|v| (v - default).abs() <= EPS) {
                        values.push(default);
                        values.sort_by(f64::total_cmp);
                    }
                    return Ok(DynamicValueSet::List(values));
                }
                Err(why) => ed.say(why),
            }
        },
        "Increment" => loop {
            let ask = |text: &str| {
                let said = worded(text, &[("word", word.clone())]);
                ed.get_number(NumberOptions::from_wording(said))
            };
            let min = ask(key!("Enter minimum value of %{word}"))?;
            let max = ask(key!("Enter maximum value of %{word}"))?;
            let step = ask(key!("Enter increment of %{word}"))?;
            if min.is_finite() && max.is_finite() && step.is_finite() && min <= max && step > 0.0 {
                return Ok(DynamicValueSet::Range {
                    min: quantity.stored(min),
                    max: quantity.stored(max),
                    increment: Some(quantity.stored(step)),
                });
            }
            ed.say(key!(
                "The minimum cannot be above the maximum, and the increment must be above zero."
            ));
        },
        _ => Ok(DynamicValueSet::Any),
    }
}

/// How many grips the parameter shows: 0 or 1.
pub(super) fn ask_grips(ed: &Editor) -> Result<u8, Cancelled> {
    loop {
        let n = ed
            .get_number(NumberOptions::new(key!("Enter number of grips [0/1]")).default(1.0))?
            .round();
        if n == 0.0 || n == 1.0 {
            return Ok(n as u8);
        }
        ed.say(key!("Two grips are not available yet; use 0 or 1."));
    }
}

/// What every kind of parameter is asked after its geometry.
pub(super) struct Naming {
    pub name: String,
    pub label: String,
    pub description: String,
    pub show: bool,
}

/// The name (default `{prefix}N`), label, description and visibility.
pub(super) fn ask_naming(
    ed: &Editor,
    schema: &DynamicBlock,
    prefix: &str,
    label_word: &str,
) -> Result<Naming, Cancelled> {
    let names: Vec<&str> = schema.parameters.iter().map(|p| p.name.as_str()).collect();
    let name = ask_name(
        ed,
        Wording::plain(key!("Enter parameter name <%{default}>")),
        &free_name(prefix, &names),
        &names,
    )?;
    let said = worded(
        key!("Enter label of %{word} <%{default}>"),
        &[("word", Wording::in_context("label word", label_word))],
    );
    let label = ask_line(ed, said, &name)?;
    let description = ask_line(
        ed,
        Wording::plain(key!("Enter parameter description <%{default}>")),
        "",
    )?;
    let show = ask_yes_no(
        ed,
        key!("Show the parameter in the Properties palette?"),
        true,
    )?;
    Ok(Naming {
        name,
        label,
        description,
        show,
    })
}
