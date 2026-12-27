//! A filterable picker of one choice or of several: typing filters the
//! items (case-insensitive, anywhere in the item), the arrows move among
//! the items left, Tab marks one when several may be chosen.

use std::collections::BTreeSet;

use super::outbox::Target;
use super::proposals::{Batch, Candidate};
use super::settings::{Choice, Setting};
use crate::api::commands::Command;
use crate::api::edits::EditRelations;
use crate::api::settings::Settings;

/// What a picker's choice is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pick {
    /// The board's project: item 0 is every project, item i+1 the
    /// project projects[i].
    Project,
    /// The run shown: item i is the run list's row i, whose stream is
    /// the uid at i (None: a run without stored output).
    Run(Vec<Option<String>>),
    /// A link of the task page to open: item i is urls[i].
    Link(Vec<String>),
    /// The command menu of task: item i is commands[i]. agents are what a
    /// start may assign when the task has none (None: it has one),
    /// projects where a move may take it.
    Command {
        task: Target,
        commands: Vec<Command>,
        agents: Option<Vec<String>>,
        projects: Vec<String>,
    },
    /// The project a move of task takes it to: every item a project.
    Move { task: Target },
    /// The agent a start of task assigns: item 0 is the project's
    /// default, every other item an agent's name.
    Agent { task: Target },
    /// The settings menu of task: item i is settings[i], read the
    /// settings read it was made from.
    Settings {
        task: Target,
        settings: Vec<Setting>,
        read: Box<Settings>,
    },
    /// A setting's choices on task: item i does choices[i].
    Choice { task: Target, choices: Vec<Choice> },
    /// task's tags: item 0 is none, every other item a tag's name.
    Tags { task: Target },
    /// The kind of a new relation of task: item i is `edits::KINDS[i]`;
    /// relations are the task's, as read.
    Kind {
        task: Target,
        relations: Box<EditRelations>,
    },
    /// The relation of task to remove: item i sends commands[i].
    Unrelate {
        task: Target,
        commands: Vec<Command>,
    },
    /// The proposals to decide: item i is candidates[i].
    Proposals(Vec<Candidate>),
    /// The go (item 0) or the no-go (item 1) of the batches.
    Decision(Vec<Batch>),
}

/// The picker's state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picker {
    pub title: String,
    pub items: Vec<String>,
    /// What is drawn after each item, by index in items (none past its
    /// end); the filter does not read it.
    pub notes: Vec<String>,
    pub filter: String,
    /// The highlighted item, as a position in `visible()`.
    pub cursor: usize,
    /// The marked items, by index in items.
    pub marked: BTreeSet<usize>,
    /// Several items may be chosen.
    pub multi: bool,
    /// An item was marked or unmarked since the picker opened.
    pub toggled: bool,
    pub pick: Pick,
}

impl Picker {
    /// A picker of one of items (or of several, with multi), item at
    /// highlighted.
    pub fn new(title: String, items: Vec<String>, multi: bool, at: usize, pick: Pick) -> Self {
        let cursor = at.min(items.len().saturating_sub(1));
        Self {
            title,
            items,
            notes: Vec::new(),
            filter: String::new(),
            cursor,
            marked: BTreeSet::new(),
            multi,
            toggled: false,
            pick,
        }
    }

    /// The picker with notes drawn after its items.
    #[must_use]
    pub fn with_notes(mut self, notes: Vec<String>) -> Self {
        self.notes = notes;
        self
    }

    /// The note of item i, empty without one.
    pub fn note(&self, i: usize) -> &str {
        self.notes.get(i).map_or("", String::as_str)
    }

    /// Highlights item i if the filter keeps it, else the first item kept.
    pub fn highlight(&mut self, i: usize) {
        self.cursor = self.visible().iter().position(|&v| v == i).unwrap_or(0);
    }

    /// The indexes of the items the filter keeps, in order.
    pub fn visible(&self) -> Vec<usize> {
        let f = self.filter.to_lowercase();
        self.items
            .iter()
            .enumerate()
            .filter(|(_, it)| it.to_lowercase().contains(&f))
            .map(|(i, _)| i)
            .collect()
    }

    /// The index of the highlighted item, if the filter kept any.
    pub fn highlighted(&self) -> Option<usize> {
        self.visible().get(self.cursor).copied()
    }

    /// Moves the highlight by delta within the items kept, stopping at
    /// either end.
    pub fn step(&mut self, delta: isize) {
        let last = self.visible().len().saturating_sub(1);
        self.cursor = self.cursor.saturating_add_signed(delta).min(last);
    }

    /// Adds c to the filter; the highlight goes back to the first item.
    pub fn push(&mut self, c: char) {
        self.filter.push(c);
        self.cursor = 0;
    }

    /// Takes the filter's last character off.
    pub fn pop(&mut self) {
        if self.filter.pop().is_some() {
            self.cursor = 0;
        }
    }

    /// Marks the highlighted item, or unmarks it, when several may be
    /// chosen.
    pub fn toggle(&mut self) {
        let Some(i) = self.highlighted().filter(|_| self.multi) else {
            return;
        };
        if !self.marked.remove(&i) {
            self.marked.insert(i);
        }
        self.toggled = true;
    }

    /// The items chosen, by index: the marked ones (filtered out or not),
    /// none once every mark was taken off, else the highlighted one; none
    /// when the filter kept nothing and nothing is marked.
    pub fn chosen(&self) -> Vec<usize> {
        if self.multi && (self.toggled || !self.marked.is_empty()) {
            return self.marked.iter().copied().collect();
        }
        self.highlighted().into_iter().collect()
    }
}

#[cfg(test)]
#[path = "picker_test.rs"]
mod tests;
