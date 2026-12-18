//! -FIELD's questions after the target: the field type and its format.
//! They are made from `field_kinds::KINDS`, the list the Field dialog shows,
//! so a field added there is offered here too.

use loricad_commands::{Answer, Cancelled, Editor, Keyword, Options, Wording};
use loricad_core::block::field_kinds::{formats, kind, DEFAULT_DATE, KINDS, OBJECT};
use loricad_core::block::{DataField, FieldContext, ObjectProperty};
use loricad_ui::key;

use crate::field_cmd::field_context;

/// The options of the field type question: every field of [`KINDS`].
pub(crate) fn kind_keywords() -> Vec<Keyword> {
    KINDS.iter().map(|k| Keyword::new(k.name, k.key)).collect()
}

/// The options of a text field's format question: no case, or one of the
/// dialog's.
pub(crate) fn case_keywords() -> Vec<Keyword> {
    let cases = formats(key!("Filename"), &FieldContext::default());
    std::iter::once(Keyword::new("None", "N"))
        .chain(
            cases
                .iter()
                .skip(1)
                .map(|c| Keyword::new(c.label.clone(), &c.label[..1])),
        )
        .collect()
}

/// The shortest answer that tells the property from the others.
fn key(property: ObjectProperty) -> &'static str {
    match property {
        ObjectProperty::Length => "Le",
        ObjectProperty::Layer => "La",
        other => &other.name()[..1],
    }
}

/// The field to put in, asked for: any field of [`KINDS`], the list the Field
/// dialog shows, then its format.
pub(crate) fn ask_field(ed: &mut Editor) -> Result<DataField, Cancelled> {
    let mut options = Options::<String>::new(key!("Field type")).default(OBJECT.to_owned());
    options.keywords = kind_keywords();
    let name = ed.get_keyword(options)?;
    if name == OBJECT {
        return ask_object_field(ed);
    }
    let format = if kind(&name).is_some_and(|k| k.is_time()) {
        ask_date_format(ed, &name)?
    } else {
        ask_case(ed, &name)?
    };
    DataField::of_kind(&name, &format).ok_or(Cancelled)
}

/// A date pattern: the dialog's, listed with today's date in each, or any
/// other typed.
fn ask_date_format(ed: &mut Editor, name: &str) -> Result<String, Cancelled> {
    let context = field_context(ed);
    for choice in formats(name, &context).iter().skip(1) {
        ed.say(Wording::new(
            key!("%{pattern}  =  %{date}"),
            &[("pattern", &choice.code), ("date", &choice.label)],
        ));
    }
    let options = Options::<String>::worded(
        key!("Enter date format <%{default}>"),
        &[("default", DEFAULT_DATE)],
    );
    Ok(match ed.ask_string(options)? {
        Answer::Value(typed) if !typed.trim().is_empty() => typed.trim().to_owned(),
        _ => DEFAULT_DATE.to_owned(),
    })
}

/// The case a text field is shown in: `""` for none.
fn ask_case(ed: &mut Editor, name: &str) -> Result<String, Cancelled> {
    let cases = formats(name, &FieldContext::default());
    let mut options = Options::<String>::new(key!("Format")).default("None".to_owned());
    options.keywords = case_keywords();
    let chosen = ed.get_keyword(options)?;
    Ok(cases
        .iter()
        .skip(1)
        .find(|c| c.label == chosen)
        .map(|c| c.code.clone())
        .unwrap_or_default())
}

/// An object picked and one of its properties.
fn ask_object_field(ed: &mut Editor) -> Result<DataField, Cancelled> {
    loop {
        let Answer::Value(picked) = ed.ask_object(Options::new(key!("Select object")))? else {
            return Err(Cancelled);
        };
        let id = picked.id;
        let Some(properties) = ed.read(move |doc| doc.get(id).map(ObjectProperty::of))? else {
            continue;
        };
        let Some(first) = properties.first().copied() else {
            continue;
        };
        let mut options = Options::<String>::new(key!("Property")).default(first.name().to_owned());
        for p in &properties {
            options = options.keyword(p.name(), key(*p));
        }
        let chosen = ed.get_keyword(options)?;
        let property = ObjectProperty::from_name(&chosen).unwrap_or(first);
        return Ok(DataField::object_property(id, property));
    }
}
