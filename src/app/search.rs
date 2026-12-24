//! The search screen: a query typed against every project's tasks
//! (`searchTasks`), read once the typing pauses; only the answer to the
//! query shown is applied. Enter opens the task chosen, or, for a query
//! that is a task id (`12`, `#12`), that task directly.

use std::time::Duration;

use crossterm::event::{KeyCode, KeyEvent};

use crate::api::ApiError;
use crate::api::model::TaskSummary;
use crate::api::ops::MAX_SEARCH_BYTES;

use super::keymap::Action;
use super::keys::{page, types_text};
use super::notice::Level;
use super::rows::{Row, Rows};
use super::{App, Effect, Screen};

/// How long typing pauses before the query is read (the web app's
/// search page waits as long).
pub const SEARCH_DEBOUNCE: Duration = Duration::from_millis(250);

/// The search screen's state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchView {
    pub query: String,
    /// The tasks found for `found_for`.
    pub rows: Rows,
    /// The query the rows were found for; None before any answer.
    pub found_for: Option<String>,
    /// Gordon found more tasks than the rows hold.
    pub cut: bool,
    /// Where the read of the query shown is.
    pub read: Read,
    /// The selection was moved since the rows were found: Enter opens
    /// the row chosen even for a query that is a task id.
    pub moved: bool,
    /// The number of the last edit: only its timer and its answer count.
    edit: u64,
    /// The list screen Esc goes back to.
    pub back: Option<Screen>,
}

/// Where the read of the last edit is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Read {
    /// Nothing to read: answered, failed, or a blank query.
    #[default]
    Idle,
    /// Waiting for the typing to pause, or for the return to the search.
    Due,
    /// Sent: its timer, or a return to the search, does not send it again.
    Sent,
}

/// The task id query names (`12`, `#12`), if it is one.
pub fn task_id(query: &str) -> Option<&str> {
    let q = query.trim();
    let q = q.strip_prefix('#').unwrap_or(q);
    (!q.is_empty() && q.bytes().all(|b| b.is_ascii_digit())).then_some(q)
}

impl SearchView {
    /// A read of the query shown is due or under way.
    pub fn pending(&self) -> bool {
        self.read != Read::Idle
    }

    /// The id Enter opens directly: the query's, unless a row was chosen.
    pub fn direct_id(&self) -> Option<&str> {
        task_id(&self.query).filter(|_| !self.moved)
    }
}

impl App {
    /// Opens a new search; Esc goes back to the list screen it was opened
    /// from (from a task page, the list that page goes back to).
    pub(crate) fn open_search(&mut self) -> Vec<Effect> {
        let back = match self.screen {
            Screen::Task if self.back == Screen::Search => self.search.back,
            Screen::Task => Some(self.back),
            s => Some(s),
        };
        self.search = SearchView {
            back,
            edit: self.next_request(),
            ..SearchView::default()
        };
        self.show(Screen::Search)
    }

    /// A key on the search screen.
    pub(crate) fn search_key(&mut self, action: Option<Action>, k: KeyEvent) -> Vec<Effect> {
        let s = &mut self.search;
        let delta = match action {
            Some(Action::Open) => return self.open_found(),
            Some(Action::Back) => {
                let back = s.back.unwrap_or(Screen::Inbox);
                return self.show(back);
            }
            Some(Action::Delete) if s.query.pop().is_some() => return self.edited(),
            Some(Action::Down) => 1,
            Some(Action::Up) => -1,
            Some(Action::PageDown) => page(),
            Some(Action::PageUp) => -page(),
            None => {
                return match k.code {
                    KeyCode::Char(c) if types_text(k.modifiers) => self.type_char(c),
                    _ => vec![],
                };
            }
            _ => return vec![],
        };
        if s.rows.task().is_some() {
            s.rows.step(delta);
            s.moved = true;
        }
        vec![]
    }

    /// Adds c to the query, unless the query would pass Gordon's bound.
    fn type_char(&mut self, c: char) -> Vec<Effect> {
        let q = &mut self.search.query;
        if format!("{q}{c}").trim().len() > MAX_SEARCH_BYTES {
            self.tell(
                Level::Info,
                format!("a search is at most {MAX_SEARCH_BYTES} bytes"),
            );
            return vec![];
        }
        q.push(c);
        self.edited()
    }

    /// The query changed: its read waits for the typing to pause, and an
    /// answer to an older query is dropped. A blank query finds nothing,
    /// unread.
    fn edited(&mut self) -> Vec<Effect> {
        let edit = self.next_request();
        let s = &mut self.search;
        s.edit = edit;
        if s.query.trim().is_empty() {
            s.read = Read::Idle;
            s.found_for = None;
            s.cut = false;
            s.moved = false;
            s.rows = Rows::default();
            return vec![];
        }
        s.read = Read::Due;
        vec![Effect::SearchTimer {
            edit,
            after: SEARCH_DEBOUNCE,
        }]
    }

    /// The typing paused after edit: reads the query, unless typed since
    /// or the search was left (it is read on its return).
    pub(crate) fn search_timer(&mut self, edit: u64) -> Vec<Effect> {
        if self.screen != Screen::Search || self.search.edit != edit {
            return vec![];
        }
        self.search_read()
    }

    /// The read of the query shown, if one is due and not sent yet.
    pub(crate) fn search_read(&mut self) -> Vec<Effect> {
        let s = &mut self.search;
        if s.read != Read::Due {
            return vec![];
        }
        s.read = Read::Sent;
        vec![Effect::Search {
            query: s.query.trim().to_owned(),
            edit: s.edit,
        }]
    }

    /// The answer to the read of edit, applied unless typed since (or a
    /// new search opened), and only while its read is pending.
    pub(crate) fn found(
        &mut self,
        edit: u64,
        r: Result<(Vec<TaskSummary>, bool), ApiError>,
    ) -> Vec<Effect> {
        if self.search.edit != edit || !self.search.pending() {
            return vec![];
        }
        self.search.read = Read::Idle;
        let Some((tasks, cut)) = self.ok(r) else {
            return vec![];
        };
        let s = &mut self.search;
        s.found_for = Some(s.query.trim().to_owned());
        s.cut = cut;
        s.moved = false;
        s.rows = Rows::default();
        s.rows.replace(tasks.into_iter().map(Row::Task).collect());
        vec![]
    }

    /// Opens the query's task id directly, else the task chosen.
    fn open_found(&mut self) -> Vec<Effect> {
        let id = self
            .search
            .direct_id()
            .map(str::to_owned)
            .or_else(|| self.search.rows.task().map(|t| t.id.clone()));
        id.map_or_else(Vec::new, |id| self.open_task(id))
    }
}

#[cfg(test)]
#[path = "search_test.rs"]
mod tests;
