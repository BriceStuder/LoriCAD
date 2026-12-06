//! Typed answers to a waiting prompt: text from the command line, and cursor
//! entry from dynamic input.

use loricad_commands::{Reply, Wants};
use loricad_core::Point;

use crate::coordinates::CoordinateMode;
use crate::prompt_reply::{typed_reply, typed_reply_with_mode};
use crate::state::AppState;
use loricad_commands::Wording;
use loricad_ui::key;

impl AppState {
    /// Answer the waiting prompt with typed text. Returns whether it was
    /// taken as an answer; if not, the text may be a command name.
    pub(crate) fn answer_typed(&mut self, text: &str) -> bool {
        let Some(ask) = self.waiting().cloned() else {
            return false;
        };
        if self.take_one_shot(&ask, text) {
            return true;
        }
        if let Some(point) = self.track_distance(&ask, text) {
            let line = format!("{} {}", self.cmd_prompt().plain(), text.trim());
            self.cmdline.say(line);
            self.reply(Reply::Point(point));
            return true;
        }
        let view = &self.docs[self.active].view;
        let origin = self
            .pointer
            .once
            .origin()
            .or(ask.base)
            .or(view.last_point())
            .unwrap_or(Point::new(0.0, 0.0));
        let Some(answer) = typed_reply(&ask, text, origin, self.pointer.cursor, self.reading())
        else {
            return false;
        };
        let line = format!(
            "{} {}",
            self.runner_prompt().map(|p| p.plain()).unwrap_or_default(),
            text.trim()
        );
        self.cmdline.say(line);
        match answer {
            Ok(reply) => self.reply(reply),
            Err(why) => self.cmdline.say(why),
        }
        true
    }

    /// Cursor entry, answered as typed input; the command line shows `shown`.
    pub(crate) fn answer_dynamic_as(&mut self, text: &str, shown: &str) -> Result<(), String> {
        if self.cmdline.sysvar.is_some() {
            let before = self.cmdline.sysvar.clone();
            self.sysvar_submit(text);
            if self.cmdline.sysvar.is_some() && self.cmdline.sysvar == before {
                return Err(self.cmdline.log.last().cloned().unwrap_or_default());
            }
            return Ok(());
        }
        let ask = self
            .waiting()
            .cloned()
            .ok_or("No input prompt is active.")?;
        if self.take_one_shot(&ask, text) {
            return Ok(());
        }
        if let Some(point) = self.track_distance(&ask, text) {
            self.reply(Reply::Point(point));
            return Ok(());
        }
        // Enter at the cursor, as anywhere else, accepts what is selected: a
        // bare `Reply::Enter` would end a selection prompt as a cancel.
        if text.trim().is_empty() && ask.wants == Wants::Selection {
            self.answer_enter();
            return Ok(());
        }
        let origin = self
            .pointer
            .once
            .origin()
            .or(ask.base)
            .or(self.docs[self.active].view.last_point())
            .unwrap_or(Point::new(0.0, 0.0));
        let mode = CoordinateMode::DynamicPointer {
            default_relative: ask.base.is_some() && !self.settings.dynamic_input.pointer_absolute,
        };
        let reply = if text.trim().is_empty() {
            Ok(Reply::Enter)
        } else {
            typed_reply_with_mode(
                &ask,
                text,
                origin,
                self.docs[self.active]
                    .dynamic_input
                    .cursor
                    .or(self.pointer.cursor),
                mode,
                self.reading(),
            )
            .unwrap_or(Err(key!("Invalid input for the current prompt.")))
        };
        let prompt = self.cmd_prompt().plain();
        self.cmdline
            .say(Wording::plain(format!("{prompt} {shown}")));
        match reply {
            Ok(reply) => {
                self.reply(reply);
                Ok(())
            }
            Err(why) => {
                self.cmdline.say(why);
                Err(why.to_owned())
            }
        }
    }
}
