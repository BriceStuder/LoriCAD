//! Asking the plugins whose objects an edit touched about it, and what a
//! [`Reviewer`](crate::Reviewer) needs of the session while it waits
//! for a plugin's answer about a step.

use std::sync::mpsc::TryRecvError;

use super::{Cancelled, Editor};
use crate::{AmendError, Reviews, Transaction, Verdict};

impl Editor {
    /// As [`Self::transaction`], for an edit made by the plugin `maker`,
    /// which is not asked about it.
    pub fn transaction_by<T: Send + 'static>(
        &self,
        name: &'static str,
        maker: Option<&str>,
        edit: impl FnOnce(&mut Transaction) -> Result<T, Cancelled> + Send + 'static,
    ) -> Result<T, Cancelled> {
        let Some(reviews) = self.context.get::<Reviews>() else {
            return self.run(move |session| session.transaction(name, edit))?;
        };
        let maker = maker.map(str::to_owned);
        let (value, step) =
            self.run(move |session| session.reviewed_transaction(name, maker.as_deref(), edit))??;
        if let Some(step) = step {
            let token = step.token;
            match reviews.0.review(self, step)? {
                Verdict::Stands { reviewed } => {
                    self.run(move |session| session.end_review(token, &reviewed))?;
                }
                Verdict::Refused => return Err(Cancelled),
            }
        }
        Ok(value)
    }

    /// Whether the user has cancelled the command. A waiting prompt hears of
    /// it by itself; this is for a command waiting for something else.
    pub fn is_cancelled(&self) -> bool {
        matches!(self.replies.try_recv(), Err(TryRecvError::Disconnected))
    }

    /// Whether the step `token` is still the last thing that happened to the
    /// drawing, so that it can be amended.
    pub fn is_latest_step(&self, token: u64) -> Result<bool, Cancelled> {
        self.run(move |session| session.history.is_latest(token))
    }

    /// Make more edits part of the step `token` (see
    /// [`Session::amend`](crate::Session::amend)), for the plugin `owner`.
    pub fn amend<T: Send + 'static, E: Send + 'static>(
        &self,
        token: u64,
        owner: &str,
        edit: impl FnOnce(&mut Transaction) -> Result<T, E> + Send + 'static,
    ) -> Result<Result<T, AmendError<E>>, Cancelled> {
        let owner = owner.to_owned();
        self.run(move |session| session.amend(token, &owner, edit))
    }

    /// Take the step `token` back as if it had never been made. `false` when
    /// it is not the last step any more, and so stands.
    pub fn withdraw_step(&self, token: u64) -> Result<bool, Cancelled> {
        self.run(move |session| session.withdraw(token))
    }

    /// The review of a step made outside a command is over: `reviewed` are
    /// the plugins that have dealt with it.
    pub fn end_review(&self, token: u64, reviewed: Vec<String>) -> Result<(), Cancelled> {
        self.run(move |session| session.end_review(token, &reviewed))
    }
}
