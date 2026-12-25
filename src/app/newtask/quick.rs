//! Quick add: one line, read by Gordon (`parseQuickAdd`) once the typing
//! pauses. Its reading is shown under it, and only a line whose reading
//! is shown and has no problem is sent.

use std::time::Duration;

use crossterm::event::KeyEvent;

use crate::api::ApiError;
use crate::api::newtask::{Fields, MAX_LINE_BYTES, NewTask, QuickAdd, Relation};

use super::super::input::TextInput;
use super::super::keymap::Action;
use super::Done;
use super::form::new_line;

/// How long the line rests before it is read again (the web app's
/// `PARSE_DELAY_MS`).
pub const PARSE_DEBOUNCE: Duration = Duration::from_millis(150);

/// The quick-add line and its reading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Quick {
    pub line: TextInput,
    /// The project of a line naming none: the board's.
    pub project: Option<String>,
    /// Gordon's reading of `parsed.line`, the last line read.
    pub parsed: Option<QuickAdd>,
    /// Why the last read failed.
    pub error: Option<String>,
    /// The number of the last edit: only its timer and its answer count.
    edit: u64,
}

impl Quick {
    pub fn new(project: Option<String>) -> Self {
        Self {
            line: TextInput::default(),
            project,
            parsed: None,
            error: None,
            edit: 0,
        }
    }

    /// The reading of the line as it is now; None while it is read.
    pub fn reading(&self) -> Option<&QuickAdd> {
        self.parsed.as_ref().filter(|p| p.line == self.line.text())
    }

    /// Whether the line is blank.
    pub fn is_blank(&self) -> bool {
        self.line.text().trim().is_empty()
    }

    /// Whether the line is longer than Gordon reads.
    pub fn too_long(&self) -> bool {
        self.line.text().len() > MAX_LINE_BYTES
    }

    /// The line was edited as edit: its reading waits for the typing to
    /// pause.
    pub fn edited(&mut self, edit: u64) -> (u64, Duration) {
        self.edit = edit;
        self.error = None;
        (edit, PARSE_DEBOUNCE)
    }

    /// The line to read once edit's pause is over, with the project of a
    /// line naming none; None for an older edit, a blank line or one too
    /// long.
    pub fn due(&self, edit: u64) -> Option<(String, Option<String>)> {
        let read = edit == self.edit && !self.is_blank() && !self.too_long();
        read.then(|| (self.line.text().to_owned(), self.project.clone()))
    }

    /// Gordon's answer to the read of edit; an older one is dropped.
    pub fn answered(&mut self, edit: u64, r: Result<QuickAdd, ApiError>) {
        if edit != self.edit {
            return;
        }
        match r {
            Ok(q) => {
                self.parsed = Some(q);
                self.error = None;
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    /// A key on the line: the quick add's actions, else an edit; true
    /// when the text changed. The line takes no new line.
    pub fn key(&mut self, action: Option<Action>, k: KeyEvent) -> (Done, bool) {
        match action {
            Some(Action::Save) => return (Done::Save { send: false }, false),
            Some(Action::SaveSend) => return (Done::Save { send: true }, false),
            Some(Action::Close) => return (Done::Close, false),
            _ if new_line(&k) => return (Done::Nothing, false),
            _ => {}
        }
        let was = self.line.text().to_owned();
        self.line.key(k);
        (Done::Nothing, self.line.text() != was)
    }

    /// Why the line cannot be sent; None when it can.
    pub fn problem(&self) -> Option<String> {
        if self.is_blank() {
            return Some("Type the task's title and its tokens.".into());
        }
        if self.too_long() {
            return Some(format!("The line is longer than {MAX_LINE_BYTES} bytes."));
        }
        let Some(p) = self.reading() else {
            return Some(match &self.error {
                Some(e) => format!("Gordon could not read the line: {e}"),
                None => "Wait for Gordon's reading of the line.".into(),
            });
        };
        let mut why = p.problems.clone();
        why.extend(
            p.chips
                .iter()
                .filter_map(|c| c.error.as_ref().map(|e| format!("{}: {e}", c.text))),
        );
        if !p.ok && why.is_empty() {
            why.push("Gordon cannot save this line.".into());
        }
        (!why.is_empty()).then(|| why.join("; "))
    }

    /// The task the line reads as, send its first message once created;
    /// the problem when it cannot be sent. An agent or an effort no token
    /// set is left out, so the worker takes the project's own.
    pub fn request(&self, send: bool) -> Result<NewTask, String> {
        if let Some(p) = self.problem() {
            return Err(p);
        }
        let Some(p) = self.reading() else {
            unreachable!("problem() checks the reading is shown");
        };
        let Some(project) = p.project.clone() else {
            return Err("No project yet: add +project to the line.".into());
        };
        let set = |kind: &str| {
            p.chips
                .iter()
                .find(|c| c.kind == kind && c.error.is_none())
                .and_then(|c| c.value.clone())
        };
        Ok(NewTask {
            project,
            title: p.title.clone(),
            description: String::new(),
            fields: Fields {
                agent: set("AGENT"),
                mode: p.mode.clone(),
                ops_target: None,
                effort: set("EFFORT"),
                cores: p.cores.clone(),
                memory: p.memory.clone(),
                account: None,
                local: p.local,
                manual_steps: p.manual_steps,
                auto_merge: p.auto_merge,
                relations: p
                    .relations
                    .iter()
                    .map(|r| Relation {
                        kind: r.kind.clone(),
                        other: r.task.clone(),
                    })
                    .collect(),
                send,
            },
        })
    }
}

#[cfg(test)]
#[path = "quick_test.rs"]
mod tests;
