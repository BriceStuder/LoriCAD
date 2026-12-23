//! The kinds of object a plugin makes, one `[[object]]` record each, so that
//! the app can name them and show their data without asking the plugin:
//!
//! ```toml
//! [[object]]
//! type = "valve"                    # what `set_data(..., type=)` says
//! name = "Valve"                    # shown for it in the Properties panel
//! carriers = ["block_reference"]    # optional: the kinds of object it may be on
//! data_version = 2                  # optional, 1 when left out
//! double_click = "VALVEEDIT"        # optional: the plugin's command a double-click runs
//!
//! [[object.field]]                  # a row of the Properties panel
//! key = "size"                      # a key of the data, which is a JSON object
//! label = "Size"
//! kind = "choice"                   # "text", "number", "choice" or "checkbox"
//! choices = ["DN25", "DN50"]        # number: optional `min` and `max`;
//!                                   # text: optional `max_length`
//! ```
//!
//! The app reads the type and the declared keys of an object's data and
//! nothing else of it.

use loricad_api::plugin_ops::LABEL_MAX;
use loricad_commands::Wording;
use loricad_core::{is_ext_type, EntityKind};
use loricad_ui::key;
use serde::Deserialize;
use serde_json::Value;

use super::manifest::ManifestError;

/// Most types one plugin may declare, most fields one may have and most
/// choices of a field.
pub const OBJECTS_MAX: usize = 64;
pub const FIELDS_MAX: usize = 64;
pub const CHOICES_MAX: usize = 256;
/// Longest text a field takes, and the longest when it does not say.
pub const TEXT_MAX: usize = 4_096;
const TEXT_DEFAULT: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldKind {
    Text,
    Number,
    Choice,
    Checkbox,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FieldDecl {
    pub key: String,
    pub label: String,
    pub kind: FieldKind,
    #[serde(default)]
    pub choices: Vec<String>,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    #[serde(default)]
    pub max_length: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObjectDecl {
    #[serde(rename = "type")]
    pub object_type: String,
    pub name: String,
    #[serde(default)]
    pub carriers: Vec<String>,
    #[serde(default = "first")]
    pub data_version: u32,
    /// The plugin's command that a double-click on such an object runs.
    #[serde(default)]
    pub double_click: Option<String>,
    #[serde(default)]
    pub field: Vec<FieldDecl>,
}

fn wrong(why: impl Into<String>) -> Result<(), ManifestError> {
    Err(ManifestError(why.into()))
}

fn first() -> u32 {
    1
}

impl FieldDecl {
    fn check(&self) -> Result<(), ManifestError> {
        let key = &self.key;
        if !is_ext_type(key) {
            return wrong(format!(
                "the field key \"{key}\" must be letters, digits, _ or -"
            ));
        }
        if !label_ok(&self.label) {
            return wrong(format!("the label of {key} is 1 to {LABEL_MAX} characters"));
        }
        let choices = &self.choices;
        match self.kind {
            FieldKind::Choice => {
                let one = |c: &String| !c.is_empty() && c.chars().count() <= TEXT_DEFAULT;
                let twice = (1..choices.len()).any(|i| choices[..i].contains(&choices[i]));
                let count = (1..=CHOICES_MAX).contains(&choices.len());
                if !count || twice || !choices.iter().all(one) {
                    return wrong(format!(
                        "{key} needs 1 to {CHOICES_MAX} different choices of 1 to {TEXT_DEFAULT} characters"
                    ));
                }
            }
            _ if !choices.is_empty() => return wrong(format!("{key} is not a choice")),
            _ => {}
        }
        let ends = [self.min, self.max];
        if self.kind != FieldKind::Number && ends.iter().any(Option::is_some) {
            return wrong(format!("{key} is not a number, so it has no min or max"));
        }
        let backwards = matches!(ends, [Some(a), Some(b)] if a > b);
        if backwards || ends.iter().flatten().any(|v| !v.is_finite()) {
            return wrong(format!("the min and max of {key} are not a range"));
        }
        match self.max_length {
            Some(_) if self.kind != FieldKind::Text => {
                wrong(format!("{key} is not a text, so it has no max_length"))
            }
            Some(n) if !(1..=TEXT_MAX).contains(&n) => {
                wrong(format!("the max_length of {key} is 1 to {TEXT_MAX}"))
            }
            _ => Ok(()),
        }
    }

    /// Whether `value` is of this field's kind, so that it can be edited here.
    pub fn takes(&self, value: &Value) -> bool {
        match self.kind {
            FieldKind::Text | FieldKind::Choice => value.is_string(),
            FieldKind::Number => value.is_number(),
            FieldKind::Checkbox => value.is_boolean(),
        }
    }

    /// The value `typed` stands for (`"true"` for a ticked box), or why it
    /// cannot be one.
    pub fn read(&self, typed: &str) -> Result<Value, Wording> {
        let refuse = |text: &str, arg: Option<(&str, String)>| {
            let mut args = vec![("label", self.label.as_str())];
            args.extend(arg.iter().map(|(name, value)| (*name, value.as_str())));
            Err(Wording::new(text, &args))
        };
        match self.kind {
            FieldKind::Text => {
                let most = self.max_length.unwrap_or(TEXT_DEFAULT);
                if typed.chars().count() > most {
                    let text = key!("%{label} is at most %{count} characters.");
                    return refuse(text, Some(("count", most.to_string())));
                }
                Ok(Value::from(typed))
            }
            FieldKind::Choice if self.choices.iter().any(|c| c == typed) => Ok(Value::from(typed)),
            FieldKind::Choice => refuse(key!("%{label} is not one of the choices."), None),
            FieldKind::Checkbox => Ok(Value::from(typed == "true")),
            FieldKind::Number => {
                let typed = typed.trim();
                let Some(number) = typed.parse::<f64>().ok().filter(|n| n.is_finite()) else {
                    return refuse(key!("%{label} must be a number."), None);
                };
                if let Some(min) = self.min.filter(|min| number < *min) {
                    let text = key!("%{label} must be %{min} or more.");
                    return refuse(text, Some(("min", min.to_string())));
                }
                if let Some(max) = self.max.filter(|max| number > *max) {
                    let text = key!("%{label} must be %{max} or less.");
                    return refuse(text, Some(("max", max.to_string())));
                }
                // A whole number stays one in the plugin's data.
                Ok(match typed.parse::<i64>() {
                    Ok(whole) => Value::from(whole),
                    Err(_) => Value::from(number),
                })
            }
        }
    }
}

impl ObjectDecl {
    fn check(&self) -> Result<(), ManifestError> {
        if !is_ext_type(&self.object_type) {
            return wrong("the type must be letters, digits, _ or -");
        }
        if !label_ok(&self.name) {
            return wrong(format!("the name is 1 to {LABEL_MAX} characters"));
        }
        if let Some(kind) = (self.carriers.iter()).find(|k| EntityKind::from_wire(k).is_none()) {
            return wrong(format!("\"{kind}\" is not a kind of object"));
        }
        if self.data_version == 0 {
            return wrong("the data_version is 1 or more");
        }
        if let Some(name) = (self.double_click.iter()).find(|n| super::hub::clean_name(n).is_err())
        {
            return wrong(format!("\"{name}\" is not a command name"));
        }
        let fields = &self.field;
        if fields.len() > FIELDS_MAX {
            return wrong(format!("it may have at most {FIELDS_MAX} fields"));
        }
        for (i, field) in fields.iter().enumerate() {
            field.check()?;
            if fields[..i].iter().any(|f| f.key == field.key) {
                return wrong(format!("the field {} is there twice", field.key));
            }
        }
        Ok(())
    }

    /// Whether it may be on an object of `kind`.
    pub fn may_be_on(&self, kind: EntityKind) -> bool {
        let mut carriers = self.carriers.iter();
        self.carriers.is_empty() || carriers.any(|k| EntityKind::from_wire(k) == Some(kind))
    }
}

fn label_ok(label: &str) -> bool {
    !label.trim().is_empty() && label.chars().count() <= LABEL_MAX
}

pub fn check(objects: &[ObjectDecl]) -> Result<(), ManifestError> {
    if objects.len() > OBJECTS_MAX {
        return Err(ManifestError(format!(
            "A plugin may declare at most {OBJECTS_MAX} types of object"
        )));
    }
    for (i, object) in objects.iter().enumerate() {
        let name = &object.object_type;
        let checked = match objects[..i].iter().any(|o| o.object_type == *name) {
            true => wrong("it is there twice"),
            false => object.check(),
        };
        checked.map_err(|why| ManifestError(format!("The object \"{name}\": {}", why.0)))?;
    }
    Ok(())
}

/// The declaration of `object_type` among a plugin's `objects`.
pub fn declared<'a>(
    objects: &'a [ObjectDecl],
    object_type: Option<&str>,
) -> Option<&'a ObjectDecl> {
    let name = object_type?;
    objects.iter().find(|o| o.object_type == name)
}

/// The version of the data a plugin with these `objects` writes for a type.
pub fn version_of(objects: &[ObjectDecl], object_type: Option<&str>) -> u32 {
    declared(objects, object_type).map_or(1, |o| o.data_version)
}

#[cfg(test)]
mod tests {
    use super::super::Manifest;
    use super::*;

    const VALVE: &str = r#"
id = "pid"
name = "P"
version = "1"
api = 1
entry = "main.py"

[[object]]
type = "valve"
name = "Valve"
carriers = ["block_reference"]
data_version = 2

[[object.field]]
key = "size"
label = "Size"
kind = "choice"
choices = ["DN25", "DN50"]

[[object.field]]
key = "length"
label = "Length"
kind = "number"
min = 0
max = 10.5
"#;

    #[test]
    fn a_declaration_reads_and_knows_its_carriers_and_version() {
        let manifest = Manifest::parse(VALVE).unwrap();
        let objects = &manifest.object;
        let valve = declared(objects, Some("valve")).unwrap();
        assert!(valve.may_be_on(EntityKind::Insert) && !valve.may_be_on(EntityKind::Line));
        assert_eq!(version_of(objects, Some("valve")), 2);
        assert_eq!(version_of(objects, Some("pump")), 1);
        assert_eq!(version_of(objects, None), 1);
    }

    #[test]
    fn a_typed_value_is_checked_against_the_field() {
        let manifest = Manifest::parse(VALVE).unwrap();
        let [size, length] = &manifest.object[0].field[..] else {
            panic!("two fields")
        };
        assert_eq!(size.read("DN50").unwrap(), Value::from("DN50"));
        assert!(size.read("DN60").is_err());
        assert_eq!(length.read(" 4 ").unwrap(), Value::from(4));
        assert_eq!(length.read("4.5").unwrap(), Value::from(4.5));
        for bad in ["", "x", "-1", "11", "inf", "NaN"] {
            assert!(length.read(bad).is_err(), "{bad}");
        }
        assert!(!length.takes(&Value::from("4")));
    }

    #[test]
    fn declarations_that_make_no_sense_are_refused() {
        let choices = "choices = [\"DN25\", \"DN50\"]";
        for (good, bad) in [
            ("type = \"valve\"", "type = \"my valve\""),
            ("name = \"Valve\"", "name = \"\""),
            ("[\"block_reference\"]", "[\"blob\"]"),
            ("data_version = 2", "data_version = 0"),
            (choices, "choices = []"),
            (choices, "choices = [\"A\", \"A\"]"),
            ("key = \"length\"", "key = \"size\""),
            ("min = 0", "min = 11"),
            ("min = 0", "choices = [\"A\"]"),
            ("min = 0", "max_length = 4"),
            ("min = 0", "colour = \"red\""),
        ] {
            assert!(VALVE.contains(good), "{good}");
            let text = VALVE.replacen(good, bad, 1);
            assert!(Manifest::parse(&text).is_err(), "{bad}");
        }
        let twice = format!("{VALVE}\n[[object]]\ntype = \"valve\"\nname = \"V\"\n");
        let why = Manifest::parse(&twice).unwrap_err();
        assert!(why.0.contains("twice"), "{why}");
    }
}
