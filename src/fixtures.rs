//! Values the tests build their pages from.

use crate::api::model::{ProjectEntry, Task, TaskSummary, TranscriptEntry, TranscriptPage};
use crate::app::notice::Level;
use crate::app::{App, Effect, Msg};

pub const TOKEN: &str = "gordon_pat_abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQ";

pub fn summary(id: &str, title: &str) -> TaskSummary {
    TaskSummary {
        id: id.into(),
        project: "gordon".into(),
        title: title.into(),
        status: "WAITING_ON_YOU".into(),
        mode: "DO".into(),
        agent: Some("claude-opus".into()),
        updated_at: "2026-12-23T10:00:00Z".into(),
        priority: None,
        tags: vec![],
        open_blockers: 0,
    }
}

/// A project with the owner's marks.
pub fn project(name: &str, favorite: bool, archived: bool) -> ProjectEntry {
    ProjectEntry {
        name: name.into(),
        favorite,
        archived,
    }
}

/// Unmarked projects of names.
pub fn projects(names: &[&str]) -> Vec<ProjectEntry> {
    names.iter().map(|n| project(n, false, false)).collect()
}

pub fn entry(id: &str, kind: &str, body: &str, key: Option<&str>) -> TranscriptEntry {
    TranscriptEntry {
        id: id.into(),
        at: "2026-12-23T10:00:00Z".into(),
        source: "gordon".into(),
        kind: kind.into(),
        author: "owner".into(),
        detail: String::new(),
        reference: String::new(),
        body: body.into(),
        key: key.map(str::to_owned),
    }
}

pub fn task(id: &str, modes: &[&str], entries: Vec<TranscriptEntry>) -> Task {
    Task {
        id: id.into(),
        project: "gordon".into(),
        title: "Rust TUI".into(),
        status: "RUNNING".into(),
        mode: "DO".into(),
        agent: Some("claude-opus".into()),
        kind: "TASK".into(),
        message_modes: modes.iter().map(|m| (*m).to_string()).collect(),
        description: Some("GraphQL for views".into()),
        description_format: "MARKDOWN".into(),
        pull_requests: vec![],
        transcript: TranscriptPage {
            entries,
            next: None,
        },
    }
}

/// task as the GraphQL answer's JSON.
pub fn task_json(
    id: &str,
    modes: &[&str],
    entries: &[(&str, &str)],
    next: Option<&str>,
) -> serde_json::Value {
    let entries: Vec<serde_json::Value> = entries
        .iter()
        .map(|(id, body)| {
            serde_json::json!({"id": id, "at": "2026-12-23T10:00:00Z", "source": "gordon", "kind": "comment",
                "author": "owner", "detail": "", "ref": "", "body": body, "key": null})
        })
        .collect();
    serde_json::json!({"id": id, "project": "gordon", "title": "Rust TUI", "status": "RUNNING", "mode": "DO",
        "agent": "claude-opus", "kind": "TASK", "messageModes": modes, "description": null,
        "descriptionFormat": "MARKDOWN", "pullRequests": [],
        "transcript": {"entries": entries, "next": next}})
}

pub fn fixed_key() -> String {
    "key-1".into()
}

pub fn app() -> App {
    App::new("gordon.example".into(), fixed_key).0
}

/// app on task 151's page, read, with modes.
pub fn on_task(modes: &[&str]) -> App {
    let mut a = app();
    a.open_task("151".into());
    let g = a.task.as_ref().unwrap().generation;
    a.update(Msg::Task(
        g,
        Ok(Some((
            task("151", modes, vec![entry("7", "comment", "hi", None)]),
            false,
        ))),
    ));
    a
}

/// A client of the fake server at uri.
pub fn client(uri: &str) -> crate::api::Client {
    let server = crate::config::Server::parse(uri, false).unwrap();
    crate::api::Client::new(server, crate::config::Token::parse(TOKEN).unwrap()).unwrap()
}

/// A GraphQL answer carrying data.
pub fn data(v: &serde_json::Value) -> wiremock::ResponseTemplate {
    wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({ "data": v }))
}

/// An event stream answer of body.
pub fn sse(body: &str) -> wiremock::ResponseTemplate {
    wiremock::ResponseTemplate::new(200)
        .insert_header("content-type", "text/event-stream")
        .set_body_string(body.to_string())
}

/// The notice a shows: its level and text.
pub fn told(a: &App) -> Option<(Level, String)> {
    a.notice().map(|n| (n.level, n.text.clone()))
}

/// Fires the timer of the notice a shows, as the runtime would.
pub fn notice_timer(a: &mut App) -> Vec<Effect> {
    let id = a.notice().expect("a notice is shown").id;
    a.update(Msg::NoticeTimer(id))
}

/// fx less the notices' timers.
pub fn work(fx: Vec<Effect>) -> Vec<Effect> {
    fx.into_iter()
        .filter(|e| !matches!(e, Effect::NoticeTimer { .. }))
        .collect()
}

/// Notification id of task, waiting on the owner.
pub fn notification(id: &str, task: &str) -> crate::api::model::Notification {
    crate::api::model::Notification {
        id: id.into(),
        task: task.into(),
        title: format!("Task {task}"),
        project: "gordon".into(),
        kind: "WAITING_ON_YOU".into(),
        at: "2026-12-23T10:00:00Z".into(),
    }
}

/// The notifications list of items, as many unread as listed.
pub fn notifications(
    items: Vec<crate::api::model::Notification>,
) -> crate::api::model::Notifications {
    crate::api::model::Notifications {
        unread: u32::try_from(items.len()).unwrap(),
        items,
    }
}

/// A writer the test reads back, as the terminal an alert goes to.
#[derive(Clone, Default)]
pub struct Shared(pub std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

impl Shared {
    /// What was written.
    pub fn written(&self) -> Vec<u8> {
        self.0.lock().unwrap().clone()
    }
}

impl std::io::Write for Shared {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// An alerter that alerts of nothing.
pub fn no_alerts() -> crate::alert::Alerter {
    crate::alert::Alerter::new(crate::alert::Alert::Off, Box::new(Shared::default()))
}

/// Task 151 as the command menu reads it: open in status, no flag set,
/// an agent, no pull request and no run.
pub fn command_task(status: &str) -> crate::api::model::CommandTask {
    crate::api::model::CommandTask {
        id: "151".into(),
        title: "Rust TUI".into(),
        status: status.into(),
        archived: false,
        deleted: false,
        auto_merge: false,
        fix_suggestions: false,
        agent: Some("claude-opus".into()),
        agents: vec!["claude-opus".into(), "codex".into()],
        pull_requests: vec![],
        runs: vec![],
    }
}
