//! The reply box's life beyond its keys: the drafts kept per task, a
//! paste, the external editor's answer.

use super::notice::Level;
use super::{App, Effect, Screen};

impl App {
    /// Opens the page's reply box, with the draft kept for its task.
    pub(crate) fn open_compose(&mut self, key: String) {
        let Some(t) = self.task.as_mut() else { return };
        let draft = t.gordon_id().and_then(|id| self.drafts.remove(id));
        if !t.open_compose(key, draft) {
            self.tell(Level::Info, "this task takes no message");
        }
    }

    /// Inserts pasted text into the snooze date prompt or the relation
    /// finder (their newlines as spaces), the description editor, the new
    /// task's entry or the open reply box: its newlines are text, never a
    /// send.
    pub fn paste(&mut self, text: &str) -> Vec<Effect> {
        if let Some(super::Modal::Prompt(p)) = self.modal.as_mut() {
            p.input.insert(&text.replace(['\r', '\n'], " "));
            p.error = None;
            return vec![];
        }
        if let Some(super::Modal::Finder(_)) = self.modal {
            return self.finder_paste(text);
        }
        if self.modal.is_some() {
            return vec![];
        }
        if self.description.is_some() {
            self.description_paste(text);
            return vec![];
        }
        if self.new_task.is_some() {
            return self.paste_new_task(text);
        }
        let open = self.screen == Screen::Task;
        if let Some(c) = self
            .task
            .as_mut()
            .and_then(|t| t.compose.as_mut())
            .filter(|c| open && !c.sending)
        {
            c.input.insert(text);
        }
        vec![]
    }

    /// The editor's answer: its text replaces the box's, or the box keeps
    /// its own and the failure is told.
    pub(crate) fn editor_answered(&mut self, g: u64, r: Result<String, String>) {
        let Some(c) = self.page(g).and_then(|p| p.compose.as_mut()) else {
            return;
        };
        match r {
            Ok(text) => c.input.set_text(&text),
            Err(e) => self.tell(Level::Error, format!("editor failed, text kept: {e}")),
        }
    }

    /// Keeps the open page's reply box, closing it, as its task's draft
    /// (or drops the draft when the box was emptied).
    pub(crate) fn stash_draft(&mut self) {
        let Some(t) = self.task.as_mut().filter(|t| t.compose.is_some()) else {
            return;
        };
        let Some(id) = t.gordon_id().map(str::to_owned) else {
            return;
        };
        match t.take_draft() {
            Some(c) => self.drafts.insert(id, c),
            None => self.drafts.remove(&id),
        };
    }
}

#[cfg(test)]
#[path = "compose_test.rs"]
mod tests;
