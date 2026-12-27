//! The description editor: the description as Markdown (an imported HTML
//! one converted as the web app converts it, which the editor says), in
//! the shared text input or `$VISUAL`/`$EDITOR`. A save reads the
//! description again first: when Gordon's changed since the editor
//! opened, it asks before overwriting it. A text saved unchanged sends
//! nothing, so an HTML description is never rewritten as Markdown
//! unasked.

use crossterm::event::KeyEvent;

use crate::api::ApiError;
use crate::api::edits::{MAX_DESCRIPTION_BYTES, TaskDescription};
use crate::app::input::TextInput;
use crate::app::keymap::Action;
use crate::app::notice::Level;
use crate::app::outbox::Target;
use crate::app::{App, Confirmed, Effect};
use crate::markup::{editable_text, opens_with_html};

use super::EditsEffect;

/// The confirm dialog's question before the editor's changes are dropped.
pub const DISCARD: &str = "Discard the description's changes";
/// The confirm dialog's question before a description changed on Gordon
/// is overwritten.
pub const OVERWRITE: &str = "Overwrite the description, changed on Gordon since the editor opened";
/// The editor's problem once Gordon's description changed under it.
pub const CHANGED: &str = "changed on Gordon since the editor opened: Ctrl+S asks again, \
     Esc then e reads it anew";

/// The format `editDescription` stores.
const SAVED_FORMAT: &str = "MARKDOWN";

/// Where the editor's save is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Editing,
    /// The description is read again, by the request of that number.
    Checking(u64),
    /// The text is written, by the request of that number.
    Saving(u64),
}

/// The description editor's state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DescriptionEditor {
    pub task: Target,
    pub input: TextInput,
    /// The text it opened with: saved unchanged, nothing is sent.
    pub opened: String,
    /// The description as read when it opened.
    pub base: TaskDescription,
    /// The description is imported HTML, opened converted to Markdown.
    pub converted: bool,
    pub stage: Stage,
    /// Why the last save wrote nothing.
    pub problem: Option<String>,
    /// The text of a save whose answer was lost: Gordon holding it is
    /// that save landed, not a change made elsewhere.
    pub sent: Option<String>,
}

/// Whether the editor opens d converted from HTML.
pub fn converts(d: &TaskDescription) -> bool {
    d.description_format == "HTML" && d.description.as_deref().is_some_and(opens_with_html)
}

/// Whether two reads hold the same description.
fn same(a: &TaskDescription, b: &TaskDescription) -> bool {
    a.description == b.description && a.description_format == b.description_format
}

impl DescriptionEditor {
    /// The editor of task's description base, as Markdown.
    pub fn new(task: Target, base: TaskDescription) -> Self {
        let text = editable_text(base.description.as_deref(), &base.description_format);
        let mut input = TextInput::default();
        input.set_text(&text);
        Self {
            task,
            opened: input.text().to_owned(),
            input,
            converted: converts(&base),
            base,
            stage: Stage::Editing,
            problem: None,
            sent: None,
        }
    }

    /// Whether now is the text of the save whose answer was lost.
    fn landed(&self, now: &TaskDescription) -> bool {
        self.sent.as_deref().is_some_and(|sent| {
            now.description_format == SAVED_FORMAT
                && now.description.as_deref().unwrap_or("") == sent
        })
    }

    /// Whether the text was changed since it opened.
    pub fn changed(&self) -> bool {
        self.input.text() != self.opened
    }
}

impl App {
    /// Opens the editor of task's description base.
    pub(crate) fn open_description(&mut self, task: Target, base: TaskDescription) {
        self.description = Some(Box::new(DescriptionEditor::new(task, base)));
    }

    /// A key on the description editor.
    pub(crate) fn description_key(&mut self, action: Option<Action>, k: KeyEvent) -> Vec<Effect> {
        let Some(d) = self.description.as_mut() else {
            return vec![];
        };
        if d.stage != Stage::Editing {
            return vec![];
        }
        match action {
            Some(Action::Save) => return self.check_description(),
            Some(Action::Edit) => {
                let text = d.input.text().to_owned();
                return vec![Effect::Edits(EditsEffect::External { text })];
            }
            Some(Action::NewLine) => d.input.insert("\n"),
            Some(Action::Close) if d.changed() => {
                let label = d.task.label.clone();
                self.confirm_on(DISCARD, label, Confirmed::DiscardDescription);
            }
            Some(Action::Close) => self.description = None,
            _ => {
                d.input.key(k);
            }
        }
        vec![]
    }

    /// Inserts pasted text into the editor.
    pub(crate) fn description_paste(&mut self, text: &str) {
        if let Some(d) = self
            .description
            .as_mut()
            .filter(|d| d.stage == Stage::Editing)
        {
            d.input.insert(text);
        }
    }

    /// The external editor's answer: its text replaces the editor's, or
    /// the editor keeps its own and the failure is told.
    pub(crate) fn external_answered(&mut self, r: Result<String, String>) {
        let Some(d) = self
            .description
            .as_mut()
            .filter(|d| d.stage == Stage::Editing)
        else {
            return;
        };
        match r {
            Ok(text) => d.input.set_text(&text),
            Err(e) => self.tell(Level::Error, format!("editor failed, text kept: {e}")),
        }
    }

    /// Ctrl+S: an unchanged text closes the editor, one too long says so,
    /// any other has Gordon's description read again first.
    fn check_description(&mut self) -> Vec<Effect> {
        let request = self.next_request();
        let Some(d) = self.description.as_mut() else {
            return vec![];
        };
        if !d.changed() {
            self.description = None;
            self.tell(Level::Info, "description unchanged: nothing sent");
            return vec![];
        }
        let bytes = d.input.text().len();
        if bytes > MAX_DESCRIPTION_BYTES {
            d.problem = Some(format!(
                "the description is {bytes} bytes, over Gordon's {MAX_DESCRIPTION_BYTES}"
            ));
            return vec![];
        }
        d.stage = Stage::Checking(request);
        d.problem = None;
        let id = d.task.id.clone();
        vec![Effect::Edits(EditsEffect::ReadDescription { id, request })]
    }

    /// The description read again for the check n: unchanged, or the
    /// text of a save whose answer was lost, the text is written;
    /// changed, the editor asks first.
    pub(crate) fn description_read(
        &mut self,
        n: u64,
        r: Result<Option<TaskDescription>, ApiError>,
    ) -> Vec<Effect> {
        let Some(d) = self
            .description
            .as_mut()
            .filter(|d| d.stage == Stage::Checking(n))
        else {
            return vec![];
        };
        d.stage = Stage::Editing;
        match r {
            Ok(Some(now)) if same(&now, &d.base) || d.landed(&now) => {
                d.base = now;
                return self.save_description();
            }
            Ok(Some(_)) => {
                d.problem = Some(CHANGED.into());
                let label = d.task.label.clone();
                self.confirm_on(OVERWRITE, label, Confirmed::OverwriteDescription);
            }
            Ok(None) => d.problem = Some("no such task".into()),
            Err(e) => {
                d.problem = Some(format!(
                    "cannot check Gordon's description ({e}): Ctrl+S tries again"
                ));
            }
        }
        vec![]
    }

    /// Writes the editor's text.
    pub(crate) fn save_description(&mut self) -> Vec<Effect> {
        let request = self.next_request();
        let Some(d) = self
            .description
            .as_mut()
            .filter(|d| d.stage == Stage::Editing)
        else {
            return vec![];
        };
        d.stage = Stage::Saving(request);
        d.problem = None;
        let (id, text) = (d.task.id.clone(), d.input.text().to_owned());
        vec![Effect::Edits(EditsEffect::SaveDescription {
            id,
            text,
            request,
        })]
    }

    /// The answer to the save n: the editor closes and the page shows
    /// what Gordon stored, or the editor stays with the reason.
    pub(crate) fn description_saved(&mut self, n: u64, r: Result<TaskDescription, ApiError>) {
        let Some(d) = self
            .description
            .as_mut()
            .filter(|d| d.stage == Stage::Saving(n))
        else {
            return;
        };
        let stored = match r {
            Ok(stored) => stored,
            Err(e) => {
                d.stage = Stage::Editing;
                if e.is_transient() {
                    d.sent = Some(d.input.text().to_owned());
                }
                d.problem = Some(if e.is_transient() {
                    format!("not saved: no answer from Gordon ({e}): Ctrl+S tries again")
                } else {
                    format!("refused: {e}")
                });
                return;
            }
        };
        let label = d.task.label.clone();
        self.description = None;
        if let Some(t) = self
            .task
            .as_mut()
            .and_then(|v| v.task.as_mut())
            .filter(|t| t.id == stored.id)
        {
            t.description = stored.description;
            t.description_format = stored.description_format;
        }
        self.tell(Level::Success, format!("description of {label} saved"));
    }
}

#[cfg(test)]
#[path = "description_test.rs"]
mod tests;
