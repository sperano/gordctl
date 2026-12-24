//! The run pane's part of the app: choosing the run shown, reading its
//! output by pages as it is scrolled, its keys (fold, full screen,
//! search) and the search box.

use crossterm::event::{KeyCode, KeyEvent};

use super::keymap::Action;
use super::keys::types_text;
use super::notice::Level;
use super::picker::{Pick, Picker};
use super::thread::Focus;
use super::{App, Effect, Modal, Screen};
use crate::api::ApiError;
use crate::api::model::{RunEventPage, TaskRuns, TranscriptEntry};
use crate::stream::Event;

impl App {
    /// The read the run pane's output needs now, marked in flight.
    pub(crate) fn run_reads(&mut self) -> Vec<Effect> {
        if self.screen != Screen::Task {
            return vec![];
        }
        let Some(read) = self
            .task
            .as_ref()
            .and_then(|t| t.output.as_ref())
            .and_then(super::output::Output::want)
        else {
            return vec![];
        };
        let request = self.next_request();
        let Some(t) = self.task.as_mut() else {
            return vec![];
        };
        let Some(o) = t.output.as_mut() else {
            return vec![];
        };
        o.requested(request, read);
        vec![Effect::LoadRunEvents {
            generation: t.generation,
            uid: o.uid.clone(),
            after: read.after,
            request,
        }]
    }

    /// A run event entry on page g: it is shown and the runs read again,
    /// at most one read in flight (a burst of entries reads once more
    /// after it).
    pub(crate) fn run_event_entry(&mut self, g: u64, e: TranscriptEntry) -> Vec<Effect> {
        let Some(page) = self.page(g) else {
            return vec![];
        };
        page.apply(Event::Entry(e));
        if !page.runs_wanted() {
            return vec![];
        }
        self.load_runs(g)
    }

    /// The runs of page g read under a new request number.
    fn load_runs(&mut self, g: u64) -> Vec<Effect> {
        let request = self.next_request();
        let Some(page) = self.page(g) else {
            return vec![];
        };
        page.runs_requested(request);
        let id = page.gordon_id().unwrap_or(&page.id).to_string();
        vec![Effect::LoadRuns {
            id,
            generation: g,
            request,
        }]
    }

    /// The runs of page g read again by request; a run event that came
    /// while it was in flight reads them once more.
    pub(crate) fn runs_read(
        &mut self,
        g: u64,
        request: u64,
        r: Result<Option<TaskRuns>, ApiError>,
    ) -> Vec<Effect> {
        let Some(page) = self.page(g) else {
            return vec![];
        };
        let again = page.runs_answered(request);
        match r {
            Ok(Some(runs)) => page.runs_read(request, runs),
            // The task is gone: the stream tells it.
            Ok(None) => {}
            Err(e) => self.tell(Level::Error, format!("runs not read: {e}")),
        }
        if again { self.load_runs(g) } else { vec![] }
    }

    /// A page of stream uid's output for page g; an answer for a stream
    /// no longer shown, or a read dropped, changes nothing.
    pub(crate) fn run_events_read(
        &mut self,
        g: u64,
        uid: &str,
        request: u64,
        r: Result<RunEventPage, ApiError>,
    ) {
        let Some(page) = self.page(g) else { return };
        let Some(o) = page.output.as_mut().filter(|o| o.uid == uid) else {
            return;
        };
        let failed = r.as_ref().err().map(ToString::to_string);
        if o.answered(request, r.map_err(|e| e.to_string()))
            && let Some(e) = failed
        {
            self.tell(Level::Error, format!("run output not read: {e}"));
        }
    }

    /// The task page's keys of the run pane; None for a key it does not
    /// take.
    pub(crate) fn run_key(&mut self, action: Action) -> Option<Vec<Effect>> {
        match action {
            Action::Runs => self.pick_run(),
            Action::Fold => self.with_output(super::output::Output::toggle_fold),
            Action::First => self.with_output(|o| {
                o.retry();
                o.jump_start();
            }),
            Action::NextMatch | Action::PrevMatch => {
                let forward = action == Action::NextMatch;
                let found = self
                    .task
                    .as_mut()
                    .and_then(|t| t.output.as_mut())
                    .is_some_and(|o| o.next_match(forward));
                if !found {
                    self.tell(Level::Info, "no match");
                }
            }
            Action::Expand => {
                if let Some(t) = self.task.as_mut().filter(|t| t.has_runs()) {
                    t.expanded = !t.expanded;
                    t.focus = Focus::Run;
                }
            }
            Action::Find => {
                if let Some(t) = self.task.as_mut().filter(|t| t.output.is_some()) {
                    t.search = Some(String::new());
                }
            }
            _ => return None,
        }
        Some(vec![])
    }

    fn with_output(&mut self, f: impl FnOnce(&mut super::output::Output)) {
        if let Some(o) = self.task.as_mut().and_then(|t| t.output.as_mut()) {
            f(o);
        }
    }

    /// Opens the picker of the task's runs, on the run shown.
    fn pick_run(&mut self) {
        let Some(t) = self.task.as_ref() else { return };
        if !t.has_runs() {
            self.tell(Level::Info, "this task has no run");
            return;
        }
        let rows = &t.runs.rows;
        let items = rows.iter().map(super::runs::RunRow::label).collect();
        let uids: Vec<Option<String>> = rows.iter().map(|r| r.uid.clone()).collect();
        let at = uids
            .iter()
            .position(|u| u.is_some() && *u == t.runs.selected)
            .unwrap_or(0);
        let p = Picker::new("Runs".into(), items, false, at, Pick::Run(uids));
        self.modal = Some(Modal::Picker(p));
    }

    /// Shows the run of the picker's row whose stream is uid.
    pub(crate) fn choose_run(&mut self, uid: Option<String>) -> Vec<Effect> {
        let Some(t) = self.task.as_mut() else {
            return vec![];
        };
        let Some(uid) = uid else {
            self.tell(Level::Info, "Gordon holds no output of this run");
            return vec![];
        };
        t.runs.choose(uid);
        t.sync_output();
        t.focus = Focus::Run;
        vec![]
    }

    /// Whether the run pane's search box takes the keys.
    pub fn searching(&self) -> bool {
        self.screen == Screen::Task && self.task.as_ref().is_some_and(|t| t.search.is_some())
    }

    /// A key in the search box: Enter searches the output held, Esc
    /// closes the box, the search shown kept.
    pub(crate) fn run_search_key(&mut self, action: Option<Action>, k: KeyEvent) -> Vec<Effect> {
        let Some(t) = self.task.as_mut() else {
            return vec![];
        };
        let Some(text) = t.search.as_mut() else {
            return vec![];
        };
        match action {
            Some(Action::Close) => t.search = None,
            Some(Action::Delete) => {
                text.pop();
            }
            Some(Action::Choose) => {
                let text = t.search.take().unwrap_or_default();
                let found = t.output.as_mut().and_then(|o| o.search(&text));
                match found {
                    Some(0) => self.tell(Level::Info, format!("no match of “{}”", text.trim())),
                    Some(n) => self.tell(Level::Info, format!("{n} matching events held")),
                    None => {}
                }
            }
            None => {
                if let KeyCode::Char(c) = k.code
                    && types_text(k.modifiers)
                {
                    text.push(c);
                }
            }
            _ => {}
        }
        vec![]
    }
}

#[cfg(test)]
#[path = "runpane_test.rs"]
mod tests;
