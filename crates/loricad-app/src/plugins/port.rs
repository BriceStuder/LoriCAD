//! The meeting place of one running plugin and the command threads that run
//! its commands. The plugin's connection thread waits here for the user to
//! run one of its commands; while the command runs, each thing the plugin
//! asks (a point, an entity to add) is handed to the command's thread as a
//! [`Step`], and the answer comes back the same way. Nothing here touches the
//! drawing or the UI: those are the command thread's, through its `Editor`.

use std::collections::{HashMap, VecDeque};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::Duration;

use loricad_api::plugin_ops::PromptArgs;
use loricad_api::write::NewEntity;
use loricad_api::{ApiError, ErrorCode};
use serde_json::Value;

/// The user ran one of the plugin's commands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    pub call_id: u64,
    pub command: String,
}

/// What a plugin asks of a command that is running.
pub enum What {
    Prompt(PromptArgs),
    Add(Vec<NewEntity>),
    Say(String),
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
            state: Mutex::default(),
            wake: Condvar::new(),
        }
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

    /// The next command the user has run, waiting up to `wait` for one.
    pub fn next_call(&self, wait: Duration) -> Option<Call> {
        let state = self.lock();
        let (mut state, _) = self
            .wake
            .wait_timeout_while(state, wait, |s| s.pending.is_empty() && !s.closed)
            .unwrap_or_else(|e| e.into_inner());
        state.pending.pop_front()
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
