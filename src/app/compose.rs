//! The reply box's life beyond its keys: the drafts kept per task, a
//! paste, the external editor's answer.

use super::{App, Screen};

impl App {
    /// Opens the page's reply box, with the draft kept for its task.
    pub(crate) fn open_compose(&mut self, key: String) {
        let Some(t) = self.task.as_mut() else { return };
        let draft = t.gordon_id().and_then(|id| self.drafts.remove(id));
        if !t.open_compose(key, draft) {
            self.status = "this task takes no message".into();
        }
    }

    /// Inserts pasted text into the open reply box: its newlines are
    /// text, never a send.
    pub fn paste(&mut self, text: &str) {
        let open = self.screen == Screen::Task;
        if let Some(c) = self
            .task
            .as_mut()
            .and_then(|t| t.compose.as_mut())
            .filter(|c| open && !c.sending)
        {
            c.input.insert(text);
        }
    }

    /// The editor's answer: its text replaces the box's, or the box keeps
    /// its own and the failure is told.
    pub(crate) fn edited(&mut self, g: u64, r: Result<String, String>) {
        let Some(c) = self.page(g).and_then(|p| p.compose.as_mut()) else {
            return;
        };
        match r {
            Ok(text) => {
                c.input.set_text(&text);
                self.status.clear();
            }
            Err(e) => self.status = format!("editor failed, text kept: {e}"),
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
