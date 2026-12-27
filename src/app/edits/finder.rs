//! The task a new relation goes to: a line typed against every
//! project's tasks (`searchTasks`), read once the typing pauses, as the
//! search screen reads its query; only the answer to the line shown is
//! applied. Enter takes the task chosen, or, for a line that is a task
//! id (`12`, `#12`), that task directly unless a task found was chosen
//! with the arrows.

use crossterm::event::KeyEvent;

use crate::api::ApiError;
use crate::api::edits::EditRelations;
use crate::api::model::TaskSummary;
use crate::api::ops::MAX_SEARCH_BYTES;
use crate::app::input::TextInput;
use crate::app::keymap::Action;
use crate::app::outbox::Target;
use crate::app::search::{SEARCH_DEBOUNCE, task_id};
use crate::app::{App, Effect, Modal};

use super::EditsEffect;
use super::relation::{Kind, problem};

/// What the finder's line takes.
pub const FIND_HINT: &str = "a task id, or words of its title or description";

/// The finder's state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finder {
    /// The task the relation is added to.
    pub task: Target,
    pub kind: Kind,
    /// The task's relations as read: what the client checks first.
    pub relations: EditRelations,
    pub input: TextInput,
    /// The tasks found for the line, the task itself left out.
    pub found: Vec<TaskSummary>,
    /// Gordon found more tasks than are shown.
    pub cut: bool,
    /// The highlighted task found.
    pub cursor: usize,
    /// The highlight was moved since the tasks were found.
    pub moved: bool,
    /// The read of the last edit is due or under way.
    pub searching: bool,
    /// Why the last Enter sent nothing, or why a read failed.
    pub error: Option<String>,
    /// The number of the last edit: only its timer and its answer count.
    edit: u64,
}

impl Finder {
    /// An empty finder of the task a relation of kind on task goes to.
    pub fn new(task: Target, kind: Kind, relations: EditRelations, edit: u64) -> Self {
        Self {
            task,
            kind,
            relations,
            input: TextInput::default(),
            found: Vec::new(),
            cut: false,
            cursor: 0,
            moved: false,
            searching: false,
            error: None,
            edit,
        }
    }

    /// The other task Enter takes: the line's id unless a task found was
    /// chosen, else the highlighted one.
    pub fn chosen(&self) -> Option<String> {
        task_id(self.input.text())
            .filter(|_| !self.moved)
            .map(str::to_owned)
            .or_else(|| self.found.get(self.cursor).map(|t| t.id.clone()))
    }

    /// No task found: Enter takes only a task found for the line shown.
    fn clear_found(&mut self) {
        self.found.clear();
        self.cut = false;
        self.cursor = 0;
        self.moved = false;
    }

    fn step(&mut self, delta: isize) {
        let last = self.found.len().saturating_sub(1);
        self.cursor = self.cursor.saturating_add_signed(delta).min(last);
        self.moved = !self.found.is_empty();
    }
}

impl App {
    /// The finder, when it is the dialog shown.
    fn finder(&mut self) -> Option<&mut Finder> {
        match self.modal.as_mut() {
            Some(Modal::Finder(f)) => Some(f),
            _ => None,
        }
    }

    /// A key on the finder.
    pub(crate) fn finder_key(&mut self, action: Option<Action>, k: KeyEvent) -> Vec<Effect> {
        let Some(f) = self.finder() else {
            return vec![];
        };
        match action {
            Some(Action::Choose) => return self.finder_chosen(),
            Some(Action::Close) => self.modal = None,
            Some(Action::Down) => f.step(1),
            Some(Action::Up) => f.step(-1),
            _ => {
                let before = f.input.clone();
                if !f.input.key(k) || f.input.text() == before.text() {
                    return vec![];
                }
                if f.input.text().trim().len() > MAX_SEARCH_BYTES {
                    f.input = before;
                    f.error = Some(format!("a search is at most {MAX_SEARCH_BYTES} bytes"));
                    return vec![];
                }
                return self.finder_edited();
            }
        }
        vec![]
    }

    /// Inserts pasted text into the finder's line, its newlines as
    /// spaces, unless it would pass Gordon's bound.
    pub(crate) fn finder_paste(&mut self, text: &str) -> Vec<Effect> {
        let Some(f) = self.finder() else {
            return vec![];
        };
        let mut next = f.input.clone();
        next.insert(&text.replace(['\r', '\n'], " "));
        if next.text().trim().len() > MAX_SEARCH_BYTES {
            f.error = Some(format!("a search is at most {MAX_SEARCH_BYTES} bytes"));
            return vec![];
        }
        f.input = next;
        self.finder_edited()
    }

    /// The line changed: the tasks found for the line before go, its
    /// read waits for the typing to pause, and an answer to an older line
    /// is dropped. A blank line finds nothing.
    fn finder_edited(&mut self) -> Vec<Effect> {
        let edit = self.next_request();
        let Some(f) = self.finder() else {
            return vec![];
        };
        f.edit = edit;
        f.error = None;
        f.clear_found();
        if f.input.text().trim().is_empty() {
            f.searching = false;
            return vec![];
        }
        f.searching = true;
        vec![Effect::Edits(EditsEffect::FindTimer {
            edit,
            after: SEARCH_DEBOUNCE,
        })]
    }

    /// The typing paused after edit: the line is read, unless typed
    /// since or the finder closed.
    pub(crate) fn find_timer(&mut self, edit: u64) -> Vec<Effect> {
        let Some(f) = self.finder().filter(|f| f.edit == edit && f.searching) else {
            return vec![];
        };
        let query = f.input.text().trim().to_owned();
        vec![Effect::Edits(EditsEffect::Find { query, edit })]
    }

    /// The answer to the read of edit, applied unless typed since.
    pub(crate) fn tasks_found(&mut self, edit: u64, r: Result<(Vec<TaskSummary>, bool), ApiError>) {
        let Some(f) = self.finder().filter(|f| f.edit == edit && f.searching) else {
            return;
        };
        f.searching = false;
        match r {
            Ok((tasks, cut)) => {
                f.found = tasks.into_iter().filter(|t| t.id != f.task.id).collect();
                f.cut = cut;
                f.cursor = 0;
                f.moved = false;
            }
            Err(e) => {
                f.clear_found();
                f.error = Some(format!("cannot search: {e}"));
            }
        }
    }

    /// Enter on the finder: the relation is sent, or the finder says why
    /// not.
    fn finder_chosen(&mut self) -> Vec<Effect> {
        let Some(f) = self.finder() else {
            return vec![];
        };
        let Some(other) = f.chosen() else {
            return vec![];
        };
        if let Some(p) = problem(&f.task.id, &f.relations, f.kind, &other) {
            f.error = Some(p);
            return vec![];
        }
        let (task, command) = (f.task.clone(), f.kind.command(&other, false));
        self.modal = None;
        self.send_command(task, command)
    }
}

#[cfg(test)]
#[path = "finder_test.rs"]
mod tests;
