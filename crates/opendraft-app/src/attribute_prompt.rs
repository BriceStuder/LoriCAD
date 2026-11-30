//! Asking for the values of a block's attributes when it is inserted, once
//! it is placed. `ATTREQ` off, a constant or a preset attribute uses the
//! default without asking. With `ATTDIA` on, the values are typed in a dialog
//! (Cancel keeps the defaults; a verify attribute is seen there, not asked
//! again; each row can take a data field from the Field dialog); otherwise
//! they are asked at the command line in the order the definitions are in,
//! and a verify attribute is confirmed.

use std::sync::Arc;

use opendraft_commands::{Answer, Cancelled, Editor, Options, ValuesButton};
use opendraft_core::block::values_draft::ValuesDraft;
use opendraft_core::block::{AttributeReference, FieldText};
use opendraft_core::BlockDef;

use crate::defaults::EditorDefaults;
use opendraft_ui::key;

/// The references for a new insert of `block`, placed at `scale` and
/// `rotation` (which the dialog's preview shows).
pub(crate) fn ask_values(
    ed: &mut Editor,
    block: &Arc<BlockDef>,
    scale: (f64, f64),
    rotation: f64,
) -> Result<Vec<AttributeReference>, Cancelled> {
    let memory = ed.defaults().attribute.get();
    let asks = memory.prompt_on_insert;
    if asks && memory.dialog_on_insert {
        let draft = ValuesDraft::new(block.clone(), scale, rotation);
        if draft.asks_anything() {
            return in_dialog(ed, draft);
        }
    }
    let mut out = Vec::new();
    for (_, d) in block
        .attribute_definitions()
        .filter(|(_, d)| !d.flags.constant())
    {
        let mut value = d.default_value.clone();
        if asks && !d.flags.preset() {
            loop {
                value = ask_value(ed, d, &value)?;
                if !d.flags.verify() || confirmed(ed, &value)? {
                    break;
                }
            }
        }
        out.push(d.reference(value));
    }
    Ok(out)
}

/// The values typed in the dialog: OK takes them, Cancel the defaults. A
/// row's field button opens the Field dialog and comes back to the form
/// with the field as that row's value (cancelling it changes nothing).
fn in_dialog(
    ed: &mut Editor,
    mut draft: ValuesDraft,
) -> Result<Vec<AttributeReference>, Cancelled> {
    loop {
        let (mut back, button) = ed.ask_attribute_values(draft)?;
        match button {
            ValuesButton::Ok => return Ok(back.references()),
            ValuesButton::Cancel => return Ok(back.defaults()),
            ValuesButton::Field(row) => {
                if let Ok(field) = crate::field_dialog_cmd::choose_field(ed) {
                    let context = crate::field_cmd::field_context(ed);
                    let field = ed.read(move |doc| field.evaluated(doc, &context))?;
                    back.set_field(row, field);
                }
                back.resume_at = Some(row);
                draft = back;
            }
        }
    }
}

fn ask_value(
    ed: &Editor,
    d: &opendraft_core::block::AttributeDefinition,
    current: &FieldText,
) -> Result<FieldText, Cancelled> {
    let name = if d.prompt.is_empty() {
        &d.tag
    } else {
        &d.prompt
    };
    let shown = current.display();
    let options = if shown.is_empty() {
        Options::<String>::worded(key!("Enter attribute value %{name}"), &[("name", name)])
    } else {
        Options::<String>::worded(
            key!("Enter attribute value %{name} <%{value}>"),
            &[("name", name), ("value", &shown)],
        )
    };
    Ok(match ed.ask_string(options)? {
        Answer::Value(text) => FieldText::Literal(text),
        Answer::Enter | Answer::Keyword(_) => current.clone(),
    })
}

fn confirmed(ed: &Editor, value: &FieldText) -> Result<bool, Cancelled> {
    let question = Options::<String>::worded(
        key!("Verify attribute value \"%{value}\": is it correct?"),
        &[("value", &value.display())],
    )
    .keyword("Yes", "Y")
    .keyword("No", "N")
    .default("Yes".to_owned());
    Ok(ed.get_keyword(question)? == "Yes")
}
