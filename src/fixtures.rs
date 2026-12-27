//! Values the tests build their pages from.

use crate::api::commands::Command;
use crate::api::model::{
    ProjectEntry, Relations, Run, RunEnd, RunEventPage, RunStream, StoredRunEvent, Task, TaskCost,
    TaskSummary, TranscriptEntry, TranscriptPage,
};
use crate::app::notice::Level;
use crate::app::outbox::Target;
use crate::app::{App, Confirmed, Effect, Msg};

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
        effort: None,
        local: false,
        manual_steps: false,
        fix_suggestions: false,
        auto_merge: false,
        snoozed_until: None,
        snoozed_until_unblocked: false,
        open_blockers: 0,
        priority: None,
        tags: vec![],
        kind: "TASK".into(),
        message_modes: modes.iter().map(|m| (*m).to_string()).collect(),
        description: Some("GraphQL for views".into()),
        description_format: "MARKDOWN".into(),
        pull_requests: vec![],
        relations: Relations::default(),
        runs: vec![],
        run_streams: vec![],
        cost: TaskCost {
            status: "UNKNOWN".into(),
            cost_usd: None,
            omitted_runs: 0,
        },
        agent_subtasks: crate::api::subtasks::AgentSubtasks::default(),
        own_proposal: None,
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
        "effort": null, "local": false, "manualSteps": false, "fixSuggestions": false, "autoMerge": false,
        "snoozedUntil": null, "snoozedUntilUnblocked": false, "openBlockers": 0, "priority": null, "tags": [],
        "relations": {"parents": [], "subtasks": [], "blockedBy": [], "blocking": [], "related": []},
        "runs": [], "cost": {"status": "UNKNOWN", "costUSD": null, "omittedRuns": 0},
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
            Box::new(task("151", modes, vec![entry("7", "comment", "hi", None)])),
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

/// The header of stream uid of run name, ended (empty: live).
pub fn stream(uid: &str, name: &str, ended: &str) -> RunStream {
    RunStream {
        task_uid: uid.into(),
        run_name: name.into(),
        events: 0,
        dropped: 0,
        ended: ended.into(),
        created_at: "2026-12-23T10:00:00Z".into(),
    }
}

/// A run named name of family, in state, with end.
pub fn run(name: &str, family: &str, state: &str, end: Option<RunEnd>) -> Run {
    Run {
        name: name.into(),
        family: family.into(),
        agent: Some("claude-opus".into()),
        state: state.into(),
        phase: None,
        created_at: "2026-12-23T10:00:00Z".into(),
        end,
    }
}

/// A run's end in phase, with nothing else known.
pub fn end(phase: &str) -> RunEnd {
    RunEnd {
        phase: phase.into(),
        message: None,
        duration_seconds: None,
        head_sha: None,
        exit_code: None,
        reason: None,
    }
}

/// A raw run event whose line is text.
pub fn raw_event(text: &str) -> serde_json::Value {
    serde_json::json!({"kind": "raw", "raw": {"text": text}})
}

/// A page of raw events at positions, each one's line its position;
/// next set when full is.
pub fn raw_page(positions: impl IntoIterator<Item = u64>, full: bool) -> RunEventPage {
    let events: Vec<StoredRunEvent> = positions
        .into_iter()
        .map(|p| StoredRunEvent {
            pos: p.to_string(),
            event: raw_event(&p.to_string()).to_string(),
        })
        .collect();
    let next = if full {
        events.last().map(|e| e.pos.clone())
    } else {
        None
    };
    RunEventPage { events, next }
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
        move_projects: vec![],
        pull_requests: vec![],
        runs: vec![],
    }
}

/// Build id of image web, environment prod, in state, as Gordon answers it.
pub fn build_json(id: &str, state: &str) -> serde_json::Value {
    serde_json::json!({
        "id": id, "image": "web", "environment": "prod", "kind": "manual",
        "ref": "main", "branch": "main", "sha": "abc1234", "state": state,
        "reason": null, "requestedBy": "owner", "source": "api", "attempt": 1,
        "taskName": format!("build-{id}"), "createdAt": "2026-12-23T10:00:00Z",
        "startedAt": null, "finishedAt": null, "cancelledBy": null, "node": null
    })
}

/// Build id in state.
pub fn build(id: &str, state: &str) -> crate::api::infra::model::Build {
    serde_json::from_value(build_json(id, state)).unwrap()
}

/// The builds answer: one builder, and web/prod's queue running build 3,
/// with 4 pending and 2 finished.
pub fn builds_json() -> serde_json::Value {
    serde_json::json!({ "snapshot": {
        "generatedAt": "2026-12-23T10:00:00Z",
        "builders": [{ "platform": "linux/amd64", "address": "tcp://buildkit:1234",
            "state": "healthy", "workers": 2, "checkedAt": "2026-12-23T10:00:00Z",
            "since": "2026-12-23T09:00:00Z", "error": null }],
        "queues": [{ "image": "web", "environment": "prod",
            "running": build_json("3", "running"),
            "pending": [build_json("4", "queued")],
            "finished": [build_json("2", "succeeded")] }]
    }})
}

/// The builds of `builds_json`.
pub fn builds() -> crate::api::infra::model::Builds {
    serde_json::from_value(builds_json()).unwrap()
}

/// The pods answer: UP, with a run's pod of task 151 and another pod.
pub fn pods_json() -> serde_json::Value {
    let res = |cpu: i64, mem: i64| serde_json::json!({ "cpuMillis": cpu, "memoryBytes": mem });
    serde_json::json!({
        "status": "UP", "namespace": "agents", "metrics": true, "truncated": false,
        "pods": [
            { "name": "task-151-run", "kind": "RUN",
              "description": "implementation of gordon task 151 with claude-opus",
              "detail": "implementation of Rust TUI with claude-opus", "taskId": "151",
              "phase": "Running", "node": "node-a", "ready": 1, "containers": 1, "restarts": 0,
              "requests": res(500, 1 << 30), "limits": res(2000, 4 << 30),
              "usage": res(250, 512 << 20) },
            { "name": "other-pod", "kind": "OTHER", "description": "", "detail": null,
              "taskId": null, "phase": "Pending", "node": "", "ready": 0, "containers": 2,
              "restarts": 3, "requests": res(0, 0), "limits": res(0, 0), "usage": null }
        ]
    })
}

/// The pods of `pods_json`.
pub fn pods() -> crate::api::infra::model::Pods {
    serde_json::from_value(pods_json()).unwrap()
}

/// The rows the whole app draws at width by height, trailing blanks
/// trimmed.
pub fn drawn(a: &App, width: u16, height: u16) -> Vec<String> {
    let backend = ratatui::backend::TestBackend::new(width, height);
    let mut t = ratatui::Terminal::new(backend).unwrap();
    t.draw(|f| crate::ui::draw(f, a, true, &mut crate::ui::Cache::default()))
        .unwrap();
    let buf = t.backend().buffer();
    (0..height)
        .map(|y| {
            (0..width)
                .map(|x| buf[(x, y)].symbol())
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect()
}

/// The time zone of the tests' local times.
pub fn los_angeles() -> jiff::tz::TimeZone {
    jiff::tz::TimeZone::get("America/Los_Angeles").unwrap()
}

/// The action of the dialog `confirming` opens.
pub const CONFIRMED_ACTION: &str = "Cancel the task's run";

/// Opens the confirm dialog asking to cancel task 151's run.
pub fn confirming(a: &mut App) {
    let label = "#151 Rust TUI".to_string();
    let target = Target {
        id: "151".into(),
        label: label.clone(),
    };
    a.confirm_on(
        CONFIRMED_ACTION,
        label,
        Confirmed::Command(target, Command::Cancel),
    );
}

/// What a new task may take in project: DO (the default) and ASK; the
/// agents claude-opus (the default, efforts low and high, accounts
/// primary, the default, and spare) and codex (no effort, no account);
/// the cores choices small (the default) and large; no memory choice;
/// auto merge on by default.
pub fn new_task_project(project: &str) -> crate::api::newtask::NewTaskProject {
    use crate::api::newtask::{Choice, NewTaskAgent, NewTaskProject};
    let choice = |name: &str, default: bool| Choice {
        name: name.into(),
        default,
    };
    NewTaskProject {
        project: project.into(),
        default_agent: Some("claude-opus".into()),
        default_mode: "DO".into(),
        default_effort: Some("high".into()),
        modes: vec!["DO".into(), "ASK".into()],
        default_auto_merge: true,
        ops_targets: vec![],
        agents: vec![
            NewTaskAgent {
                name: "claude-opus".into(),
                efforts: vec!["low".into(), "high".into()],
                accounts: vec![choice("primary", true), choice("spare", false)],
            },
            NewTaskAgent {
                name: "codex".into(),
                efforts: vec![],
                accounts: vec![],
            },
        ],
        cores: vec![choice("small", true), choice("large", false)],
        memory: vec![],
    }
}

thread_local! {
    /// The keys `counted_key` made on this thread.
    static KEYS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// A new key on each call: key-1, key-2, ... per test thread.
pub fn counted_key() -> String {
    KEYS.with(|k| {
        k.set(k.get() + 1);
        format!("key-{}", k.get())
    })
}

/// app (with `counted_key` keys) on the inbox, the new task form open
/// on projects, the first one chosen.
pub fn on_form(projects: &[&str]) -> App {
    let mut a = App::new("gordon.example".into(), counted_key).0;
    let fx = a.key(crossterm::event::KeyEvent::from(
        crossterm::event::KeyCode::Char('n'),
    ));
    let Some(Effect::NewTask(crate::app::newtask::NewTaskEffect::LoadOptions(n))) =
        fx.into_iter().find(|e| matches!(e, Effect::NewTask(_)))
    else {
        panic!("n reads the options");
    };
    let options = projects.iter().map(|p| new_task_project(p)).collect();
    a.update(Msg::NewTaskOptions(n, Ok(options)));
    assert!(a.new_task.is_some(), "the form is open");
    a.notices = crate::app::notice::Notices::default();
    a
}

/// Gordon's reading of line: title, project gordctl, the agent
/// claude-opus by default, DO.
pub fn quick_reading(line: &str, title: &str) -> crate::api::newtask::QuickAdd {
    crate::api::newtask::QuickAdd {
        line: line.into(),
        title: title.into(),
        project: Some("gordctl".into()),
        agent: Some("claude-opus".into()),
        mode: Some("DO".into()),
        effort: Some("high".into()),
        cores: None,
        memory: None,
        local: false,
        manual_steps: false,
        auto_merge: true,
        relations: vec![],
        chips: vec![],
        problems: vec![],
        ok: true,
    }
}

/// Task 151's settings read: open in status, agent claude-opus of
/// claude-opus and codex, mode DO with the ops targets CLUSTER and AWS,
/// the accounts team (the default) and spare, the cores small (the
/// default) and large, the memory 8Gi (the default), no priority, the
/// tag ux of the tags api and ux, no snooze, no blocker, no run, a
/// Markdown description and no relation.
pub fn settings_read(status: &str) -> crate::api::settings::Settings {
    use crate::api::model::TaskTag;
    use crate::api::settings::{Choice, Settings, SettingsTask};
    let choice = |name: &str, default: bool| Choice {
        name: name.into(),
        default,
    };
    let task = SettingsTask {
        id: "151".into(),
        title: "Rust TUI".into(),
        status: status.into(),
        archived: false,
        deleted: false,
        mode: "DO".into(),
        ops_target: None,
        ops_targets: vec!["CLUSTER".into(), "AWS".into()],
        agent: Some("claude-opus".into()),
        agents: vec!["claude-opus".into(), "codex".into()],
        account: None,
        account_choices: vec![choice("team", true), choice("spare", false)],
        cores: None,
        memory: None,
        core_choices: vec![choice("small", true), choice("large", false)],
        memory_choices: vec![choice("8Gi", true)],
        priority: None,
        tags: vec![TaskTag {
            name: "ux".into(),
            color: "#ff0000".into(),
        }],
        snoozed_until: None,
        snoozed_until_unblocked: false,
        open_blockers: 0,
        runs: vec![],
        description: Some("GraphQL for *views*".into()),
        description_format: "MARKDOWN".into(),
        relations: crate::api::edits::EditRelations::default(),
    };
    Settings {
        task,
        tags: vec!["api".into(), "ux".into()],
    }
}
