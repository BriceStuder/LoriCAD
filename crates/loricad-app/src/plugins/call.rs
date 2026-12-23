//! A plugin's command while it runs: the command thread the app starts when
//! the user types the name. It hands the plugin's call over, then does what
//! the plugin asks, one step at a time: ask the user for a point, say
//! something, collect entities. What the plugin adds is kept back and put in
//! the drawing as **one undo step** when the plugin says it is done, so
//! cancelling (Esc) or a failing plugin leaves the drawing as it was.

use std::sync::mpsc::RecvTimeoutError;
use std::sync::Arc;
use std::time::Duration;

use loricad_api::ids::WireId;
use loricad_api::plugin_data_ops::kinds_of;
use loricad_api::plugin_ops::{FormArgs, PromptArgs, PromptKind};
use loricad_api::{ApiError, ErrorCode};
use loricad_commands::{Answer, Cancelled, Editor, Options, Picked};
use loricad_core::Point;
use loricad_ui::key;
use serde_json::{json, Value};

use super::call_edits::{commit, Into, Pending};
use super::form;
use super::hub::Registered;
use super::port::{PickedObject, Port, Step, What};

/// How often a command waiting on its plugin looks to see it was cancelled.
const LOOK: Duration = Duration::from_millis(250);

/// The uid of the drawing a command was started in, in its context.
pub struct Drawing(pub u64);

/// Ends the call when the command thread does, however it ends.
pub(super) struct Ending<'a>(pub(super) &'a Port, pub(super) u64);

impl Drop for Ending<'_> {
    fn drop(&mut self) {
        self.0.end(self.1);
    }
}

/// Run `command` of a plugin as the active command, on the object `picked` if
/// it was started on one.
pub fn run(
    ed: &mut Editor,
    command: Registered,
    picked: Option<PickedObject>,
) -> Result<(), Cancelled> {
    let port = Arc::clone(&command.port);
    let drawing = ed.context().get::<Drawing>().map_or(0, |d| d.0);
    let Some((call_id, steps)) = port.begin(drawing, &command.name, picked) else {
        ed.say("The plugin is not running.");
        return Ok(());
    };
    let _ending = Ending(&port, call_id);
    let mut pending = Pending::new(&command.port);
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
        What::Finish(Some(error)) => {
            ed.say(format!("{label}: {error}"));
            let _ = reply.send(Ok(json!({ "added": 0 })));
            Flow::Done(Ok(()))
        }
        What::Finish(None) => {
            let count = pending.added();
            let held = std::mem::take(pending);
            let done = commit(ed, Into::Step(label), &command.port.id, held);
            if let Some(error) = done
                .as_ref()
                .err()
                .filter(|e| e.code != ErrorCode::Cancelled)
            {
                ed.say(format!("{label}: {}", error.message));
            }
            let _ = reply.send(done.map(|ids| json!({ "added": count, "ids": ids })));
            Flow::Done(Ok(()))
        }
        other => {
            let _ = reply.send(hold(ed, pending, &command.port.id, other));
            Flow::Go
        }
    }
}

/// Answer what a command and a review alike may ask: reading and holding
/// changes, and saying something.
pub(super) fn hold(
    ed: &Editor,
    pending: &mut Pending,
    owner: &str,
    what: What,
) -> Result<Value, ApiError> {
    match what {
        What::Add(list) => {
            pending.add(ed, list)?;
            Ok(json!({ "pending": pending.added() }))
        }
        What::Edit(ops) => {
            pending.edit(ed, ops)?;
            Ok(json!({ "pending": pending.added() }))
        }
        What::ExtGet(target) => pending.ext_get(ed, owner, target),
        What::ExtSet(target, change) => {
            pending.ext_set(ed, owner, target, change)?;
            Ok(json!({}))
        }
        What::Find(wanted) => pending.find(ed, owner, wanted),
        What::DrawingGet => pending.drawing_get(ed, owner),
        What::DrawingSet(value) => {
            pending.drawing_set(value)?;
            Ok(json!({}))
        }
        What::Say(text) => {
            ed.say(text);
            Ok(json!({}))
        }
        What::ReviewPage(_) | What::Refuse(_) => Err(ApiError::new(
            ErrorCode::InvalidArguments,
            "That is for reviewing an edit; this is a command.",
        )),
        What::Prompt(_) | What::Form(_) | What::Finish(_) => Err(ApiError::new(
            ErrorCode::InvalidArguments,
            "A review cannot ask the user anything: the user is waiting for it.",
        )),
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
        PromptKind::Object => object(ed, args),
    }
}

/// Ask for an object of one of the prompt's kinds (any, when it names none),
/// asking again after a pick of another kind. Enter answers `entity_id: null`.
fn object(ed: &Editor, args: &PromptArgs) -> Result<Value, Cancelled> {
    // The kinds were checked when the request arrived.
    let kinds = kinds_of(&args.kinds).unwrap_or_default();
    loop {
        let mut options = Options::<Picked>::new(&args.message);
        for word in &args.keywords {
            options = options.keyword(word.clone(), word.clone());
        }
        let picked = match ed.ask_object(options)? {
            Answer::Value(picked) => picked,
            Answer::Keyword(word) => return Ok(json!({ "keyword": word })),
            Answer::Enter => return Ok(json!({ "entity_id": null })),
        };
        let id = picked.id;
        let kind = ed.read(move |doc| doc.object(id).map(|o| o.entity.kind()))?;
        match kind {
            Some(kind) if kinds.is_empty() || kinds.contains(&kind) => {
                return Ok(json!({
                    "entity_id": WireId(id.0),
                    "point": { "x": picked.at.x, "y": picked.at.y },
                    "kind": kind.wire_name(),
                }));
            }
            _ => ed.say(key!("That kind of object cannot be selected here.")),
        }
    }
}
