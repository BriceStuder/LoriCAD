//! The meeting place of one running plugin and the command threads that run
//! its commands. The plugin's connection thread waits here for the user to
//! run one of its commands; while the command runs, each thing the plugin
//! asks (a point, an entity to add) is handed to the command's thread as a
//! [`Step`], and the answer comes back the same way. Nothing here touches the
//! drawing or the UI: those are the command thread's, through its `Editor`.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::Duration;

use loricad_api::plugin_ops::{PromptArgs, EVENTS_QUEUE_MAX};
use loricad_api::write::{NewEntity, Operation, Target};
use loricad_api::{ApiError, ErrorCode};
use serde_json::Value;

/// The user ran one of the plugin's commands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    pub call_id: u64,
    pub command: String,
}

/// Something that happened in the app that the plugin subscribed to.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub name: &'static str,
    pub data: Value,
}

/// What a waiting plugin is told next: a command the user ran, else an event.
#[derive(Debug, PartialEq)]
pub enum Next {
    Call(Call),
    Event(Event),
}

/// What a plugin asks of a command that is running.
pub enum What {
    Prompt(PromptArgs),
    Add(Vec<NewEntity>),
    /// Add, patch, replace or delete, when the command finishes.
    Edit(Vec<Operation>),
    /// What this plugin keeps on an object, or on one this command added.
    ExtGet(Target),
    /// Keep (or, with `None`, forget) it, with its type (`None` keeps the
    /// type it has), when the command finishes.
    ExtSet(Target, Option<Value>, Option<String>),
    /// A page of the objects carrying the plugin's data: of a type, from an
    /// offset.
    Find(Option<String>, usize),
    /// What the plugin keeps on the drawing, and keeping it.
    DrawingGet,
    DrawingSet(Option<Value>),
    Say(String),
    /// Show a form and wait for the user to answer it.
    Form(loricad_api::plugin_ops::FormArgs),
    /// The function ended; with its error, if it failed.
    Finish(Option<String>),
}

/// One request from the plugin, with where its answer goes.
pub struct Step {
    pub what: What,
    pub reply: Sender<Result<Value, ApiError>>,
}

#[derive(Default)]
struct State {
    pending: VecDeque<Call>,
    events: VecDeque<Event>,
    subscribed: HashSet<String>,
    sessions: HashMap<u64, Sender<Step>>,
    closed: bool,
    last_call: u64,
}

pub struct Port {
    pub id: String,
    /// The name the user knows it by.
    pub name: String,
    /// It may add to drawings.
    pub can_write: bool,
    /// It may read drawings, so it may hear about them.
    pub can_read: bool,
    /// The folder of its own blocks (`[content] blocks`), if it has one.
    pub blocks: Option<std::path::PathBuf>,
    /// The form the plugin has open, if any.
    pub form: super::form::FormSlot,
    state: Mutex<State>,
    wake: Condvar,
}

/// The call is over: the command was cancelled or has ended, or the plugin
/// asked about one that never was.
fn gone() -> ApiError {
    ApiError::new(
        ErrorCode::Cancelled,
        "That command is no longer running: the user cancelled it, or it ended.",
    )
}

impl Port {
    pub fn new(id: &str, name: &str, can_write: bool) -> Port {
        Port {
            id: id.to_owned(),
            name: name.to_owned(),
            can_write,
            can_read: false,
            blocks: None,
            form: super::form::FormSlot::default(),
            state: Mutex::default(),
            wake: Condvar::new(),
        }
    }

    /// The same port, for a plugin that may read.
    pub fn reading(mut self, can_read: bool) -> Port {
        self.can_read = can_read;
        self
    }

    /// The same port, for a plugin with a folder of blocks.
    pub fn with_blocks(mut self, blocks: Option<std::path::PathBuf>) -> Port {
        self.blocks = blocks;
        self
    }

    /// The events this plugin hears about from now on, instead of any before.
    pub fn subscribe(&self, names: Vec<String>) {
        let mut state = self.lock();
        state.subscribed = names.into_iter().collect();
        let keep = state.subscribed.clone();
        state.events.retain(|e| keep.contains(e.name));
    }

    #[cfg(test)]
    fn is_subscribed(&self) -> bool {
        !self.lock().subscribed.is_empty()
    }

    /// Tell the plugin `name` happened, if it subscribed. Past the queue's
    /// limit the oldest event is dropped, so a busy plugin never grows memory.
    pub fn publish(&self, name: &'static str, data: &Value) {
        let mut state = self.lock();
        if state.closed || !state.subscribed.contains(name) {
            return;
        }
        if state.events.len() >= EVENTS_QUEUE_MAX {
            state.events.pop_front();
        }
        state.events.push_back(Event {
            name,
            data: data.clone(),
        });
        drop(state);
        self.wake.notify_all();
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The user ran `command`: queue it for the plugin and return the call's
    /// id with the steps the plugin will send. `None` once the plugin is gone.
    pub fn begin(&self, command: &str) -> Option<(u64, Receiver<Step>)> {
        let mut state = self.lock();
        if state.closed {
            return None;
        }
        state.last_call += 1;
        let call_id = state.last_call;
        let (steps, receiver) = channel();
        state.sessions.insert(call_id, steps);
        state.pending.push_back(Call {
            call_id,
            command: command.to_owned(),
        });
        drop(state);
        self.wake.notify_all();
        Some((call_id, receiver))
    }

    /// A call is over (its command ended, however it ended).
    pub fn end(&self, call_id: u64) {
        let mut state = self.lock();
        state.sessions.remove(&call_id);
        state.pending.retain(|c| c.call_id != call_id);
    }

    /// The next thing to tell the plugin, waiting up to `wait`: a command the
    /// user ran first, else an event.
    pub fn next(&self, wait: Duration) -> Option<Next> {
        let state = self.lock();
        let (mut state, _) = self
            .wake
            .wait_timeout_while(state, wait, |s| {
                s.pending.is_empty() && s.events.is_empty() && !s.closed
            })
            .unwrap_or_else(|e| e.into_inner());
        match state.pending.pop_front() {
            Some(call) => Some(Next::Call(call)),
            None => state.events.pop_front().map(Next::Event),
        }
    }

    /// The next command only (the tests' shorthand).
    #[cfg(test)]
    fn next_call(&self, wait: Duration) -> Option<Call> {
        match self.next(wait) {
            Some(Next::Call(call)) => Some(call),
            _ => None,
        }
    }

    /// Hand the running command one request from the plugin and wait for its
    /// answer, which may take as long as the user does.
    pub fn step(&self, call_id: u64, what: What) -> Result<Value, ApiError> {
        let steps = self
            .lock()
            .sessions
            .get(&call_id)
            .cloned()
            .ok_or_else(gone)?;
        let (reply, answer) = channel();
        steps.send(Step { what, reply }).map_err(|_| gone())?;
        answer.recv().map_err(|_| gone())?
    }

    /// The plugin has stopped: every command it was running ends, and
    /// nothing more is queued.
    pub fn close(&self) {
        let mut state = self.lock();
        state.closed = true;
        state.pending.clear();
        state.events.clear();
        state.sessions.clear();
        drop(state);
        self.wake.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn a_call_reaches_the_plugin_and_its_steps_reach_the_command() {
        let port = Arc::new(Port::new("p", "P", true));
        let (id, steps) = port.begin("HELLO").unwrap();
        let call = port.next_call(Duration::from_secs(1)).unwrap();
        assert_eq!((call.call_id, call.command.as_str()), (id, "HELLO"));
        let plugin = {
            let port = Arc::clone(&port);
            std::thread::spawn(move || port.step(id, What::Say("hi".into())))
        };
        let step = steps.recv_timeout(Duration::from_secs(1)).unwrap();
        assert!(matches!(&step.what, What::Say(t) if t == "hi"));
        step.reply
            .send(Ok(serde_json::json!({"ok": true})))
            .unwrap();
        assert_eq!(
            plugin.join().unwrap().unwrap(),
            serde_json::json!({"ok": true})
        );
    }

    #[test]
    fn only_subscribed_events_arrive_after_calls_and_the_queue_is_bounded() {
        let port = Port::new("p", "P", false).reading(true);
        port.publish("document.opened", &serde_json::json!({}));
        assert!(
            port.next(Duration::from_millis(10)).is_none(),
            "not subscribed"
        );
        port.subscribe(vec!["document.opened".into(), "selection.changed".into()]);
        port.publish("command.started", &serde_json::json!({}));
        port.publish("document.opened", &serde_json::json!({"n": 1}));
        let (id, _steps) = port.begin("X").unwrap();
        // The call comes before the event that happened first.
        assert!(
            matches!(port.next(Duration::from_secs(1)), Some(Next::Call(c)) if c.call_id == id)
        );
        assert!(matches!(
            port.next(Duration::from_secs(1)),
            Some(Next::Event(e)) if e.name == "document.opened" && e.data["n"] == 1
        ));
        for _ in 0..EVENTS_QUEUE_MAX + 10 {
            port.publish("selection.changed", &serde_json::json!({}));
        }
        let mut heard = 0;
        while port.next(Duration::from_millis(1)).is_some() {
            heard += 1;
        }
        assert_eq!(heard, EVENTS_QUEUE_MAX);
        port.subscribe(Vec::new());
        assert!(!port.is_subscribed());
    }

    #[test]
    fn waiting_for_a_call_gives_up_and_a_closed_port_wakes_the_wait() {
        let port = Arc::new(Port::new("p", "P", false));
        assert!(port.next_call(Duration::from_millis(20)).is_none());
        let waiter = {
            let port = Arc::clone(&port);
            std::thread::spawn(move || port.next_call(Duration::from_secs(20)))
        };
        std::thread::sleep(Duration::from_millis(50));
        port.close();
        assert!(waiter.join().unwrap().is_none());
        assert!(port.begin("X").is_none());
    }

    #[test]
    fn a_step_for_a_call_that_ended_is_cancelled_not_a_hang() {
        let port = Port::new("p", "P", true);
        let (id, steps) = port.begin("X").unwrap();
        port.end(id);
        let error = port.step(id, What::Say("late".into())).unwrap_err();
        assert_eq!(error.code, ErrorCode::Cancelled);
        drop(steps);
        assert!(port.step(99, What::Finish(None)).is_err());
    }

    #[test]
    fn closing_the_port_ends_a_waiting_step() {
        let port = Arc::new(Port::new("p", "P", true));
        let (id, steps) = port.begin("X").unwrap();
        let plugin = {
            let port = Arc::clone(&port);
            std::thread::spawn(move || port.step(id, What::Say("x".into())))
        };
        let step = steps.recv_timeout(Duration::from_secs(1)).unwrap();
        port.close();
        drop(step); // the command thread went away without answering
        assert!(plugin.join().unwrap().is_err());
    }
}
