//! The snooze's date prompt: a line taking a date or a number of days.

use jiff::civil::Date;

use crate::api::settings::{Snooze, TaskEdit};
use crate::app::input::TextInput;
use crate::app::outbox::Target;
use crate::app::{App, Effect, Modal};

/// The most days snoozeTask takes.
pub const MAX_SNOOZE_DAYS: u32 = 365;
/// What the date prompt tells of a line it cannot read.
pub const DATE_HINT: &str = "a date as YYYY-MM-DD, or a number of days from 1 to 365";

/// The snooze's date prompt over the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompt {
    pub task: Target,
    pub input: TextInput,
    /// Why the last Enter sent nothing.
    pub error: Option<String>,
}

/// Reads the date prompt's line: a date, or a number of days.
pub fn read_snooze(line: &str) -> Option<Snooze> {
    let line = line.trim();
    if let Ok(days) = line.parse::<u32>() {
        return (1..=MAX_SNOOZE_DAYS)
            .contains(&days)
            .then_some(Snooze::Days(days));
    }
    line.parse::<Date>().ok().map(Snooze::Until)
}

impl App {
    /// Opens the date prompt of a snooze of task, empty.
    pub(crate) fn open_prompt(&mut self, task: Target) {
        self.modal = Some(Modal::Prompt(Prompt {
            task,
            input: TextInput::default(),
            error: None,
        }));
    }

    /// Enter on the date prompt: its snooze is sent, or the prompt says
    /// what it takes.
    pub(crate) fn prompt_entered(&mut self) -> Vec<Effect> {
        let Some(Modal::Prompt(p)) = self.modal.as_mut() else {
            return vec![];
        };
        let Some(snooze) = read_snooze(p.input.text()) else {
            p.error = Some(DATE_HINT.into());
            return vec![];
        };
        let task = p.task.clone();
        self.modal = None;
        self.edit_task(task, TaskEdit::Snooze(snooze))
    }
}

#[cfg(test)]
#[path = "prompt_test.rs"]
mod tests;
