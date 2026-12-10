//! A plugin's command while it runs: the command thread the app starts when
//! the user types the name. It hands the plugin's call over, then does what
//! the plugin asks, one step at a time: ask the user for a point, say
//! something, collect entities. What the plugin adds is kept back and put in
//! the drawing as **one undo step** when the plugin says it is done, so
//! cancelling (Esc) or a failing plugin leaves the drawing as it was.

use std::collections::HashMap;
use std::sync::mpsc::RecvTimeoutError;
use std::sync::Arc;
use std::time::Duration;

use loricad_api::convert::{attributes_from, entity_from_new};
use loricad_api::ids::WireId;
use loricad_api::plugin_ops::{FormArgs, PromptArgs, PromptKind, ENTITIES_MAX, EXT_SETS_MAX};
use loricad_api::write::{NewEntity, NewGeometry};
use loricad_api::{ApiError, ErrorCode};
use loricad_commands::{Cancelled, Editor, Options, SetExt};
use loricad_core::{EntityId, Point, EXT_VALUE_MAX};
use serde_json::{json, Value};

use super::form;
use super::hub::Registered;
use super::port::{Port, Step, What};

/// How often a command waiting on its plugin looks to see it was cancelled.
const LOOK: Duration = Duration::from_millis(250);

/// Ends the call when the command thread does, however it ends.
struct Ending<'a>(&'a Port, u64);

impl Drop for Ending<'_> {
    fn drop(&mut self) {
        self.0.end(self.1);
    }
}

/// Run `command` of a plugin as the active command.
pub fn run(ed: &mut Editor, command: Registered) -> Result<(), Cancelled> {
    let port = Arc::clone(&command.port);
    let Some((call_id, steps)) = port.begin(&command.name) else {
        ed.say("The plugin is not running.");
        return Ok(());
    };
    let _ending = Ending(&port, call_id);
    let mut pending = Pending::default();
    loop {
        match steps.recv_timeout(LOOK) {
            Ok(step) => {
                if let Flow::Done(end) = serve(ed, step, &mut pending, &command) {
                    return end;
                }
            }
            // A call that cannot reach the drawing any more is cancelled.
            Err(RecvTimeoutError::Timeout) => ed.read(|_| ())?,
            Err(RecvTimeoutError::Disconnected) => {
                ed.say("The plugin stopped.");
                return Ok(());
            }
        }
    }
}

/// What the plugin has asked for so far: put in the drawing together when it
/// says it is done.
#[derive(Default)]
struct Pending {
    added: Vec<NewEntity>,
    /// Extension data to keep (`Some`) or forget (`None`), in the order asked.
    sets: Vec<(EntityId, Option<String>)>,
}

enum Flow {
    Go,
    Done(Result<(), Cancelled>),
}

fn cancelled() -> ApiError {
    ApiError::new(ErrorCode::Cancelled, "The user cancelled the command.")
}

fn serve(ed: &mut Editor, step: Step, pending: &mut Pending, command: &Registered) -> Flow {
    let Step { what, reply } = step;
    let label = command.label;
    match what {
        What::Prompt(args) => match prompt(ed, &args) {
            Ok(value) => {
                let _ = reply.send(Ok(value));
                Flow::Go
            }
            Err(Cancelled) => {
                let _ = reply.send(Err(cancelled()));
                Flow::Done(Err(Cancelled))
            }
        },
        What::Add(list) => {
            let result = collect(ed, &mut pending.added, list);
            let count = pending.added.len();
            let _ = reply.send(result.map(|()| json!({ "pending": count })));
            Flow::Go
        }
        What::ExtGet(id) => {
            let _ = reply.send(ext_get(ed, pending, &command.port.id, id));
            Flow::Go
        }
        What::ExtSet(id, value) => {
            let _ = reply.send(ext_set(ed, pending, id, value).map(|()| json!({})));
            Flow::Go
        }
        What::Form(args) => match form(ed, &command.port, args) {
            Ok(value) => {
                let _ = reply.send(Ok(value));
                Flow::Go
            }
            Err(Cancelled) => {
                let _ = reply.send(Err(cancelled()));
                Flow::Done(Err(Cancelled))
            }
        },
        What::Say(text) => {
            ed.say(text);
            let _ = reply.send(Ok(json!({})));
            Flow::Go
        }
        What::Finish(Some(error)) => {
            ed.say(format!("{label}: {error}"));
            let _ = reply.send(Ok(json!({ "added": 0 })));
            Flow::Done(Ok(()))
        }
        What::Finish(None) => {
            let count = pending.added.len();
            let done = commit(ed, label, &command.port.id, std::mem::take(pending));
            let _ = reply.send(done.map(|()| json!({ "added": count })));
            Flow::Done(Ok(()))
        }
    }
}

/// Show the plugin's form and wait for the answer. Cancelling the command takes
/// the form down.
fn form(ed: &Editor, port: &Port, args: FormArgs) -> Result<Value, Cancelled> {
    let buttons = args.buttons.clone();
    let answer = port.form.open(args);
    loop {
        match answer.recv_timeout(LOOK) {
            Ok(answer) => return Ok(form::result(&buttons, &answer)),
            Err(RecvTimeoutError::Timeout) => {
                if ed.read(|_| ()).is_err() {
                    port.form.close();
                    return Err(Cancelled);
                }
            }
            Err(RecvTimeoutError::Disconnected) => {
                port.form.close();
                return Err(Cancelled);
            }
        }
    }
}

/// Check what the plugin wants added now, so a mistake is the plugin's to
/// hear about at once, and keep it for the end.
fn collect(ed: &Editor, added: &mut Vec<NewEntity>, list: Vec<NewEntity>) -> Result<(), ApiError> {
    if added.len() + list.len() > ENTITIES_MAX {
        return Err(ApiError::new(
            ErrorCode::PayloadTooLarge,
            format!("A command may add at most {ENTITIES_MAX} entities."),
        ));
    }
    let check = list.clone();
    ed.read(move |doc| {
        check.iter().try_for_each(|e| {
            if matches!(e.geometry, NewGeometry::Hatch { .. }) {
                return Err(ApiError::new(
                    ErrorCode::InvalidArguments,
                    "A plugin cannot add hatches yet.",
                ));
            }
            entity_from_new(doc, &e.geometry)?;
            if let Some(input) = &e.attributes {
                attributes_from(doc, doc.new_object_attributes(), input)?;
            }
            Ok(())
        })
    })
    .map_err(|Cancelled| cancelled())??;
    added.extend(list);
    Ok(())
}

/// What the plugin keeps on `id`: the last thing it asked to keep in this
/// command, else what the drawing has. `null` when there is none.
fn ext_get(ed: &Editor, pending: &Pending, owner: &str, id: WireId) -> Result<Value, ApiError> {
    let id = EntityId(id.0);
    let text = match pending.sets.iter().rev().find(|(i, _)| *i == id) {
        Some((_, value)) => value.clone(),
        None => {
            let owner = owner.to_owned();
            ed.read(move |doc| doc.ext_get(id, &owner).map(str::to_owned))
                .map_err(|Cancelled| cancelled())?
        }
    };
    let value = text
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .unwrap_or(Value::Null);
    Ok(json!({ "value": value }))
}

/// Check a change to what the plugin keeps on an object, and hold it for the
/// end of the command.
fn ext_set(
    ed: &Editor,
    pending: &mut Pending,
    id: WireId,
    value: Option<Value>,
) -> Result<(), ApiError> {
    let id = EntityId(id.0);
    if pending.sets.len() >= EXT_SETS_MAX {
        return Err(ApiError::new(
            ErrorCode::PayloadTooLarge,
            format!("A command may change the data of at most {EXT_SETS_MAX} objects."),
        ));
    }
    let text = match value {
        None | Some(Value::Null) => None,
        Some(value) => {
            let text = value.to_string();
            if text.len() > EXT_VALUE_MAX {
                return Err(ApiError::new(
                    ErrorCode::PayloadTooLarge,
                    format!("What a plugin keeps on an object is at most {EXT_VALUE_MAX} bytes."),
                ));
            }
            Some(text)
        }
    };
    let there = ed
        .read(move |doc| doc.contains(id))
        .map_err(|Cancelled| cancelled())?;
    if !there {
        return Err(ApiError::new(
            ErrorCode::InvalidArguments,
            "There is no object with that id in this drawing.",
        ));
    }
    pending.sets.push((id, text));
    Ok(())
}

fn commit(ed: &Editor, label: &'static str, owner: &str, pending: Pending) -> Result<(), ApiError> {
    let Pending { added: list, sets } = pending;
    if list.is_empty() && sets.is_empty() {
        return Ok(());
    }
    let owner = owner.to_owned();
    ed.transaction(label, move |tx| {
        let known = HashMap::new();
        for entity in &list {
            crate::automation::add_new_entity(tx, entity, &known).map_err(|_| Cancelled)?;
        }
        for (id, value) in sets {
            tx.perform(SetExt::new(id, &owner, value));
        }
        Ok(())
    })
    .map_err(|Cancelled| {
        ApiError::new(
            ErrorCode::OperationFailed,
            "The entities could not be added; nothing was changed.",
        )
    })
}

fn point_of(value: &Value) -> Option<Point> {
    Some(Point::new(
        value.get("x")?.as_f64()?,
        value.get("y")?.as_f64()?,
    ))
}

/// Ask the user what the plugin wants to know.
fn prompt(ed: &Editor, args: &PromptArgs) -> Result<Value, Cancelled> {
    let base = args.base.map(|p| Point::new(p.x, p.y));
    let number = args.default.as_ref().and_then(Value::as_f64);
    let text = args.default.as_ref().and_then(Value::as_str);
    match args.kind {
        PromptKind::Point => {
            let mut options = Options::<Point>::new(&args.message);
            options.base = base;
            options.default = args.default.as_ref().and_then(point_of);
            let p = ed.get_point(options)?;
            Ok(json!({ "point": { "x": p.x, "y": p.y } }))
        }
        PromptKind::Distance | PromptKind::Angle | PromptKind::Number => {
            let mut options = Options::<f64>::new(&args.message);
            options.base = base;
            options.default = number;
            let value = match args.kind {
                PromptKind::Distance => ed.get_distance(options)?,
                PromptKind::Angle => ed.get_angle(options)?,
                _ => ed.get_number(options)?,
            };
            Ok(json!({ "value": value }))
        }
        PromptKind::String => {
            let mut options = Options::<String>::new(&args.message);
            options.default = text.map(str::to_owned);
            Ok(json!({ "value": ed.get_string(options)? }))
        }
        PromptKind::Keyword => {
            let mut options = Options::<String>::new(&args.message);
            for word in &args.keywords {
                options = options.keyword(word.clone(), word.clone());
            }
            options.default = text.map(str::to_owned);
            Ok(json!({ "keyword": ed.get_keyword(options)? }))
        }
    }
}
