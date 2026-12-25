//! Creating a task, from the form (`n`) or the quick-add line (`N`).
//! `createTask` only stores the task: it is followed through
//! `createTaskOutcome` until the worker created it, then opened; on a
//! refusal the form stays, with the reason. One key is held per task
//! until Gordon decides it, bound to the project it was sent for, so a
//! retry after a lost answer never creates two tasks.

mod follow;
pub mod form;
pub mod quick;
#[cfg(test)]
mod testing;

use std::time::Duration;

use crossterm::event::KeyEvent;

use crate::api::ApiError;
use crate::api::newtask::{NewTask as NewTaskRequest, NewTaskProject, QuickAdd};

use super::keymap::Action;
use super::notice::Level;
use super::{App, Confirmed, Effect};
pub use form::{Field, Form};
pub use quick::Quick;

/// How long after its receipt, then after each answer still waiting, the
/// outcome is read again (the web app's `CREATE_POLL_MS`).
pub const CREATE_POLL_INTERVAL: Duration = Duration::from_secs(2);
/// The most outcome reads of one task, two minutes at the interval (the
/// web app's `CREATE_POLL_LIMIT_MS`): past them the board says the rest.
pub const MAX_CREATE_POLLS: u32 = 60;
/// The confirm dialog's question before a form with text is dropped.
pub const DISCARD: &str = "Discard the new task";
/// Told when the form's options arrive after a dialog or another entry
/// opened.
pub const FORM_NOT_OPENED: &str = "the new task form was not opened: press n again";

/// The form or the quick-add line, and where its task is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewTask {
    pub entry: Entry,
    /// The key the task is sent under until Gordon decided it.
    pub held: Option<HeldKey>,
    pub stage: Stage,
    /// Why the last save did not create the task (a problem of the draft,
    /// a refusal, a lost answer).
    pub problem: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    Form(Form),
    Quick(Quick),
}

/// A task's key: the project and the title it was first sent with, and
/// whether an attempt failed in a way that may have stored it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldKey {
    pub key: String,
    pub project: String,
    /// The title Gordon holds under the key: the first one it stored.
    pub title: String,
    /// The title of the attempt under way: Gordon holds it once it
    /// answers that the key is new.
    pub sending: String,
    pub uncertain: bool,
}

/// Where the task is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// Being written, or sent back with its problem.
    Editing,
    /// The mutation is under way.
    Sending,
    /// Stored; its outcome was read polls times.
    Waiting { polls: u32 },
    /// Created: the task is looked up by its title, to open it.
    Finding,
}

/// The work task creation asks of the runtime.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NewTaskEffect {
    /// Read what a new task may take, answering with the read's number.
    LoadOptions(u64),
    /// Answer `Msg::QuickAddTimer(edit)` once after has passed.
    QuickAddTimer { edit: u64, after: Duration },
    /// Read the quick-add line (project: the one of a line naming none),
    /// answering with edit.
    Parse {
        line: String,
        project: Option<String>,
        edit: u64,
    },
    /// Save task under key.
    Create {
        key: String,
        task: Box<NewTaskRequest>,
    },
    /// Read what became of the task saved in project under key, once
    /// after has passed.
    PollOutcome {
        project: String,
        key: String,
        after: Duration,
    },
    /// Find the task created in project under key by its title.
    Find {
        key: String,
        project: String,
        title: String,
    },
}

/// What a key on the entry asks of the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Done {
    Nothing,
    /// Save the task, its first message sent once created when send.
    Save {
        send: bool,
    },
    Close,
}

impl NewTask {
    fn new(entry: Entry) -> Self {
        Self {
            entry,
            held: None,
            stage: Stage::Editing,
            problem: None,
        }
    }

    /// Whether anything was typed.
    pub fn has_text(&self) -> bool {
        match &self.entry {
            Entry::Form(f) => f.has_text(),
            Entry::Quick(q) => !q.is_blank(),
        }
    }

    /// The task as the dialogs name it.
    fn label(&self) -> String {
        let title = match &self.entry {
            Entry::Form(f) => f.title.text().trim().to_owned(),
            Entry::Quick(q) => q.line.text().trim().to_owned(),
        };
        if title.is_empty() {
            "untitled".into()
        } else {
            format!("“{title}”")
        }
    }

    /// The held key for a save in project: the held one for the same
    /// project; a new one without one, or when the earlier attempt
    /// surely stored nothing, or once the owner confirmed; else Err with
    /// the project the earlier attempt may be stored in.
    fn key_for(
        &mut self,
        project: &str,
        title: &str,
        confirmed: bool,
        new_key: fn() -> String,
    ) -> Result<String, String> {
        match self.held.as_mut() {
            Some(h) if h.project == project => {
                title.clone_into(&mut h.sending);
                return Ok(h.key.clone());
            }
            Some(h) if h.uncertain && !confirmed => return Err(h.project.clone()),
            _ => {}
        }
        let key = new_key();
        self.held = Some(HeldKey {
            key: key.clone(),
            project: project.to_owned(),
            title: title.to_owned(),
            sending: title.to_owned(),
            uncertain: false,
        });
        Ok(key)
    }

    /// The held key, when it is key and the task is at stage.
    fn holds(&self, key: &str, stage: fn(Stage) -> bool) -> Option<&HeldKey> {
        self.held
            .as_ref()
            .filter(|h| h.key == key && stage(self.stage))
    }
}

impl App {
    /// Opens the new task form, once what each project offers is read.
    pub(crate) fn open_form(&mut self) -> Vec<Effect> {
        let request = self.next_request();
        self.new_task_read = Some(request);
        self.tell(Level::Info, "reading what a new task may take…");
        vec![Effect::NewTask(NewTaskEffect::LoadOptions(request))]
    }

    /// The answer to the form's read n: the form at the board's project,
    /// unless another entry or dialog opened since, which is told.
    pub(crate) fn new_task_options(
        &mut self,
        n: u64,
        r: Result<Vec<NewTaskProject>, ApiError>,
    ) -> Vec<Effect> {
        if self.new_task_read != Some(n) {
            return vec![];
        }
        self.new_task_read = None;
        let Some(options) = self.ok(r) else {
            return vec![];
        };
        if self.new_task.is_some() || self.modal.is_some() {
            self.tell(Level::Info, FORM_NOT_OPENED);
            return vec![];
        }
        match Form::new(options, self.board.project.as_deref()) {
            Some(f) => self.new_task = Some(NewTask::new(Entry::Form(f))),
            None => self.tell(Level::Error, "no project takes new tasks"),
        }
        vec![]
    }

    /// Opens the quick-add line; a line naming no project goes to the
    /// board's.
    pub(crate) fn open_quick_add(&mut self) {
        self.new_task_read = None;
        let quick = Quick::new(self.board.project.clone());
        self.new_task = Some(NewTask::new(Entry::Quick(quick)));
    }

    /// A key on the form or the quick-add line. Once sent, the entry
    /// takes only Esc, which leaves the task to Gordon.
    pub(crate) fn new_task_key(&mut self, action: Option<Action>, k: KeyEvent) -> Vec<Effect> {
        let Some(nt) = self.new_task.as_mut() else {
            return vec![];
        };
        if nt.stage != Stage::Editing {
            if action == Some(Action::Close) {
                self.leave_to_gordon();
            }
            return vec![];
        }
        let (done, edited) = match &mut nt.entry {
            Entry::Form(f) => (f.key(action, k), false),
            Entry::Quick(q) => q.key(action, k),
        };
        let label = nt.has_text().then(|| nt.label());
        match (done, label) {
            (Done::Save { send }, _) => self.save_new_task(send, false),
            (Done::Close, Some(label)) => {
                self.confirm_on(DISCARD, label, Confirmed::Discard);
                vec![]
            }
            (Done::Close, None) => {
                self.new_task = None;
                vec![]
            }
            (Done::Nothing, _) if edited => self.quick_edited(),
            (Done::Nothing, _) => vec![],
        }
    }

    /// The timer of the quick-add line's new edit.
    pub(crate) fn quick_edited(&mut self) -> Vec<Effect> {
        let edit = self.next_request();
        match self.new_task.as_mut().map(|nt| &mut nt.entry) {
            Some(Entry::Quick(q)) => {
                let (edit, after) = q.edited(edit);
                vec![Effect::NewTask(NewTaskEffect::QuickAddTimer {
                    edit,
                    after,
                })]
            }
            _ => vec![],
        }
    }

    /// The quick-add line is read once edit's pause is over, unless it
    /// was sent meanwhile.
    pub(crate) fn quick_add_timer(&mut self, edit: u64) -> Vec<Effect> {
        let editing = self
            .new_task
            .as_ref()
            .filter(|nt| nt.stage == Stage::Editing);
        let Some(Entry::Quick(q)) = editing.map(|nt| &nt.entry) else {
            return vec![];
        };
        q.due(edit)
            .map(|(line, project)| {
                Effect::NewTask(NewTaskEffect::Parse {
                    line,
                    project,
                    edit,
                })
            })
            .into_iter()
            .collect()
    }

    /// Gordon's reading of the quick-add line of edit.
    pub(crate) fn quick_add_read(&mut self, edit: u64, r: Result<QuickAdd, ApiError>) {
        if let Some(Entry::Quick(q)) = self.new_task.as_mut().map(|nt| &mut nt.entry) {
            q.answered(edit, r);
        }
    }

    /// Saves the task: under its held key when it has one for the same
    /// project, else a new one, unless an earlier attempt may be stored
    /// in another project and the owner has not confirmed.
    pub(crate) fn save_new_task(&mut self, send: bool, confirmed: bool) -> Vec<Effect> {
        let new_key = self.new_key;
        let Some(nt) = self.new_task.as_mut() else {
            return vec![];
        };
        let request = match &nt.entry {
            Entry::Form(f) => f.request(send),
            Entry::Quick(q) => q.request(send),
        };
        let task = match request {
            Ok(t) => t,
            Err(problem) => {
                nt.problem = Some(problem.clone());
                self.tell(Level::Error, problem);
                return vec![];
            }
        };
        let key = match nt.key_for(&task.project, &task.title, confirmed, new_key) {
            Ok(k) => k,
            Err(from) => {
                let then = Confirmed::CreateElsewhere { send };
                let text = format!(
                    "an earlier attempt may be stored in {from}: it could be created twice"
                );
                self.confirm_on(&format!("Save in {} anyway", task.project), text, then);
                return vec![];
            }
        };
        nt.stage = Stage::Sending;
        nt.problem = None;
        self.tell(Level::Info, format!("saving “{}”…", task.title));
        vec![Effect::NewTask(NewTaskEffect::Create {
            key,
            task: Box::new(task),
        })]
    }

    /// Inserts pasted text into the entry's focused text: a title or the
    /// line takes it on one line.
    pub(crate) fn paste_new_task(&mut self, text: &str) -> Vec<Effect> {
        let Some(nt) = self
            .new_task
            .as_mut()
            .filter(|nt| nt.stage == Stage::Editing)
        else {
            return vec![];
        };
        let one_line = || text.replace(['\r', '\n'], " ");
        match &mut nt.entry {
            Entry::Form(f) if f.focus == Field::Description => f.description.insert(text),
            Entry::Form(f) => {
                if let Some(input) = f.focused_input() {
                    input.insert(&one_line());
                }
            }
            Entry::Quick(q) => {
                q.line.insert(&one_line());
                return self.quick_edited();
            }
        }
        vec![]
    }
}

#[cfg(test)]
#[path = "mod_test.rs"]
mod tests;
