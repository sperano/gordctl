//! The task page's details pane: what can be selected in it (the pull
//! requests, the related tasks), and the keys that open them, go back
//! through the tasks visited, open a page in the browser or copy its link.

use super::notice::Level;
use super::thread::{Focus, TaskView};
use super::{App, Effect};
use crate::api::model::{Relations, TaskSummary};

/// What the details pane lets one select, in its order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Link {
    /// A pull request, by its URL.
    PullRequest(String),
    /// A related task, by its Gordon id.
    Task(String),
}

/// The related tasks by kind, in the pane's order, under their titles.
pub fn relation_groups(r: &Relations) -> [(&'static str, &[TaskSummary]); 5] {
    [
        ("Parents", &r.parents),
        ("Subtasks", &r.subtasks),
        ("Blocked by", &r.blocked_by),
        ("Blocking", &r.blocking),
        ("Related", &r.related),
    ]
}

impl TaskView {
    /// The pane's selectable items: the pull requests, then the related
    /// tasks by kind in `relation_groups` order.
    pub fn links(&self) -> Vec<Link> {
        let Some(t) = &self.task else {
            return vec![];
        };
        let prs = t
            .pull_requests
            .iter()
            .map(|p| Link::PullRequest(p.url.clone()));
        let tasks = relation_groups(&t.relations)
            .into_iter()
            .flat_map(|(_, tasks)| tasks)
            .map(|s| Link::Task(s.id.clone()));
        prs.chain(tasks).collect()
    }

    /// How many items the pane lets one select, without cloning them.
    pub fn link_count(&self) -> usize {
        self.task.as_ref().map_or(0, |t| {
            let tasks: usize = relation_groups(&t.relations)
                .iter()
                .map(|(_, tasks)| tasks.len())
                .sum();
            t.pull_requests.len() + tasks
        })
    }

    /// The selected item, when there is any.
    pub fn selected_link(&self) -> Option<Link> {
        self.links().into_iter().nth(self.details_selected)
    }

    /// Moves the selection by delta items, stopping at either end.
    pub fn step_details(&mut self, delta: isize) {
        let n = self.link_count();
        self.details_selected = self
            .details_selected
            .saturating_add_signed(delta)
            .min(n.saturating_sub(1));
    }

    /// Selects the last item.
    pub fn last_detail(&mut self) {
        self.details_selected = self.link_count().saturating_sub(1);
    }

    /// The next pane Tab focuses: the thread, the run while one is
    /// followed, the details.
    pub fn next_focus(&mut self) {
        self.focus = match self.focus {
            Focus::Thread if !self.runs.is_empty() => Focus::Run,
            Focus::Thread | Focus::Run => Focus::Details,
            Focus::Details => Focus::Thread,
        };
    }

    /// Focuses the details pane, or the thread again from it.
    pub fn toggle_details(&mut self) {
        self.focus = if self.focus == Focus::Details {
            Focus::Thread
        } else {
            Focus::Details
        };
    }
}

impl App {
    /// Opens the selected item while the details have the focus: a
    /// task's page (Esc comes back here), a pull request in the browser.
    pub(crate) fn open_selected(&mut self) -> Vec<Effect> {
        let Some(t) = self.task.as_ref().filter(|t| t.focus == Focus::Details) else {
            return vec![];
        };
        let here = t.gordon_id().unwrap_or(&t.id).to_owned();
        match t.selected_link() {
            Some(Link::Task(id)) => {
                self.visited.push(here);
                self.open_page(id)
            }
            Some(Link::PullRequest(url)) => self.browse(url),
            None => vec![],
        }
    }

    /// Goes back to the task visited before this one, else to the list
    /// the first was opened from.
    pub(crate) fn back_from_task(&mut self) -> Vec<Effect> {
        match self.visited.pop() {
            Some(id) => self.open_page(id),
            None => self.show(self.back),
        }
    }

    /// Opens the selected pull request in the browser, else the task's
    /// newest.
    pub(crate) fn open_pull_request(&mut self) -> Vec<Effect> {
        let Some(t) = &self.task else {
            return vec![];
        };
        let url = match t.selected_link() {
            Some(Link::PullRequest(url)) if t.focus == Focus::Details => Some(url),
            _ => t
                .task
                .as_ref()
                .and_then(|x| x.pull_requests.first())
                .map(|p| p.url.clone()),
        };
        match url {
            Some(url) => self.browse(url),
            None if t.task.is_some() => {
                self.tell(Level::Info, "this task has no pull request");
                vec![]
            }
            None => vec![],
        }
    }

    /// Opens the task's web page in the browser.
    pub(crate) fn open_web_page(&mut self) -> Vec<Effect> {
        self.task_link().map_or(vec![], |url| self.browse(url))
    }

    /// Copies the link of the task's web page.
    pub(crate) fn copy_link(&mut self) -> Vec<Effect> {
        let Some(url) = self.task_link() else {
            return vec![];
        };
        self.tell(Level::Success, format!("copied {url}"));
        vec![Effect::Copy(url)]
    }

    /// The web page of the task read, None (told when no web URL is
    /// set) without one.
    fn task_link(&mut self) -> Option<String> {
        let id = self.task.as_ref()?.gordon_id()?.to_owned();
        let Some(web) = &self.web else {
            self.tell(Level::Error, NO_WEB_URL);
            return None;
        };
        Some(web.task_page(&id))
    }

    fn browse(&mut self, url: String) -> Vec<Effect> {
        self.tell(Level::Info, format!("opening {url}"));
        vec![Effect::OpenUrl(url)]
    }

    /// The answer of the browser opening url.
    pub(crate) fn opened(&mut self, url: &str, r: Result<(), String>) {
        if let Err(e) = r {
            self.tell(Level::Error, format!("cannot open {url}: {e}"));
        }
    }
}

/// The notice of a web page asked for without the web app's URL.
pub const NO_WEB_URL: &str = "no web app URL: pass --web-url or set GORDON_WEB_URL";

#[cfg(test)]
#[path = "details_test.rs"]
mod tests;
