//! The builds screen: the queues and builders as the `builds`
//! subscription last answered them, the selected build, its output
//! (`buildoutput`), and the cancels sent, each followed through
//! `cancelBuildOutcome` until the worker decided it.

use std::time::Duration;

use crate::api::ApiError;
use crate::api::infra::model::{Build, Builds, CancelBuildReceipt};
use crate::api::model::CommandOutcome;
use crate::stream::Status;
use crate::stream::builds::BuildsUpdate;

use super::buildoutput::OutputView;
use super::keymap::Action;
use super::notice::Level;
use super::ops::step;
use super::outbox::SentState;
use super::{App, Confirmed, Effect};

/// The states of a build a cancel fits: queued, waiting or running.
pub const CANCELLABLE: [&str; 3] = ["queued", "waiting", "running"];
/// How long after its receipt, then after each WAITING answer or lost
/// read, a cancel's outcome is read again (the web app's `CREATE_POLL_MS`).
pub const CANCEL_POLL_INTERVAL: Duration = Duration::from_secs(2);
/// The most outcome reads of one cancel, two minutes at the interval
/// (the web app's `CREATE_POLL_LIMIT_MS`).
pub const MAX_CANCEL_POLLS: u32 = 60;
/// The reason told of a refused or failed cancel Gordon gave none for.
pub const NO_REASON: &str = "no reason given";

/// The builds screen.
#[derive(Debug, Default)]
pub struct BuildsView {
    /// The subscription's last answer; None before its first.
    pub builds: Option<Builds>,
    /// Where the subscription stands.
    pub stream: Option<Status>,
    /// The subscription followed: an update of an older one is dropped.
    generation: u64,
    /// The selected build's index in `listed`.
    pub selected: usize,
    /// The output of the build opened, shown in the list's place.
    pub output: Option<OutputView>,
    /// The cancels sent and not decided yet.
    pub cancels: Vec<BuildCancel>,
}

/// A cancel sent and not decided yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildCancel {
    pub build: String,
    /// Its idempotency key: a retry after a lost answer sends it again.
    pub key: String,
    pub state: SentState,
}

/// Every build of b, queue by queue: the running one, the pending ones
/// in start order, then the finished ones, newest first.
pub fn listed(b: &Builds) -> Vec<&Build> {
    b.snapshot
        .queues
        .iter()
        .flat_map(|q| q.running.iter().chain(&q.pending).chain(&q.finished))
        .collect()
}

impl BuildsView {
    /// The selected build.
    pub fn selected_build(&self) -> Option<&Build> {
        listed(self.builds.as_ref()?).get(self.selected).copied()
    }

    /// The build id as the snapshot lists it.
    pub fn build(&self, id: &str) -> Option<&Build> {
        listed(self.builds.as_ref()?)
            .into_iter()
            .find(|b| b.id == id)
    }

    /// b shown, the selection kept on the same build when it is still
    /// listed.
    fn replace(&mut self, b: Builds) {
        let keep = self.selected_build().map(|x| x.id.clone());
        let all = listed(&b);
        self.selected = keep
            .and_then(|id| all.iter().position(|x| x.id == id))
            .unwrap_or_else(|| self.selected.min(all.len().saturating_sub(1)));
        self.builds = Some(b);
    }
}

impl App {
    /// Follows the builds subscription, the newest from now on.
    pub(crate) fn follow_builds(&mut self) -> Effect {
        let v = &mut self.ops.builds;
        v.generation += 1;
        v.stream = None;
        Effect::FollowBuilds(v.generation)
    }

    /// Ends the subscription: its updates still on their way are dropped.
    pub(crate) fn stop_builds(&mut self) -> Effect {
        self.ops.builds.generation += 1;
        Effect::StopBuilds
    }

    /// An update of the subscription g: an open output whose build now
    /// has its Task is read at once.
    pub(crate) fn builds_update(&mut self, g: u64, u: BuildsUpdate) -> Vec<Effect> {
        let v = &mut self.ops.builds;
        if g != v.generation {
            return vec![];
        }
        match u {
            BuildsUpdate::Builds(b) => {
                v.replace(b);
                return self.output_task_named().into_iter().collect();
            }
            BuildsUpdate::Status(s) => v.stream = Some(s),
        }
        vec![]
    }

    /// The builds screen's keys: the output's while it is open.
    pub(crate) fn builds_key(&mut self, action: Action) -> Vec<Effect> {
        if self.ops.builds.output.is_some() {
            return self.output_key(action);
        }
        let v = &mut self.ops.builds;
        let len = v.builds.as_ref().map_or(0, |b| listed(b).len());
        match action {
            Action::Down => v.selected = step(v.selected, len, 1),
            Action::Up => v.selected = step(v.selected, len, -1),
            Action::PageDown => v.selected = step(v.selected, len, super::keys::page()),
            Action::PageUp => v.selected = step(v.selected, len, -super::keys::page()),
            Action::First => v.selected = 0,
            Action::Last => v.selected = len.saturating_sub(1),
            Action::Open => return self.open_output(),
            Action::CancelBuild => {
                let id = v.selected_build().map(|b| b.id.clone());
                if let Some(id) = id {
                    self.ask_cancel(&id);
                }
            }
            _ => {}
        }
        vec![]
    }

    /// Asks before cancelling build id, unless it has ended.
    pub(crate) fn ask_cancel(&mut self, id: &str) {
        let Some(b) = self.ops.builds.build(id) else {
            self.tell(Level::Info, format!("build {id} is no longer listed"));
            return;
        };
        if !CANCELLABLE.contains(&b.state.as_str()) {
            let text = format!("build {id} is {}: nothing to cancel", b.state);
            self.tell(Level::Info, text);
            return;
        }
        let what = format!(
            "build {id} · {} · {} · {}",
            b.image, b.environment, b.reference
        );
        self.confirm_on("Cancel the build", what, Confirmed::CancelBuild(id.into()));
    }

    /// Sends the cancel of build id: one whose answer was lost goes again
    /// under its key, so it is decided once; one still on its way is not
    /// sent twice.
    pub(crate) fn send_cancel(&mut self, id: String) -> Vec<Effect> {
        let cancels = &mut self.ops.builds.cancels;
        let key = match cancels.iter_mut().find(|c| c.build == id) {
            Some(c) if c.state == SentState::Lost => {
                c.state = SentState::Sending;
                c.key.clone()
            }
            Some(_) => {
                let text = format!("the cancel of build {id} is already sent: waiting for Gordon");
                self.tell(Level::Info, text);
                return vec![];
            }
            None => {
                let key = (self.new_key)();
                cancels.push(BuildCancel {
                    build: id.clone(),
                    key: key.clone(),
                    state: SentState::Sending,
                });
                key
            }
        };
        self.tell(Level::Info, format!("cancelling build {id}…"));
        vec![Effect::CancelBuild { id, key }]
    }

    /// The answer to the cancel sent under key: stored, then followed;
    /// lost, kept for a retry under the same key; refused, dropped.
    pub(crate) fn cancel_sent(
        &mut self,
        key: &str,
        r: Result<CancelBuildReceipt, ApiError>,
    ) -> Vec<Effect> {
        let cancels = &mut self.ops.builds.cancels;
        let Some(i) = cancels.iter().position(|c| c.key == key) else {
            return vec![];
        };
        let id = cancels[i].build.clone();
        match r {
            Ok(receipt) => {
                cancels[i].state = SentState::Stored { polls: 0 };
                let verb = if receipt.duplicate {
                    "already stored"
                } else {
                    "stored"
                };
                let text =
                    format!("the cancel of build {id} {verb}: waiting for Gordon's decision");
                self.tell(Level::Info, text);
                vec![poll_cancel(key)]
            }
            Err(e) if e.is_transient() => {
                cancels[i].state = SentState::Lost;
                let text = format!(
                    "the cancel of build {id}: no answer from Gordon ({e}), it may or may not have arrived: cancel again to resend under the same key"
                );
                self.tell(Level::Error, text);
                vec![]
            }
            Err(e) => {
                cancels.remove(i);
                self.tell(
                    Level::Error,
                    format!("the cancel of build {id} refused: {e}"),
                );
                vec![]
            }
        }
    }

    /// The outcome read of the cancel sent under key: decided, it is told
    /// and dropped; waiting (or the read lost), read again until
    /// `MAX_CANCEL_POLLS`.
    pub(crate) fn cancel_outcome(
        &mut self,
        key: &str,
        r: Result<CommandOutcome, ApiError>,
    ) -> Vec<Effect> {
        let cancels = &mut self.ops.builds.cancels;
        let Some(i) = cancels.iter().position(|c| c.key == key) else {
            return vec![];
        };
        let SentState::Stored { polls } = cancels[i].state else {
            return vec![];
        };
        let id = cancels[i].build.clone();
        let decided = match r {
            Ok(o) => cancel_decision(&id, &o),
            Err(e) if e.is_transient() => None,
            Err(e) => Some((
                Level::Error,
                format!("cannot read what became of the cancel of build {id}: {e}"),
            )),
        };
        if let Some((level, text)) = decided {
            cancels.remove(i);
            self.tell(level, text);
            return vec![];
        }
        let polls = polls + 1;
        if polls >= MAX_CANCEL_POLLS {
            cancels.remove(i);
            let text = format!(
                "the cancel of build {id} is still pending: Gordon has not said yet what became of it"
            );
            self.tell(Level::Error, text);
            return vec![];
        }
        cancels[i].state = SentState::Stored { polls };
        vec![poll_cancel(key)]
    }
}

fn poll_cancel(key: &str) -> Effect {
    Effect::PollCancelBuild {
        key: key.to_owned(),
        after: CANCEL_POLL_INTERVAL,
    }
}

/// A decided cancel's notice, as the web app words it (`cancelText`);
/// None while it waits, or for a state this client does not know.
fn cancel_decision(id: &str, o: &CommandOutcome) -> Option<(Level, String)> {
    let reason = o
        .reason
        .as_deref()
        .filter(|r| !r.is_empty())
        .unwrap_or(NO_REASON);
    let told = match (o.state.as_str(), reason) {
        ("RECORDED", _) => (Level::Success, format!("build {id} cancelled")),
        ("REFUSED", "build-finished") => (Level::Info, format!("build {id} already finished")),
        ("REFUSED", "build-not-found") => (Level::Info, format!("build {id} not found")),
        ("REFUSED", "image-builds-off") => (
            Level::Info,
            format!("image builds are off: build {id} was not cancelled"),
        ),
        ("REFUSED", _) => (
            Level::Error,
            format!("the cancel of build {id} refused: {reason}"),
        ),
        ("FAILED", _) => (
            Level::Error,
            format!("could not cancel build {id}: {reason}"),
        ),
        _ => return None,
    };
    Some(told)
}

#[cfg(test)]
#[path = "builds_test.rs"]
mod tests;
