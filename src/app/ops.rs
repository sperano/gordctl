//! The operations screens' state: the agents' pods and the accounts'
//! and GitHub's limits, read again while shown, and the poll that reads
//! them (and a build's output). The builds themselves come from their
//! subscription (`builds`).

use std::cell::Cell;
use std::time::Duration;

use crate::api::ApiError;
use crate::api::infra::model::{AccountLimit, GitHubRateLimit, Pods};

use super::builds::BuildsView;
use super::notice::Level;
use super::{App, Effect, Screen};

/// How often the pods are read again while shown (the web app's
/// `PODS_REFRESH_MS`).
pub const PODS_POLL: Duration = Duration::from_secs(10);
/// How often the limits are read again while shown (the web app's
/// header, every `REFRESH_MS`).
pub const LIMITS_POLL: Duration = Duration::from_secs(30);
/// The pods' status when the deployment names no namespace: the screen
/// is hidden.
pub const PODS_OFF: &str = "OFF";
/// What Enter on a pod without a task tells.
pub const NO_TASK: &str = "this pod works on no task";

/// The operations screens.
#[derive(Debug, Default)]
pub struct Ops {
    /// Whether the pods screen is offered: false once Gordon said its
    /// pods are off, None before it said.
    pub pods_on: Option<bool>,
    pub pods: PodsView,
    pub limits: LimitsView,
    pub builds: BuildsView,
    /// The poll under way: a timer of an older one is dropped, so a
    /// reload never starts a second chain of reads.
    pub(crate) poll: u64,
    /// The newest pods or limits read: an older answer is dropped.
    read: u64,
}

/// The pods screen: the pods last read and the selected one.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct PodsView {
    pub pods: Option<Pods>,
    pub selected: usize,
}

/// The limits screen: each read kept apart, so a failed one leaves the
/// other shown.
#[derive(Debug, Default, PartialEq)]
pub struct LimitsView {
    pub accounts: Option<Vec<AccountLimit>>,
    pub github: Option<Vec<GitHubRateLimit>>,
    /// Lines scrolled down.
    pub scroll: usize,
    /// The most it scrolls, as last drawn (written by the view).
    pub max: Cell<usize>,
}

/// index moved by delta within len items, stopping at either end.
pub(crate) fn step(index: usize, len: usize, delta: isize) -> usize {
    index
        .saturating_add_signed(delta)
        .min(len.saturating_sub(1))
}

impl App {
    /// Whether the pods screen is offered.
    pub fn pods_offered(&self) -> bool {
        self.ops.pods_on != Some(false)
    }

    /// A new poll: the timers of the older ones are dropped.
    pub(crate) fn next_poll(&mut self) -> u64 {
        self.ops.poll += 1;
        self.ops.poll
    }

    /// The pods read, the newest from now on.
    pub(crate) fn load_pods(&mut self) -> Effect {
        self.next_poll();
        self.ops.read = self.next_request();
        Effect::LoadPods(self.ops.read)
    }

    /// The limits read, the newest from now on.
    pub(crate) fn load_limits(&mut self) -> Effect {
        self.next_poll();
        self.ops.read = self.next_request();
        Effect::LoadLimits(self.ops.read)
    }

    /// The timer of the poll under way, for screen, unless another
    /// screen is shown.
    pub(crate) fn poll_timer(&self, screen: Screen, after: Duration) -> Vec<Effect> {
        if self.screen != screen {
            return vec![];
        }
        vec![Effect::PollTimer {
            poll: self.ops.poll,
            after,
        }]
    }

    /// The poll timer p fired: the screen shown is read again, unless a
    /// newer read started since.
    pub(crate) fn poll_fired(&mut self, p: u64) -> Vec<Effect> {
        if p != self.ops.poll {
            return vec![];
        }
        match self.screen {
            Screen::Pods => vec![self.load_pods()],
            Screen::Limits => vec![self.load_limits()],
            Screen::Builds => self.output_read().into_iter().collect(),
            Screen::Inbox
            | Screen::Board
            | Screen::Chats
            | Screen::Notifications
            | Screen::Task
            | Screen::Search => {
                vec![]
            }
        }
    }

    /// The answer to the startup's read of the pods' status. A failure
    /// is not told: the screen stays offered and its own read tells it.
    pub(crate) fn pods_status_read(&mut self, r: Result<String, ApiError>) {
        if let Ok(status) = r {
            self.ops.pods_on = Some(status != PODS_OFF);
        }
    }

    /// The answer to the pods read n.
    pub(crate) fn pods_read(&mut self, n: u64, r: Result<Pods, ApiError>) -> Vec<Effect> {
        if n != self.ops.read {
            return vec![];
        }
        if let Some(p) = self.ok(r) {
            if p.status == PODS_OFF {
                self.ops.pods_on = Some(false);
                self.ops.pods = PodsView::default();
                if self.screen == Screen::Pods {
                    self.tell(
                        Level::Info,
                        "this Gordon lists no pods: the pods screen is off",
                    );
                    return self.show(Screen::Inbox);
                }
                return vec![];
            }
            self.ops.pods_on = Some(true);
            let v = &mut self.ops.pods;
            v.selected = v.selected.min(p.pods.len().saturating_sub(1));
            v.pods = Some(p);
        }
        self.poll_timer(Screen::Pods, PODS_POLL)
    }

    /// The answer to the limits read n: the accounts' and GitHub's.
    pub(crate) fn limits_read(
        &mut self,
        n: u64,
        accounts: Result<Vec<AccountLimit>, ApiError>,
        github: Result<Vec<GitHubRateLimit>, ApiError>,
    ) -> Vec<Effect> {
        if n != self.ops.read {
            return vec![];
        }
        if let Some(a) = self.ok(accounts) {
            self.ops.limits.accounts = Some(a);
        }
        if let Some(g) = self.ok(github) {
            self.ops.limits.github = Some(g);
        }
        self.poll_timer(Screen::Limits, LIMITS_POLL)
    }

    /// The pods screen's keys.
    pub(crate) fn pods_key(&mut self, action: super::keymap::Action) -> Vec<Effect> {
        use super::keymap::Action;
        let v = &mut self.ops.pods;
        let len = v.pods.as_ref().map_or(0, |p| p.pods.len());
        match action {
            Action::Down => v.selected = step(v.selected, len, 1),
            Action::Up => v.selected = step(v.selected, len, -1),
            Action::PageDown => v.selected = step(v.selected, len, super::keys::page()),
            Action::PageUp => v.selected = step(v.selected, len, -super::keys::page()),
            Action::First => v.selected = 0,
            Action::Last => v.selected = len.saturating_sub(1),
            Action::Open => {
                let pod = v.pods.as_ref().and_then(|p| p.pods.get(v.selected));
                match pod.map(|p| p.task_id.clone()) {
                    Some(Some(id)) => return self.open_task(id),
                    Some(None) => self.tell(Level::Info, NO_TASK),
                    None => {}
                }
            }
            _ => {}
        }
        vec![]
    }

    /// The limits screen's keys.
    pub(crate) fn limits_key(&mut self, action: super::keymap::Action) {
        use super::keymap::Action;
        let v = &mut self.ops.limits;
        let max = v.max.get();
        let page = super::keys::page();
        v.scroll = match action {
            Action::Down => step(v.scroll, max + 1, 1),
            Action::Up => step(v.scroll, max + 1, -1),
            Action::PageDown => step(v.scroll, max + 1, page),
            Action::PageUp => step(v.scroll, max + 1, -page),
            Action::First => 0,
            Action::Last => max,
            _ => v.scroll,
        };
    }
}

#[cfg(test)]
#[path = "ops_test.rs"]
mod tests;
