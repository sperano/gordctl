//! A build's output on the builds screen: the stream Gordon stored from
//! the pods of the build's Kelos Task (`buildOutput`) and its events
//! (`runEvents`), read again while the stream runs, as the web app's
//! build output panel does.

use std::cell::Cell;
use std::collections::VecDeque;
use std::time::Duration;

use crate::api::ApiError;
use crate::api::infra::OutputRead;
use crate::api::infra::model::StoredEvent;
use crate::api::model::RunStream;
use crate::runevent::{self, Kind, Line};

use super::builds::CANCELLABLE;
use super::keymap::Action;
use super::notice::Level;
use super::ops::step;
use super::{App, Effect, Screen};

/// How often an open output whose stream runs is read again (the web
/// app's `OUTPUT_POLL_MS`).
pub const OUTPUT_POLL: Duration = Duration::from_secs(3);
/// The most lines held: the oldest are dropped past it.
pub const MAX_OUTPUT_LINES: usize = 5000;
/// The line of an event this client cannot read.
pub const UNREADABLE: &str = "[an event this client cannot read]";

/// One build's output.
#[derive(Debug, Default)]
pub struct OutputView {
    /// The build's id.
    pub build: String,
    /// Its Kelos Task, which the output is read by; None before the
    /// build started one.
    pub task_name: Option<String>,
    /// The stream's header as last read; None while Gordon holds none.
    pub stream: Option<RunStream>,
    /// Whether a read answered yet.
    pub loaded: bool,
    pub lines: VecDeque<Line>,
    /// The oldest lines dropped past `MAX_OUTPUT_LINES`.
    pub dropped: usize,
    /// Lines scrolled up from the tail.
    pub scroll: usize,
    /// The most it scrolls, as last drawn (written by the view).
    pub max: Cell<usize>,
    /// The position of the last event held.
    after: Option<String>,
    /// The newest read: an older answer is dropped.
    read: u64,
}

impl OutputView {
    /// The stream held and the position to read after, for a read.
    fn held(&self) -> Option<(String, String)> {
        let uid = self.stream.as_ref()?.task_uid.clone();
        Some((uid, self.after.clone()?))
    }

    /// Takes the events read: a stream of another Task UID (a Task of that
    /// name made again) starts over.
    fn take(&mut self, o: OutputRead) {
        let same = self
            .stream
            .as_ref()
            .is_some_and(|s| s.task_uid == o.stream.task_uid);
        if !same {
            self.lines.clear();
            self.dropped = 0;
            self.after = None;
        }
        if let Some(last) = o.events.last() {
            self.after = Some(last.pos.clone());
        }
        self.lines.extend(o.events.iter().filter_map(event_line));
        let over = self.lines.len().saturating_sub(MAX_OUTPUT_LINES);
        self.lines.drain(..over);
        self.dropped += over;
        self.stream = Some(o.stream);
    }
}

/// The line of a stored event; None for one the pane leaves out.
fn event_line(e: &StoredEvent) -> Option<Line> {
    match serde_json::from_str(&e.event) {
        Ok(v) => runevent::line(&v),
        Err(_) => Some(Line {
            kind: Kind::Failure,
            text: UNREADABLE.into(),
            detail: None,
        }),
    }
}

impl App {
    /// Opens the selected build's output.
    pub(crate) fn open_output(&mut self) -> Vec<Effect> {
        let Some(b) = self.ops.builds.selected_build() else {
            return vec![];
        };
        self.ops.builds.output = Some(OutputView {
            build: b.id.clone(),
            task_name: b.task_name.clone(),
            ..OutputView::default()
        });
        self.output_read().into_iter().collect()
    }

    /// The read of the open output, the newest from now on; None without
    /// an output open or a Task to read it by.
    pub(crate) fn output_read(&mut self) -> Option<Effect> {
        let name = self.ops.builds.output.as_ref()?.task_name.clone()?;
        self.next_poll();
        let read = self.next_request();
        let o = self.ops.builds.output.as_mut()?;
        o.read = read;
        Some(Effect::LoadBuildOutput {
            name,
            held: o.held(),
            read,
        })
    }

    /// The read of the open output once its build got the Task it lacked
    /// when opened; None while it has none, or already had one.
    pub(crate) fn output_task_named(&mut self) -> Option<Effect> {
        let o = self.ops.builds.output.as_ref()?;
        if o.task_name.is_some() {
            return None;
        }
        let name = self.ops.builds.build(&o.build)?.task_name.clone()?;
        self.ops.builds.output.as_mut()?.task_name = Some(name);
        self.output_read()
    }

    /// Whether the open output's build may still write: a stream not
    /// ended, or none yet of a build still live.
    fn output_runs(&self) -> bool {
        let Some(o) = &self.ops.builds.output else {
            return false;
        };
        match &o.stream {
            Some(s) => s.ended.is_empty(),
            None => self
                .ops
                .builds
                .build(&o.build)
                .is_some_and(|b| CANCELLABLE.contains(&b.state.as_str())),
        }
    }

    /// The answer to the output read n: the events taken, then read on
    /// at once while more are stored, else again after `OUTPUT_POLL`
    /// while the stream runs.
    pub(crate) fn output_answer(
        &mut self,
        n: u64,
        r: Result<Option<OutputRead>, ApiError>,
    ) -> Vec<Effect> {
        let Some(o) = self.ops.builds.output.as_mut().filter(|o| o.read == n) else {
            return vec![];
        };
        let more = match r {
            Ok(None) => {
                o.loaded = true;
                o.stream = None;
                false
            }
            Ok(Some(read)) => {
                o.loaded = true;
                let more = read.more;
                o.take(read);
                more
            }
            Err(e) => {
                let transient = e.is_transient();
                self.tell(Level::Error, format!("the build's output: {e}"));
                if !transient {
                    return vec![];
                }
                return self.poll_timer(Screen::Builds, OUTPUT_POLL);
            }
        };
        if more {
            return self.output_read().into_iter().collect();
        }
        if self.output_runs() {
            return self.poll_timer(Screen::Builds, OUTPUT_POLL);
        }
        vec![]
    }

    /// The output's keys.
    pub(crate) fn output_key(&mut self, action: Action) -> Vec<Effect> {
        let Some(o) = self.ops.builds.output.as_mut() else {
            return vec![];
        };
        let max = o.max.get();
        let page = super::keys::page();
        match action {
            Action::Up => o.scroll = step(o.scroll, max + 1, 1),
            Action::Down => o.scroll = step(o.scroll, max + 1, -1),
            Action::PageUp => o.scroll = step(o.scroll, max + 1, page),
            Action::PageDown => o.scroll = step(o.scroll, max + 1, -page),
            Action::First => o.scroll = max,
            Action::Last => o.scroll = 0,
            Action::Back => {
                self.ops.builds.output = None;
                self.next_poll();
            }
            Action::CancelBuild => {
                let id = o.build.clone();
                self.ask_cancel(&id);
            }
            _ => {}
        }
        vec![]
    }
}

#[cfg(test)]
#[path = "buildoutput_test.rs"]
mod tests;
