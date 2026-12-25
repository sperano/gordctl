//! The inbox's and the board's filter: a line of terms narrowing the
//! tasks loaded, without reading anything. A plain word is matched in the
//! title (or is the task's id); `+project`, `@agent`, `#tag` and
//! `status:<status>` keep the tasks with that field. Several values of
//! one field keep a task with any of them; the fields and the words must
//! all match. Case is ignored.

use crossterm::event::{KeyCode, KeyEvent};

use crate::api::model::TaskSummary;

use super::keymap::Action;
use super::keys::types_text;
use super::rows::{Row, Rows};
use super::{App, Screen};

/// The prefix of a project term.
const PROJECT: char = '+';
/// The prefix of an agent term.
const AGENT: char = '@';
/// The prefix of a tag term.
const TAG: char = '#';
/// The prefix of a status term.
const STATUS: &str = "status:";

/// What the filter syntax looks like, for an empty filter line.
pub const SYNTAX: &str = "words +project @agent #tag status:review";

/// A filter line, parsed: every value lowercased.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    pub words: Vec<String>,
    pub projects: Vec<String>,
    pub agents: Vec<String>,
    pub tags: Vec<String>,
    /// Statuses as Gordon names them (`waiting_on_you`), lowercased.
    pub statuses: Vec<String>,
}

impl Filter {
    /// line's terms; a bare prefix (`+` while typing) is no term.
    pub fn parse(line: &str) -> Self {
        let mut f = Self::default();
        for term in line.split_whitespace().map(str::to_lowercase) {
            let (list, value) = if let Some(v) = term.strip_prefix(STATUS) {
                (&mut f.statuses, v.replace(['-', ' '], "_"))
            } else if let Some(v) = term.strip_prefix(PROJECT) {
                (&mut f.projects, v.to_owned())
            } else if let Some(v) = term.strip_prefix(AGENT) {
                (&mut f.agents, v.to_owned())
            } else if let Some(v) = term.strip_prefix(TAG) {
                (&mut f.tags, v.to_owned())
            } else {
                (&mut f.words, term.clone())
            };
            if !value.is_empty() {
                list.push(value);
            }
        }
        f
    }

    /// Whether the filter keeps every task.
    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
            && self.projects.is_empty()
            && self.agents.is_empty()
            && self.tags.is_empty()
            && self.statuses.is_empty()
    }

    /// Whether the filter keeps t.
    pub fn matches(&self, t: &TaskSummary) -> bool {
        let title = t.title.to_lowercase();
        let agent = t.agent.as_deref().unwrap_or_default().to_lowercase();
        let tags: Vec<String> = t.tags.iter().map(|g| g.name.to_lowercase()).collect();
        self.words
            .iter()
            .all(|w| title.contains(w.as_str()) || t.id == *w)
            && any_or_none(&self.projects, |p| t.project.eq_ignore_ascii_case(p))
            && any_or_none(&self.agents, |a| agent == *a)
            && any_or_none(&self.tags, |g| tags.iter().any(|x| x == g))
            && any_or_none(&self.statuses, |s| t.status.eq_ignore_ascii_case(s))
    }
}

/// Whether no value is asked for, or one of values holds.
fn any_or_none(values: &[String], holds: impl Fn(&str) -> bool) -> bool {
    values.is_empty() || values.iter().any(|v| holds(v))
}

/// A list's filter: its line, the line being edited, and every row
/// loaded, which the filter narrows into the rows shown.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListFilter {
    pub line: String,
    /// The line before the edit under way, which Esc puts back; None
    /// while no edit is under way.
    pub editing: Option<String>,
    filter: Filter,
    loaded: Vec<Row>,
}

impl ListFilter {
    /// Whether the filter narrows the list.
    pub fn active(&self) -> bool {
        !self.filter.is_empty()
    }

    /// The tasks loaded, kept or not.
    pub fn loaded(&self) -> usize {
        self.loaded
            .iter()
            .filter(|r| matches!(r, Row::Task(_)))
            .count()
    }

    /// Takes rows as the list loaded, and shows what the filter keeps.
    pub fn load(&mut self, rows: Vec<Row>, shown: &mut Rows) {
        self.loaded = rows;
        shown.replace(self.narrowed());
    }

    /// Forgets the rows loaded (the board switched project).
    pub fn clear_loaded(&mut self) {
        self.loaded.clear();
    }

    /// Sets the line, and shows what it keeps.
    pub fn set(&mut self, line: String, shown: &mut Rows) {
        self.filter = Filter::parse(&line);
        self.line = line;
        shown.replace(self.narrowed());
    }

    /// The loaded rows the filter keeps: each section's header with its
    /// count of the tasks kept (its total while no filter is set), a
    /// section left with none dropped.
    fn narrowed(&self) -> Vec<Row> {
        if !self.active() {
            return self.loaded.clone();
        }
        let mut out = Vec::new();
        let mut title: Option<&str> = None;
        let mut header = 0;
        for row in &self.loaded {
            match row {
                Row::Header(t, _) => title = Some(t),
                Row::Task(t) if self.filter.matches(t) => {
                    if let Some(t) = title.take() {
                        header = out.len();
                        out.push(Row::Header(t.to_owned(), 0));
                    }
                    if let Some(Row::Header(_, n)) = out.get_mut(header) {
                        *n += 1;
                    }
                    out.push(row.clone());
                }
                Row::Task(_) => {}
            }
        }
        out
    }
}

impl App {
    /// The filter of the list shown, with its rows.
    fn list_filter(&mut self) -> Option<(&mut ListFilter, &mut Rows)> {
        match self.screen {
            Screen::Inbox => Some((&mut self.inbox_filter, &mut self.inbox)),
            Screen::Board => Some((&mut self.board.filter, &mut self.board.rows)),
            Screen::Chats
            | Screen::Notifications
            | Screen::Task
            | Screen::Search
            | Screen::Builds
            | Screen::Pods
            | Screen::Limits => None,
        }
    }

    /// The filter of the list shown, if any.
    pub fn shown_filter(&self) -> Option<&ListFilter> {
        match self.screen {
            Screen::Inbox => Some(&self.inbox_filter),
            Screen::Board => Some(&self.board.filter),
            Screen::Chats
            | Screen::Notifications
            | Screen::Task
            | Screen::Search
            | Screen::Builds
            | Screen::Pods
            | Screen::Limits => None,
        }
    }

    /// Whether the filter line of the list shown takes the keys.
    pub fn filtering(&self) -> bool {
        self.shown_filter().is_some_and(|f| f.editing.is_some())
    }

    /// Opens the edit of the list's filter line.
    pub(crate) fn edit_filter(&mut self) {
        if let Some((f, _)) = self.list_filter() {
            f.editing = Some(f.line.clone());
        }
    }

    /// Sets the list's filter line, narrowing the list at once.
    pub(crate) fn set_filter(&mut self, line: String) {
        if let Some((f, rows)) = self.list_filter() {
            f.set(line, rows);
        }
    }

    /// A key on the filter line: each edit narrows the list as typed;
    /// Enter keeps the line, Esc puts back the line the edit started
    /// from.
    pub(crate) fn filter_key(&mut self, action: Option<Action>, k: KeyEvent) {
        let Some((f, rows)) = self.list_filter() else {
            return;
        };
        let mut line = f.line.clone();
        match action {
            Some(Action::Keep) => f.editing = None,
            Some(Action::Close) => {
                let before = f.editing.take().unwrap_or_default();
                f.set(before, rows);
            }
            Some(Action::Delete) => {
                line.pop();
                f.set(line, rows);
            }
            None => {
                if let KeyCode::Char(c) = k.code
                    && types_text(k.modifiers)
                {
                    line.push(c);
                    f.set(line, rows);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
#[path = "filter_test.rs"]
mod tests;
