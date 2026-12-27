//! A saved task followed: its receipt, `createTaskOutcome` until the
//! worker decided it, and the task created looked up by its title to
//! open it (`createTask` answers no id).

use crate::api::ApiError;
use crate::api::model::CommandOutcome;
use crate::api::newtask::CreateReceipt;

use super::super::notice::Level;
use super::super::{App, Effect};
use super::{CREATE_POLL_INTERVAL, HeldKey, MAX_CREATE_POLLS, NewTaskEffect, Stage};

impl App {
    /// The answer to the save under key: stored, then followed; lost,
    /// kept to resend under the same key; refused, sent back.
    pub(crate) fn create_sent(
        &mut self,
        key: &str,
        r: Result<CreateReceipt, ApiError>,
    ) -> Vec<Effect> {
        let Some(nt) = self.new_task.as_mut() else {
            return vec![];
        };
        if nt.holds(key, |s| s == Stage::Sending).is_none() {
            return vec![];
        }
        let Some(held) = nt.held.as_mut() else {
            return vec![];
        };
        let text = match r {
            Ok(receipt) => {
                if !receipt.duplicate {
                    held.title.clone_from(&held.sending);
                }
                let (text, effect) = (stored_text(held, receipt.duplicate), poll(held));
                nt.stage = Stage::Waiting { polls: 0 };
                self.tell(Level::Info, text);
                return vec![effect];
            }
            Err(e) if e.is_transient() => {
                held.uncertain = true;
                format!(
                    "no answer from Gordon ({e}): it may or may not have arrived, Enter resends it under the same key"
                )
            }
            Err(e) => {
                // Surely not stored: the next save may take a new key.
                if !held.uncertain {
                    nt.held = None;
                }
                format!("refused: {e}")
            }
        };
        nt.stage = Stage::Editing;
        nt.problem = Some(text.clone());
        self.tell(Level::Error, text);
        vec![]
    }

    /// The outcome read of the task under key: created, it is looked up
    /// to open it; refused or failed, the entry is sent back with the
    /// reason and a new key for its next save; waiting, read again until
    /// `MAX_CREATE_POLLS`.
    pub(crate) fn create_outcome_read(
        &mut self,
        key: &str,
        r: Result<CommandOutcome, ApiError>,
    ) -> Vec<Effect> {
        let Some(nt) = self.new_task.as_mut() else {
            return vec![];
        };
        let Some(held) = nt
            .holds(key, |s| matches!(s, Stage::Waiting { .. }))
            .cloned()
        else {
            return vec![];
        };
        let Stage::Waiting { polls } = nt.stage else {
            return vec![];
        };
        let reason = |o: &CommandOutcome| o.reason.clone().unwrap_or_default();
        let text = match r {
            Ok(o) if o.state == "RECORDED" => {
                nt.stage = Stage::Finding;
                return vec![Effect::NewTask(NewTaskEffect::Find {
                    key: held.key,
                    project: held.project,
                    title: held.title,
                })];
            }
            Ok(o) if o.state == "REFUSED" || o.state == "FAILED" => {
                nt.held = None;
                format!("not created in {}: {}", held.project, reason(&o))
            }
            Err(e) if !e.is_transient() => {
                if let Some(h) = nt.held.as_mut() {
                    h.uncertain = true;
                }
                format!("cannot read what became of it ({e}): Enter asks again under the same key")
            }
            // Waiting, a state this client does not know, or a lost read.
            _ => return self.poll_again(&held, polls + 1),
        };
        nt.stage = Stage::Editing;
        nt.problem = Some(text.clone());
        self.tell(Level::Error, text);
        vec![]
    }

    /// Reads the outcome again, or past `MAX_CREATE_POLLS` leaves the
    /// task to the board.
    fn poll_again(&mut self, held: &HeldKey, polls: u32) -> Vec<Effect> {
        if polls >= MAX_CREATE_POLLS {
            self.new_task = None;
            let text = format!(
                "“{}” is on its way to {}, but Gordon has not said whether it created it: look on the board",
                held.title, held.project
            );
            self.tell(Level::Error, text);
            return vec![];
        }
        if let Some(nt) = self.new_task.as_mut() {
            nt.stage = Stage::Waiting { polls };
        }
        vec![poll(held)]
    }

    /// The task created under key, looked up by its title: opened, or,
    /// not found, left to the board.
    pub(crate) fn created_found(
        &mut self,
        key: &str,
        r: Result<Option<String>, ApiError>,
    ) -> Vec<Effect> {
        let Some(held) = self
            .new_task
            .as_ref()
            .and_then(|nt| nt.holds(key, |s| s == Stage::Finding))
            .cloned()
        else {
            return vec![];
        };
        self.new_task = None;
        let what = format!("“{}” was created in {}", held.title, held.project);
        match r {
            Ok(Some(id)) => {
                self.tell(Level::Success, format!("{what} as #{id}"));
                self.open_task(id)
            }
            Ok(None) => {
                self.tell(Level::Success, format!("{what}: look on the board"));
                vec![]
            }
            Err(e) => {
                self.tell(
                    Level::Error,
                    format!("{what}, but cannot find it ({e}): look on the board"),
                );
                vec![]
            }
        }
    }

    /// Esc once the task is sent: the entry closes and Gordon goes on.
    pub(super) fn leave_to_gordon(&mut self) {
        let Some(nt) = self.new_task.take() else {
            return;
        };
        if let Some(h) = nt.held {
            let text = format!(
                "“{}” is on its way to {}: it shows on the board once Gordon created it",
                h.title, h.project
            );
            self.tell(Level::Info, text);
        }
    }
}

/// The read of the outcome of the task held.
fn poll(held: &HeldKey) -> Effect {
    Effect::NewTask(NewTaskEffect::PollOutcome {
        project: held.project.clone(),
        key: held.key.clone(),
        after: CREATE_POLL_INTERVAL,
    })
}

/// What tells the owner the task is stored.
fn stored_text(held: &HeldKey, duplicate: bool) -> String {
    if duplicate {
        return format!(
            "Gordon already had “{}” from an earlier attempt: anything changed since was not sent",
            held.title
        );
    }
    format!(
        "“{}” is stored in {}: waiting for Gordon to create it",
        held.title, held.project
    )
}

#[cfg(test)]
#[path = "follow_test.rs"]
mod tests;
