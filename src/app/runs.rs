//! The task's runs as the run pane lists them: each stored stream (a
//! run's generation or retry) with its run's family, agent and state and
//! how it ended, newest first, and which one the pane shows.

use crate::api::model::{Run, RunEnd, RunStream};
use crate::text::short_time;

/// The most streams kept: Gordon lists a task's 100 most recent.
pub const MAX_STREAMS: usize = 100;
/// The characters of a head SHA a row shows (the web app's `SHORT_SHA`).
pub const SHORT_SHA: usize = 8;
const SECONDS_PER_MINUTE: u64 = 60;

/// One row of the run list: a stream with its run, or a run that has
/// no stored stream (uid None).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunRow {
    pub uid: Option<String>,
    pub name: String,
    pub family: String,
    pub agent: Option<String>,
    pub state: String,
    /// The stream's end (run_finished, ...), empty while it is followed.
    pub ended: String,
    pub end: Option<RunEnd>,
    pub created_at: String,
}

impl RunRow {
    /// Whether its stream is still followed: no end recorded yet.
    pub fn live(&self) -> bool {
        self.uid.is_some() && self.ended.is_empty()
    }

    /// The row as the run picker lists it: name, family, agent, state,
    /// how it ended and when its stream started.
    pub fn label(&self) -> String {
        let mut parts = vec![self.name.clone()];
        if !self.family.is_empty() {
            parts.push(self.family.clone());
        }
        parts.extend(self.agent.clone());
        parts.push(self.state_label());
        parts.extend(self.end.as_ref().map(end_text).filter(|t| !t.is_empty()));
        if !self.created_at.is_empty() {
            parts.push(short_time(&self.created_at));
        }
        parts.join(" · ")
    }

    /// Its state in words: live, how its stream ended, or the run's state
    /// and phase.
    pub fn state_label(&self) -> String {
        if self.uid.is_none() {
            return format!("{} (no stored output)", self.run_state());
        }
        if self.ended.is_empty() {
            return "live".into();
        }
        let ended = self.ended.replace('_', " ");
        match self.end.as_ref() {
            Some(e) => format!("{ended}: {}", e.phase),
            None => ended,
        }
    }

    fn run_state(&self) -> String {
        match &self.end {
            Some(e) => format!("{}: {}", self.state, e.phase),
            None => self.state.clone(),
        }
    }
}

/// How a run ended in words: its exit, its duration and its head (the
/// web app's `runEndText`); empty when none is known.
pub fn end_text(end: &RunEnd) -> String {
    let mut parts = Vec::new();
    match (end.exit_code, &end.reason) {
        (Some(code), Some(r)) => parts.push(format!("exit {code} ({r})")),
        (Some(code), None) => parts.push(format!("exit {code}")),
        (None, Some(r)) => parts.push(r.clone()),
        (None, None) => {}
    }
    if let Some(s) = end.duration_seconds.and_then(|s| u64::try_from(s).ok()) {
        parts.push(duration(s));
    }
    if let Some(sha) = &end.head_sha {
        parts.push(format!(
            "on {}",
            sha.chars().take(SHORT_SHA).collect::<String>()
        ));
    }
    parts.join(" · ")
}

/// seconds as `42 s` or `12 min 03 s`.
pub fn duration(seconds: u64) -> String {
    if seconds < SECONDS_PER_MINUTE {
        return format!("{seconds} s");
    }
    let (m, s) = (seconds / SECONDS_PER_MINUTE, seconds % SECONDS_PER_MINUTE);
    format!("{m} min {s:02} s")
}

/// The run list: the runs and streams read, the rows built from them
/// and the stream shown.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunList {
    runs: Vec<Run>,
    /// Oldest first, as Gordon lists them.
    streams: Vec<RunStream>,
    pub rows: Vec<RunRow>,
    /// The uid of the stream shown.
    pub selected: Option<String>,
    /// The user chose the stream: a new live one does not replace it.
    pub chosen: bool,
}

impl RunList {
    /// Replaces the runs and streams (a task read), keeping the headers
    /// the event stream sent of live streams the read does not list (yet).
    pub fn replace(&mut self, runs: Vec<Run>, streams: Vec<RunStream>) {
        let extra: Vec<RunStream> = self
            .streams
            .drain(..)
            .filter(|h| h.ended.is_empty())
            .filter(|h| !streams.iter().any(|s| s.task_uid == h.task_uid))
            .collect();
        self.runs = runs;
        self.streams = streams;
        self.streams.extend(extra);
        self.rebuild();
    }

    /// A stream's header from the event stream: added, or replacing the
    /// one held.
    pub fn header(&mut self, h: RunStream) {
        match self.streams.iter_mut().find(|s| s.task_uid == h.task_uid) {
            Some(s) => *s = h,
            None => self.streams.push(h),
        }
        if self.streams.len() > MAX_STREAMS {
            let over = self.streams.len() - MAX_STREAMS;
            self.streams.drain(..over);
        }
        self.rebuild();
    }

    /// The header held of stream uid.
    pub fn stream(&self, uid: &str) -> Option<&RunStream> {
        self.streams.iter().find(|s| s.task_uid == uid)
    }

    /// The row of the stream shown.
    pub fn selected_row(&self) -> Option<&RunRow> {
        let uid = self.selected.as_deref()?;
        self.rows.iter().find(|r| r.uid.as_deref() == Some(uid))
    }

    /// Shows stream uid, the user's choice from now on.
    pub fn choose(&mut self, uid: String) {
        self.selected = Some(uid);
        self.chosen = true;
    }

    fn rebuild(&mut self) {
        self.rows = rows(&self.runs, &self.streams);
        let kept = self
            .selected
            .as_ref()
            .is_some_and(|u| self.rows.iter().any(|r| r.uid.as_ref() == Some(u)));
        if !self.chosen || !kept {
            self.chosen &= kept;
            self.selected = default_selection(&self.rows);
        }
    }
}

/// The stream shown by default: the newest live one, else the newest.
fn default_selection(rows: &[RunRow]) -> Option<String> {
    rows.iter()
        .find(|r| r.live())
        .or_else(|| rows.iter().find(|r| r.uid.is_some()))
        .and_then(|r| r.uid.clone())
}

/// The rows of runs (newest first) and streams (oldest first): the
/// streams no listed run names first (a run started since the read),
/// then each run's streams, newest first, or the run alone without one.
/// A run's end is its current generation's: only its newest stream
/// tells it.
pub fn rows(runs: &[Run], streams: &[RunStream]) -> Vec<RunRow> {
    let mut out: Vec<RunRow> = streams
        .iter()
        .rev()
        .filter(|s| !runs.iter().any(|r| r.name == s.run_name))
        .map(|s| stream_row(None, s, false))
        .collect();
    for run in runs {
        let before = out.len();
        out.extend(
            streams
                .iter()
                .rev()
                .filter(|s| s.run_name == run.name)
                .enumerate()
                .map(|(i, s)| stream_row(Some(run), s, i == 0)),
        );
        if out.len() == before {
            out.push(RunRow {
                uid: None,
                name: run.name.clone(),
                family: run.family.clone(),
                agent: run.agent.clone(),
                state: run.state.clone(),
                ended: String::new(),
                end: run.end.clone(),
                created_at: run.created_at.clone(),
            });
        }
    }
    out
}

/// The row of stream s of run; newest says it is the run's newest
/// stream, the one its end tells of.
fn stream_row(run: Option<&Run>, s: &RunStream, newest: bool) -> RunRow {
    RunRow {
        uid: Some(s.task_uid.clone()),
        name: s.run_name.clone(),
        family: run.map(|r| r.family.clone()).unwrap_or_default(),
        agent: run.and_then(|r| r.agent.clone()),
        state: run.map(|r| r.state.clone()).unwrap_or_default(),
        ended: s.ended.clone(),
        end: run
            .and_then(|r| r.end.clone())
            .filter(|_| newest && !s.ended.is_empty()),
        created_at: s.created_at.clone(),
    }
}

#[cfg(test)]
#[path = "runs_test.rs"]
mod tests;
