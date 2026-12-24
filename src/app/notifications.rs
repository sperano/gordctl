//! The notifications: the unread count the tab bar shows on every
//! screen, the list that opens their tasks, the read marks, and the
//! alert of a new one. Only an id above the highest of an earlier read
//! alerts, so what was unread at start never does.

use crate::api::ApiError;
use crate::api::model::{Notification, Notifications};

use super::keymap::Action;
use super::keys::page;
use super::notice::Level;
use super::rows::status_label;
use super::{App, Effect, Screen};

/// The notifications screen and the count.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NotificationsView {
    /// How many are unread in all; None until the first read answers.
    pub unread: Option<u32>,
    pub items: Vec<Notification>,
    pub selected: Option<usize>,
    /// Whether the last read failed.
    pub failed: bool,
    /// The highest id a read listed: a later one above it alerts.
    high: Option<u64>,
    /// The task and the id it was last marked read up to, so one list
    /// marks it once, even when the mark fails.
    marked: Option<(String, String)>,
}

/// A notification's id as the number Gordon orders them by.
fn number(id: &str) -> Option<u64> {
    id.parse().ok()
}

/// The highest id of notifications, as Gordon wrote it.
fn highest<'a>(notifications: impl Iterator<Item = &'a Notification>) -> Option<&'a str> {
    notifications
        .filter_map(|n| number(&n.id).map(|v| (v, n.id.as_str())))
        .max_by_key(|(v, _)| *v)
        .map(|(_, id)| id)
}

/// The alert's text of the new notifications fresh.
pub fn alert_text(fresh: &[Notification]) -> Option<String> {
    match fresh {
        [] => None,
        [n] => Some(format!(
            "{}: {} ({})",
            status_label(&n.kind),
            n.title,
            n.project
        )),
        many => Some(format!("{} new notifications", many.len())),
    }
}

impl NotificationsView {
    /// The list read, the selection kept on the same notification when
    /// it is still listed; answers the ones above every earlier read
    /// (none on the first).
    fn replace(&mut self, list: Notifications) -> Vec<Notification> {
        let fresh = match self.high {
            None => vec![],
            Some(high) => list
                .items
                .iter()
                .filter(|n| number(&n.id).is_some_and(|v| v > high))
                .cloned()
                .collect(),
        };
        let top = list.items.iter().filter_map(|n| number(&n.id)).max();
        self.high = Some(self.high.unwrap_or(0).max(top.unwrap_or(0)));
        let keep = self.selected_item().map(|n| n.id.clone());
        self.unread = Some(list.unread);
        self.items = list.items;
        let at = keep.and_then(|id| self.items.iter().position(|n| n.id == id));
        self.selected = at.or(if self.items.is_empty() { None } else { Some(0) });
        fresh
    }

    /// The selected notification.
    pub fn selected_item(&self) -> Option<&Notification> {
        self.items.get(self.selected?)
    }

    /// Moves the selection by delta, stopping at either end.
    fn step(&mut self, delta: isize) {
        let Some(last) = self.items.len().checked_sub(1) else {
            return;
        };
        let at = self.selected.unwrap_or(0);
        self.selected = Some(at.saturating_add_signed(delta).min(last));
    }

    /// Whether a read has answered.
    pub fn loaded(&self) -> bool {
        self.unread.is_some()
    }
}

impl App {
    /// The notifications read, the newest from now on: numbered apart
    /// from the other reads, which its polling on every screen would
    /// otherwise renumber.
    pub(crate) fn load_notifications(&mut self) -> Effect {
        self.notifications_read += 1;
        Effect::LoadNotifications(self.notifications_read)
    }

    /// The answer to notifications read n: the list, an alert of the
    /// new ones, and the read mark of the task page shown.
    pub(crate) fn notifications_answered(
        &mut self,
        n: u64,
        r: Result<Notifications, ApiError>,
    ) -> Vec<Effect> {
        if n != self.notifications_read {
            return vec![];
        }
        self.notifications.failed = r.is_err();
        let Some(list) = self.ok(r) else {
            return vec![];
        };
        let fresh = self.notifications.replace(list);
        let mut fx: Vec<Effect> = alert_text(&fresh).map(Effect::Alert).into_iter().collect();
        fx.extend(self.mark_open_task());
        fx
    }

    /// Marks read the listed notifications of the task page shown, once
    /// for each list.
    pub(crate) fn mark_open_task(&mut self) -> Vec<Effect> {
        if self.screen != Screen::Task {
            return vec![];
        }
        let Some(t) = self.task.as_ref() else {
            return vec![];
        };
        let id = t.gordon_id().unwrap_or(&t.id).to_owned();
        let v = &mut self.notifications;
        let Some(up_to) = highest(v.items.iter().filter(|n| n.task == id)).map(str::to_owned)
        else {
            return vec![];
        };
        let key = (id, up_to);
        if v.marked.as_ref() == Some(&key) {
            return vec![];
        }
        let (task, up_to) = key.clone();
        v.marked = Some(key);
        vec![Effect::MarkRead {
            up_to,
            task: Some(task),
        }]
    }

    /// Marks read every notification up to the newest listed.
    fn mark_all(&mut self) -> Vec<Effect> {
        if let Some(up_to) = highest(self.notifications.items.iter()) {
            return vec![Effect::MarkRead {
                up_to: up_to.to_owned(),
                task: None,
            }];
        }
        self.tell(Level::Info, "nothing unread");
        vec![]
    }

    /// The answer to a read mark (of task, or of all for None): the
    /// list is read again for the count.
    pub(crate) fn notifications_marked(
        &mut self,
        task: Option<&str>,
        r: Result<i64, ApiError>,
    ) -> Vec<Effect> {
        let Some(n) = self.ok(r) else {
            return vec![];
        };
        if task.is_none() {
            self.tell(Level::Success, format!("{n} marked read"));
        }
        vec![self.load_notifications()]
    }

    /// A key on the notifications screen.
    pub(crate) fn notifications_key(&mut self, action: Action) -> Vec<Effect> {
        let v = &mut self.notifications;
        match action {
            Action::Down => v.step(1),
            Action::Up => v.step(-1),
            Action::PageDown => v.step(page()),
            Action::PageUp => v.step(-page()),
            Action::First => v.step(isize::MIN),
            Action::Last => v.step(isize::MAX),
            Action::Open => {
                if let Some(id) = v.selected_item().map(|n| n.task.clone()) {
                    return self.open_task(id);
                }
            }
            Action::MarkAllRead => return self.mark_all(),
            _ => {}
        }
        vec![]
    }
}

#[cfg(test)]
#[path = "notifications_test.rs"]
mod tests;
