//! The task page's state: the task read over GraphQL, then kept live by
//! its event stream (entries, the summary, the followed runs, the ask
//! drafts), the run pane and the reply box.

use std::cell::Cell;
use std::collections::{BTreeMap, HashSet};

use super::graph::GraphView;
use super::input::TextInput;
use super::output::Output;
use super::runs::RunList;
use crate::api::model::{Draft, RunEventData, Task, TaskSummary, TranscriptEntry};
use crate::stream::{Event, Status};

/// The mode the reply box opens in when the task takes it: the ask lane.
pub const DEFAULT_MODE: &str = "ASK";

/// Which part of the page the scroll keys move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Thread,
    Run,
    /// The details pane: its keys move the selection.
    Details,
}

/// The reply box.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Compose {
    /// The text and its cursor.
    pub input: TextInput,
    /// The index of the mode in the task's message modes.
    pub mode: usize,
    /// The idempotency key of the box's next new send, or of its last.
    pub key: String,
    /// Every text and mode sent since the box opened whose answer was lost,
    /// with its key: a retry of any of them reuses its key, so a send that
    /// may have been recorded is decided once; another text or mode takes
    /// a new key, so an edit is not dropped as a duplicate. A refusal
    /// drops its attempt.
    pub sent: Vec<Attempt>,
    /// A send in flight.
    pub sending: bool,
}

/// A send whose answer was lost: what was sent, under which key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attempt {
    pub text: String,
    pub mode: usize,
    pub key: String,
}

impl Compose {
    /// The key a send of text in mode goes under: the key of an earlier
    /// attempt of the same text and mode, else the box's key while no
    /// attempt took it, else a new one. The attempt is recorded.
    pub fn key_for(&mut self, text: &str, mode: usize, new_key: fn() -> String) -> String {
        if let Some(a) = self.sent.iter().find(|a| a.text == text && a.mode == mode) {
            self.key = a.key.clone();
            return self.key.clone();
        }
        if self.sent.iter().any(|a| a.key == self.key) {
            self.key = new_key();
        }
        self.sent.push(Attempt {
            text: text.to_owned(),
            mode,
            key: self.key.clone(),
        });
        self.key.clone()
    }

    /// The send under the box's key was refused: nothing was recorded, so
    /// its attempt is dropped and the next send takes a new key.
    pub fn refused(&mut self, new_key: fn() -> String) {
        let key = std::mem::replace(&mut self.key, new_key());
        self.sent.retain(|a| a.key != key);
    }
}

/// The page's runs read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RunsRead {
    Idle,
    /// Read under request; again: a run event came meanwhile, so one
    /// more read goes once it is answered.
    InFlight {
        request: u64,
        again: bool,
    },
}

/// One open task page.
#[derive(Debug, Clone, PartialEq)]
pub struct TaskView {
    /// The id the page was opened with (the board's, the inbox's).
    pub id: String,
    /// The page's generation: answers for an older page are dropped.
    pub generation: u64,
    pub task: Option<Task>,
    /// The summary the stream last sent, which supersedes the task's own
    /// fields.
    pub summary: Option<TaskSummary>,
    pub entries: Vec<TranscriptEntry>,
    seen: HashSet<String>,
    /// The transcript is longer than the pages read.
    pub truncated: bool,
    /// The task's runs and the one the run pane shows.
    pub runs: RunList,
    /// The output of the run shown.
    pub output: Option<Output>,
    /// The streams the task stream sent an event of since it was
    /// (re)opened: one it has not is sent from its first event.
    streamed: HashSet<String>,
    /// The number of the newest runs read applied: an older read's
    /// answer arriving after it is stale.
    runs_applied: u64,
    /// The runs read in flight: one at a time.
    runs_read: RunsRead,
    /// The run pane takes the whole page.
    pub expanded: bool,
    /// The run pane's search box, while it is open: its text.
    pub search: Option<String>,
    /// The asks' replies still streaming, by key.
    pub drafts: BTreeMap<String, Draft>,
    pub stream: Option<Status>,
    /// Lines the thread is scrolled up from its bottom: 0 follows the tail.
    pub thread_scroll: usize,
    /// The most lines the thread scrolls up, as last drawn (its lines
    /// past its height): the scroll keys stop there. Written by the view.
    pub thread_max: Cell<usize>,
    /// The read found no such task: the page shows that, not the task
    /// read before.
    pub gone: bool,
    pub focus: Focus,
    /// The details pane's selected item (`TaskView::detail_links`).
    pub details_selected: usize,
    pub compose: Option<Compose>,
    /// The subtasks' dependency view, shown in place of the panes while
    /// it is open.
    pub graph: Option<Box<GraphView>>,
}

impl TaskView {
    /// A page for task id, not read yet.
    pub fn new(id: String, generation: u64) -> Self {
        Self {
            id,
            generation,
            task: None,
            summary: None,
            entries: Vec::new(),
            seen: HashSet::new(),
            truncated: false,
            runs: RunList::default(),
            output: None,
            streamed: HashSet::new(),
            runs_applied: 0,
            runs_read: RunsRead::Idle,
            expanded: false,
            search: None,
            drafts: BTreeMap::new(),
            stream: None,
            thread_scroll: 0,
            thread_max: Cell::new(0),
            gone: false,
            focus: Focus::Thread,
            details_selected: 0,
            compose: None,
            graph: None,
        }
    }

    /// The task read: its transcript replaces the entries; the stream
    /// resumes after the last.
    pub fn loaded(&mut self, mut task: Task, truncated: bool) {
        self.entries.clear();
        self.seen.clear();
        for e in std::mem::take(&mut task.transcript.entries) {
            self.push_entry(e);
        }
        self.truncated = truncated;
        self.gone = false;
        self.runs.replace(
            std::mem::take(&mut task.runs),
            std::mem::take(&mut task.run_streams),
        );
        self.task = Some(task);
        self.sync_output();
        self.step_details(0);
    }

    /// The task stream is (re)opened from a transcript entry: it sends
    /// every followed run from its first event again.
    pub fn follow_started(&mut self) {
        self.streamed.clear();
    }

    /// Whether the runs are to be read now: not while a read is in
    /// flight, which marks one more read for its answer instead.
    pub fn runs_wanted(&mut self) -> bool {
        match &mut self.runs_read {
            RunsRead::Idle => true,
            RunsRead::InFlight { again, .. } => {
                *again = true;
                false
            }
        }
    }

    /// The runs read under request is sent.
    pub fn runs_requested(&mut self, request: u64) {
        self.runs_read = RunsRead::InFlight {
            request,
            again: false,
        };
    }

    /// The runs read under request is answered, whatever its result:
    /// whether one more read is due, a run event having come meanwhile.
    pub fn runs_answered(&mut self, request: u64) -> bool {
        match self.runs_read {
            RunsRead::InFlight { request: r, again } if r == request => {
                self.runs_read = RunsRead::Idle;
                again
            }
            _ => false,
        }
    }

    /// The runs read again by request, unless a newer read's answer
    /// came first.
    pub fn runs_read(&mut self, request: u64, runs: crate::api::model::TaskRuns) {
        if request <= self.runs_applied {
            return;
        }
        self.runs_applied = request;
        self.runs.replace(runs.runs, runs.run_streams);
        self.sync_output();
    }

    /// Makes the output the run list's selected stream's: a live one
    /// follows its tail (from the task stream when it has sent none of
    /// it yet), a finished one shows its start.
    pub fn sync_output(&mut self) {
        let Some(row) = self.runs.selected_row() else {
            self.output = None;
            self.close_run_pane_if_empty();
            return;
        };
        let Some(uid) = row.uid.clone() else { return };
        if self.output.as_ref().is_some_and(|o| o.uid == uid) {
            return;
        }
        let live = row.live();
        let streamed = live && !self.streamed.contains(&uid);
        self.output = Some(Output::new(uid, live, streamed));
        self.search = None;
    }

    /// Whether the page has a run pane: the task has runs.
    pub fn has_runs(&self) -> bool {
        !self.runs.rows.is_empty()
    }

    fn close_run_pane_if_empty(&mut self) {
        if !self.has_runs() {
            if self.focus == Focus::Run {
                self.focus = Focus::Thread;
            }
            self.expanded = false;
            self.search = None;
        }
    }

    /// The cursor the stream opens after: the last entry read.
    pub fn cursor(&self) -> Option<String> {
        self.entries.last().map(|e| e.id.clone())
    }

    /// Applies one stream event.
    pub fn apply(&mut self, event: Event) {
        match event {
            Event::Task(s) => self.summary = Some(s),
            Event::Entry(e) => self.push_entry(e),
            Event::Run(h) => self.run_header(h),
            Event::RunEvent(e) => self.run_event(&e),
            Event::Draft(d) => {
                self.drafts.insert(d.key.clone(), d);
            }
            Event::Reconnect | Event::Gone => {}
        }
    }

    /// Adds e unless it is there already; its reply's draft goes.
    fn push_entry(&mut self, e: TranscriptEntry) {
        if !self.seen.insert(e.id.clone()) {
            return;
        }
        if let Some(k) = &e.key {
            self.drafts.remove(k);
        }
        self.entries.push(e);
    }

    /// A stream's header: the run list follows it, and a new live run is
    /// shown unless the user chose another.
    fn run_header(&mut self, h: crate::api::model::RunStream) {
        self.runs.header(h);
        self.sync_output();
    }

    /// One event of a followed run: the output takes it when it is of
    /// the stream shown. Only listed streams are remembered as streamed,
    /// so the set stays within the list's bound.
    fn run_event(&mut self, e: &RunEventData) {
        if self.runs.stream(&e.task_uid).is_some() {
            self.streamed.insert(e.task_uid.clone());
        }
        let Some(o) = self.output.as_mut().filter(|o| o.uid == e.task_uid) else {
            return;
        };
        if let Ok(pos) = e.pos.parse::<u64>() {
            o.streamed(pos, &e.event);
        }
    }

    /// Scrolls the focused pane up by lines (down when negative), the
    /// thread within its content as last drawn.
    pub fn scroll_by(&mut self, lines: isize) {
        match (self.focus, self.output.as_mut()) {
            (Focus::Run, Some(o)) => {
                o.retry();
                if lines >= 0 {
                    o.scroll_up(lines.unsigned_abs());
                } else {
                    o.scroll_down(lines.unsigned_abs());
                }
            }
            (Focus::Run, None) => {}
            (Focus::Thread, _) => {
                self.thread_scroll = self
                    .thread_scroll
                    .saturating_add_signed(lines)
                    .min(self.thread_max.get());
            }
            (Focus::Details, _) => self.step_details(-lines),
        }
    }

    /// Follows the focused pane's tail again.
    pub fn scroll_to_tail(&mut self) {
        match (self.focus, self.output.as_mut()) {
            (Focus::Run, Some(o)) => {
                o.retry();
                o.jump_tail();
            }
            (Focus::Run, None) => {}
            (Focus::Thread, _) => self.thread_scroll = 0,
            (Focus::Details, _) => self.last_detail(),
        }
    }

    /// The modes the reply box offers: the task's.
    pub fn modes(&self) -> &[String] {
        self.task
            .as_ref()
            .map_or(&[], |t| t.message_modes.as_slice())
    }

    /// Opens the reply box: the draft kept for the task when there is
    /// one, else an empty box in the ask mode when the task takes it,
    /// else in its first mode. False when the task takes no message.
    pub fn open_compose(&mut self, key: String, draft: Option<Compose>) -> bool {
        if self.compose.is_some() {
            return true;
        }
        let modes = self.modes();
        if modes.is_empty() {
            return false;
        }
        let default = modes.iter().position(|m| m == DEFAULT_MODE).unwrap_or(0);
        let mut c = draft.unwrap_or_else(|| Compose {
            input: TextInput::default(),
            mode: default,
            key,
            sent: Vec::new(),
            sending: false,
        });
        // The task's modes changed since the draft was kept.
        if c.mode >= modes.len() {
            c.mode = default;
        }
        self.compose = Some(c);
        true
    }

    /// Closes the reply box, answering what is worth keeping of it: its
    /// text, mode and keys unless it is empty, and no send in flight (the
    /// answer to this page's send will not reach it; a retry reuses the
    /// key, so Gordon still decides the text once).
    pub fn take_draft(&mut self) -> Option<Compose> {
        let mut c = self.compose.take()?;
        c.sending = false;
        (!c.input.text().trim().is_empty()).then_some(c)
    }

    /// The reply box's mode.
    pub fn compose_mode(&self) -> Option<&str> {
        let c = self.compose.as_ref()?;
        self.modes().get(c.mode).map(String::as_str)
    }

    /// The next mode of the reply box.
    pub fn cycle_mode(&mut self) {
        let n = self.modes().len();
        if let Some(c) = self.compose.as_mut().filter(|_| n > 0) {
            c.mode = (c.mode + 1) % n;
        }
    }

    /// The live title, status and agent: the stream's summary over the read.
    pub fn header(&self) -> Option<(String, String, String, String)> {
        let t = self.task.as_ref()?;
        let (title, status, mode, agent) = match &self.summary {
            Some(s) => (&s.title, &s.status, &s.mode, &s.agent),
            None => (&t.title, &t.status, &t.mode, &t.agent),
        };
        Some((
            title.clone(),
            status.clone(),
            mode.clone(),
            agent.clone().unwrap_or_default(),
        ))
    }

    /// Whether the task read has subtasks or agent proposals, or is a
    /// proposal itself: what the subtask keys act on.
    pub fn has_subtasks(&self) -> bool {
        self.task.as_ref().is_some_and(|t| {
            !t.relations.subtasks.is_empty()
                || !t.agent_subtasks.proposals.is_empty()
                || t.own_proposal.is_some()
        })
    }

    /// The task's Gordon id once read.
    pub fn gordon_id(&self) -> Option<&str> {
        self.task.as_ref().map(|t| t.id.as_str())
    }
}

#[cfg(test)]
#[path = "thread_test.rs"]
mod tests;
