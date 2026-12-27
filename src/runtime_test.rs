use std::time::Duration;

use serde_json::json;
use wiremock::matchers::{body_partial_json, body_string_contains, path};
use wiremock::{Mock, MockServer};

use super::*;
use crate::alert::{Alert, Alerter};
use crate::api::model::{CommandReceipt, ProjectMark};
use crate::fixtures::{Shared, client, data, no_alerts, project, sse};
use crate::stream::builds::BuildsUpdate;
use crate::stream::{Status, Update};

/// A stream answer that would hold the connection far past any test.
const HELD: Duration = Duration::from_secs(3600);

fn exec(s: &MockServer) -> (Executor, mpsc::Receiver<Msg>) {
    let (tx, rx) = mpsc::channel(16);
    (Executor::new(client(&s.uri()), tx, no_alerts(), None), rx)
}

#[tokio::test]
async fn reads_answer_their_message() {
    let s = MockServer::start().await;
    Mock::given(body_partial_json(
        json!({"query": "query ProjectList { projectList { name favorite archived } }"}),
    ))
    .respond_with(data(
        &json!({"projectList": [{"name": "gordon", "favorite": true, "archived": false}]}),
    ))
    .mount(&s)
    .await;
    Mock::given(body_partial_json(
        json!({"query": "query ChatProjects { chatProjects }"}),
    ))
    .respond_with(data(&json!({"chatProjects": ["puckdb"]})))
    .mount(&s)
    .await;
    let (mut e, mut rx) = exec(&s);
    e.run(vec![Effect::LoadProjects(1)]);
    assert!(
        matches!(rx.recv().await, Some(Msg::Projects(1, Ok(p))) if p == vec![project("gordon", true, false)])
    );
    e.run(vec![Effect::LoadChatProjects]);
    assert!(matches!(rx.recv().await, Some(Msg::ChatProjects(Ok(p))) if p == vec!["puckdb"]));
}

#[tokio::test]
async fn a_board_answer_carries_its_read_number() {
    let s = MockServer::start().await;
    let board = json!({"board": {"project": "gordon", "columns": [], "needsApproval": {"total": 0, "tasks": []}}});
    Mock::given(body_partial_json(
        json!({"variables": {"project": "gordon"}}),
    ))
    .respond_with(data(&board))
    .mount(&s)
    .await;
    let (mut e, mut rx) = exec(&s);
    e.run(vec![Effect::LoadBoard(Some("gordon".into()), 7)]);
    assert!(
        matches!(rx.recv().await, Some(Msg::Board(7, Ok(b))) if b.project.as_deref() == Some("gordon"))
    );
}

#[tokio::test]
async fn a_board_card_decodes_its_priority_blockers_and_tags() {
    let s = MockServer::start().await;
    let task = json!({"id": "9", "project": "gordon", "title": "t", "status": "BACKLOG",
        "mode": "DO", "priority": "HIGH", "openBlockers": 2,
        "tags": [{"name": "x", "color": "#aabbcc"}]});
    let board = json!({"board": {"project": null,
        "columns": [{"status": "BACKLOG", "total": 1, "tasks": [task]}],
        "needsApproval": {"total": 0, "tasks": []}}});
    Mock::given(path("/api/graphql"))
        .respond_with(data(&board))
        .mount(&s)
        .await;
    let (mut e, mut rx) = exec(&s);
    e.run(vec![Effect::LoadBoard(None, 1)]);
    let Some(Msg::Board(1, Ok(b))) = rx.recv().await else {
        panic!("no board")
    };
    let t = &b.columns[0].tasks[0];
    assert_eq!(t.priority.as_deref(), Some("HIGH"));
    assert_eq!(t.open_blockers, 2);
    assert_eq!(
        t.tags,
        vec![crate::api::model::TaskTag {
            name: "x".into(),
            color: "#aabbcc".into()
        }]
    );
}

#[tokio::test]
async fn chats_open_by_their_kind() {
    let s = MockServer::start().await;
    Mock::given(body_partial_json(
        json!({"query": "query GlobalChat { globalChat { id } }"}),
    ))
    .respond_with(data(&json!({"globalChat": {"id": "900"}})))
    .mount(&s)
    .await;
    let chat = json!({"openProjectChat": {"id": "901", "project": "gordon", "session": "ask-gordon", "variant": "claude-opus"}});
    Mock::given(body_partial_json(
        json!({"variables": {"project": "gordon"}}),
    ))
    .respond_with(data(&chat))
    .mount(&s)
    .await;
    let (mut e, mut rx) = exec(&s);
    e.run(vec![Effect::OpenChat(Chat::Global, 1)]);
    assert!(matches!(rx.recv().await, Some(Msg::ChatOpened(1, Ok(id))) if id == "900"));
    e.run(vec![Effect::OpenChat(Chat::Project("gordon".into()), 2)]);
    assert!(matches!(rx.recv().await, Some(Msg::ChatOpened(2, Ok(id))) if id == "901"));
}

#[tokio::test]
async fn send_stores_the_message_under_its_key() {
    let s = MockServer::start().await;
    let vars = json!({"variables": {"id": "151", "key": "k-1", "mode": "ASK", "text": "why?"}});
    let receipt = json!({"sendMessage": {"task": "151", "command": "ask", "duplicate": false}});
    Mock::given(body_partial_json(vars))
        .respond_with(data(&receipt))
        .expect(1)
        .mount(&s)
        .await;
    let (mut e, mut rx) = exec(&s);
    e.run(vec![Effect::Send {
        generation: 4,
        id: "151".into(),
        key: "k-1".into(),
        mode: "ASK".into(),
        text: "why?".into(),
    }]);
    let want = CommandReceipt {
        task: "151".into(),
        command: "ask".into(),
        duplicate: false,
    };
    assert!(matches!(rx.recv().await, Some(Msg::Sent(4, Ok(r))) if r == want));
}

#[tokio::test]
async fn followed_updates_carry_the_pages_generation() {
    let s = MockServer::start().await;
    Mock::given(path("/api/tasks/151/events"))
        .respond_with(sse("event: gone\ndata: {}\n\n"))
        .mount(&s)
        .await;
    let (mut e, mut rx) = exec(&s);
    e.run(vec![Effect::Follow {
        id: "151".into(),
        cursor: None,
        generation: 3,
    }]);
    let mut got = Vec::new();
    while let Some(Msg::Stream(g, u)) = rx.recv().await {
        got.push((g, u.clone()));
        if matches!(u, Update::Status(Status::Stopped(_))) {
            break;
        }
    }
    assert_eq!(
        got,
        vec![
            (3, Update::Status(Status::Connecting)),
            (3, Update::Status(Status::Open)),
            (
                3,
                Update::Status(Status::Stopped("the task is gone".into()))
            )
        ]
    );
}

/// How long an aborted stream may take to let its channel go: a missing
/// abort fails the test here instead of hanging on the held answer.
const ABORT_BOUND: Duration = Duration::from_secs(5);

/// A stream stopped (or replaced) is aborted: once the executor is gone,
/// nothing holds the channel open, so recv ends instead of waiting for
/// the held answer.
#[tokio::test]
async fn stop_follow_and_a_new_follow_abort_the_stream_followed() {
    let s = MockServer::start().await;
    Mock::given(path("/api/tasks/1/events"))
        .respond_with(sse("").set_delay(HELD))
        .mount(&s)
        .await;
    let (mut e, mut rx) = exec(&s);
    e.run(vec![Effect::Follow {
        id: "1".into(),
        cursor: None,
        generation: 1,
    }]);
    assert!(matches!(
        rx.recv().await,
        Some(Msg::Stream(1, Update::Status(Status::Connecting)))
    ));
    e.run(vec![Effect::Follow {
        id: "1".into(),
        cursor: None,
        generation: 2,
    }]);
    assert!(matches!(
        rx.recv().await,
        Some(Msg::Stream(2, Update::Status(Status::Connecting)))
    ));
    e.run(vec![Effect::StopFollow]);
    assert!(e.follow.is_none());
    drop(e);
    let closed = tokio::time::timeout(ABORT_BOUND, rx.recv()).await;
    assert!(
        matches!(closed, Ok(None)),
        "the replaced stream was not aborted"
    );
}

#[tokio::test(start_paused = true)]
async fn the_refresh_clock_skips_the_ticks_it_missed() {
    const MISSED: u32 = 5;
    let mut clock = refresh_clock();
    tokio::time::advance(REFRESH_INTERVAL * MISSED).await;
    clock.tick().await;
    let late = tokio::time::Instant::now();
    clock.tick().await;
    assert_eq!(late.elapsed(), REFRESH_INTERVAL, "no burst of missed ticks");
}

#[tokio::test(start_paused = true)]
async fn a_notice_timer_answers_once_its_time_has_passed() {
    const AFTER: Duration = Duration::from_secs(2);
    const EARLY: Duration = Duration::from_millis(1999);
    let (tx, mut rx) = mpsc::channel(16);
    let mut e = Executor::new(client("http://127.0.0.1:9"), tx, no_alerts(), None);
    e.run(vec![Effect::NoticeTimer {
        id: 4,
        after: AFTER,
    }]);
    assert!(
        tokio::time::timeout(EARLY, rx.recv()).await.is_err(),
        "not before its time"
    );
    assert!(matches!(rx.recv().await, Some(Msg::NoticeTimer(4))));
}

#[tokio::test]
async fn notifications_are_read_and_marked_read() {
    let s = MockServer::start().await;
    let list = json!({"notifications": {"unread": 3, "items": [
        {"id": "40", "task": "151", "title": "Rust TUI", "project": "gordon",
         "kind": "WAITING_ON_YOU", "at": "2026-12-23T10:00:00Z"}]}});
    Mock::given(body_string_contains("query Notifications"))
        .respond_with(data(&list))
        .mount(&s)
        .await;
    Mock::given(body_partial_json(
        json!({"variables": {"upTo": "40", "task": "151"}}),
    ))
    .respond_with(data(&json!({"markNotificationsRead": 1})))
    .mount(&s)
    .await;
    Mock::given(body_partial_json(
        json!({"variables": {"upTo": "40", "task": null}}),
    ))
    .respond_with(data(&json!({"markNotificationsRead": 3})))
    .mount(&s)
    .await;
    let (mut e, mut rx) = exec(&s);
    e.run(vec![Effect::LoadNotifications(7)]);
    match rx.recv().await {
        Some(Msg::Notifications(7, Ok(n))) => {
            assert_eq!((n.unread, n.items[0].task.as_str()), (3, "151"));
        }
        other => panic!("{other:?}"),
    }
    e.run(vec![Effect::MarkRead {
        up_to: "40".into(),
        task: Some("151".into()),
    }]);
    assert!(
        matches!(rx.recv().await, Some(Msg::NotificationsMarked(Some(t), Ok(1))) if t == "151")
    );
    e.run(vec![Effect::MarkRead {
        up_to: "40".into(),
        task: None,
    }]);
    assert!(matches!(
        rx.recv().await,
        Some(Msg::NotificationsMarked(None, Ok(3)))
    ));
}

#[tokio::test]
async fn an_alert_is_written_to_the_terminal_in_the_configured_mode() {
    let (tx, _rx) = mpsc::channel(16);
    let out = Shared::default();
    let alerter = Alerter::new(Alert::Osc777, Box::new(out.clone()));
    let mut e = Executor::new(client("http://127.0.0.1:9"), tx, alerter, None);
    e.run(vec![Effect::Alert("2 new notifications".into())]);
    assert_eq!(
        out.written(),
        b"\x1b]777;notify;Gordon;2 new notifications\x07"
    );
}

#[tokio::test]
async fn run_events_are_read_after_their_position_and_answer_their_request() {
    let s = MockServer::start().await;
    let page =
        |pos: &str| json!({"runEvents": {"events": [{"pos": pos, "event": "{}"}], "next": null}});
    Mock::given(body_partial_json(
        json!({"variables": {"uid": "u-1", "after": null}}),
    ))
    .respond_with(data(&page("1")))
    .expect(1)
    .mount(&s)
    .await;
    Mock::given(body_partial_json(
        json!({"variables": {"uid": "u-1", "after": "200"}}),
    ))
    .respond_with(data(&page("201")))
    .expect(1)
    .mount(&s)
    .await;
    let (mut e, mut rx) = exec(&s);
    for (after, request, want) in [(0, 3, "1"), (200, 4, "201")] {
        e.run(vec![Effect::LoadRunEvents {
            generation: 2,
            uid: "u-1".into(),
            after,
            request,
        }]);
        let got = rx.recv().await;
        assert!(
            matches!(&got, Some(Msg::RunEvents { generation: 2, uid, request: r, result: Ok(p) })
                if uid == "u-1" && *r == request && p.events[0].pos == want),
            "{got:?}"
        );
    }
}

#[tokio::test]
async fn an_opened_link_answers_what_its_opener_did() {
    let (tx, mut rx) = mpsc::channel(16);
    let mut e = Executor::new(client("http://127.0.0.1:9"), tx, no_alerts(), None);
    e.opener = "true";
    e.run(vec![Effect::OpenUrl("https://x.y".into())]);
    assert!(matches!(rx.recv().await, Some(Msg::Opened(u, Ok(()))) if u == "https://x.y"));
    e.opener = "false";
    e.run(vec![Effect::OpenUrl("https://x.y".into())]);
    match rx.recv().await {
        Some(Msg::Opened(u, Err(why))) => {
            assert_eq!(
                (u.as_str(), why.as_str()),
                ("https://x.y", "false failed (exit status: 1)")
            );
        }
        other => panic!("unexpected answer {other:?}"),
    }
}

#[tokio::test]
async fn runs_are_read_again_with_their_ends_and_streams() {
    let s = MockServer::start().await;
    let runs = json!({"task": {
        "runs": [{"name": "task-151", "family": "agent", "agent": "claude-opus", "state": "finished",
            "phase": "Failed", "createdAt": "2026-12-23T10:00:00Z",
            "end": {"phase": "Failed", "message": null, "durationSeconds": 61, "headSha": "abc",
                "exitCode": 1, "reason": "Error"}}],
        "runStreams": [{"taskUid": "u-1", "runName": "task-151", "events": 9, "dropped": 2,
            "ended": "run_finished", "createdAt": "2026-12-23T10:00:00Z"}]}});
    Mock::given(body_partial_json(json!({"variables": {"id": "151"}})))
        .respond_with(data(&runs))
        .mount(&s)
        .await;
    let (mut e, mut rx) = exec(&s);
    e.run(vec![Effect::LoadRuns {
        id: "151".into(),
        generation: 5,
        request: 7,
    }]);
    let Some(Msg::Runs(5, 7, Ok(Some(r)))) = rx.recv().await else {
        panic!("no runs answer");
    };
    let end = r.runs[0].end.as_ref().unwrap();
    assert_eq!(
        (end.exit_code, end.reason.as_deref(), end.duration_seconds),
        (Some(1), Some("Error"), Some(61))
    );
    assert_eq!(
        (r.run_streams[0].task_uid.as_str(), r.run_streams[0].dropped),
        ("u-1", 2)
    );
    let st = &r.run_streams[0];
    assert_eq!(
        (st.events, st.ended.as_str(), st.created_at.as_str()),
        (9, "run_finished", "2026-12-23T10:00:00Z")
    );
    assert_eq!(
        (
            r.runs[0].agent.as_deref(),
            r.runs[0].created_at.as_str(),
            end.head_sha.as_deref()
        ),
        (Some("claude-opus"), "2026-12-23T10:00:00Z", Some("abc"))
    );
}

#[tokio::test]
async fn a_mark_sends_its_mutation_and_answers_the_projects_marks() {
    let s = MockServer::start().await;
    Mock::given(body_partial_json(
        json!({"variables": {"project": "gordon", "on": true}}),
    ))
    .and(body_partial_json(
        json!({"query": ops_text("setProjectArchived")}),
    ))
    .respond_with(data(&json!({"setProjectArchived":
        {"name": "gordon", "favorite": false, "archived": true}})))
    .mount(&s)
    .await;
    Mock::given(body_partial_json(
        json!({"variables": {"project": "gordon", "on": false}}),
    ))
    .respond_with(data(&json!({})))
    .mount(&s)
    .await;
    let (mut e, mut rx) = exec(&s);
    e.run(vec![Effect::MarkProject {
        project: "gordon".into(),
        mark: ProjectMark::Archived,
        on: true,
    }]);
    assert!(matches!(
        rx.recv().await,
        Some(Msg::Marked(ProjectMark::Archived, Ok(p))) if p == project("gordon", false, true)
    ));
    e.run(vec![Effect::MarkProject {
        project: "gordon".into(),
        mark: ProjectMark::Favorite,
        on: false,
    }]);
    let Some(Msg::Marked(ProjectMark::Favorite, Err(err))) = rx.recv().await else {
        panic!("no answer")
    };
    assert_eq!(
        err,
        crate::api::ApiError::Decode("no setProjectFavorite in the answer".into())
    );
}

/// The mutation document whose field is field, as the client sends it.
fn ops_text(field: &str) -> String {
    crate::api::ops::documents()
        .into_iter()
        .find(|d| d.contains(&format!("{{ {field}(")))
        .unwrap()
}

#[tokio::test]
async fn the_project_is_written_to_the_project_file() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join(crate::state::PROJECT_FILE);
    let (tx, mut rx) = mpsc::channel(16);
    let mut e = Executor::new(
        client("http://127.0.0.1:9"),
        tx,
        no_alerts(),
        Some(f.clone()),
    );
    e.run(vec![Effect::SaveProject(Some("puckdb".into()))]);
    assert!(matches!(rx.recv().await, Some(Msg::ProjectSaved(Ok(())))));
    assert_eq!(remembered_project(Some(&f)), Ok(Some("puckdb".into())));
    let (tx, mut rx) = mpsc::channel(16);
    let mut e = Executor::new(
        client("http://127.0.0.1:9"),
        tx,
        no_alerts(),
        Some(dir.path().into()),
    );
    e.run(vec![Effect::SaveProject(None)]);
    let Some(Msg::ProjectSaved(Err(err))) = rx.recv().await else {
        panic!("no answer")
    };
    assert!(
        err.starts_with(&format!("{}: ", dir.path().display())),
        "names the file: {err}"
    );
}

#[test]
fn a_save_finishing_after_a_newer_one_is_not_written() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("project");
    let saved = Mutex::new(0);
    save_newest(&saved, 2, &f, Some("gordon")).unwrap();
    save_newest(&saved, 1, &f, Some("puckdb")).unwrap();
    assert_eq!(remembered_project(Some(&f)), Ok(Some("gordon".into())));
    save_newest(&saved, 3, &f, None).unwrap();
    assert_eq!(remembered_project(Some(&f)), Ok(None));
}

#[test]
fn a_save_older_than_a_failed_newer_one_is_not_written() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("project");
    let saved = Mutex::new(0);
    std::fs::create_dir(state::temp_path(&f)).unwrap();
    let e = save_newest(&saved, 2, &f, Some("gordon")).unwrap_err();
    assert_eq!(e.kind(), io::ErrorKind::IsADirectory);
    std::fs::remove_dir(state::temp_path(&f)).unwrap();
    save_newest(&saved, 1, &f, Some("puckdb")).unwrap();
    assert_eq!(remembered_project(Some(&f)), Ok(None));
}

#[tokio::test]
async fn without_a_project_file_nothing_is_saved_or_remembered() {
    let s = MockServer::start().await;
    Mock::given(path("/api/graphql"))
        .respond_with(data(&json!({"projectList": []})))
        .mount(&s)
        .await;
    let (mut e, mut rx) = exec(&s);
    e.run(vec![
        Effect::SaveProject(Some("g".into())),
        Effect::LoadProjects(1),
    ]);
    assert!(
        matches!(rx.recv().await, Some(Msg::Projects(1, Ok(p))) if p.is_empty()),
        "the first answer is the read's: no save ran"
    );
    assert_eq!(remembered_project(None), Ok(None));
    let dir = tempfile::tempdir().unwrap();
    let err = remembered_project(Some(dir.path())).unwrap_err();
    assert!(
        err.starts_with(&format!("{}: ", dir.path().display())),
        "names the file: {err}"
    );
}

#[tokio::test]
async fn commands_answer_with_their_key_and_the_menu_read_with_its_number() {
    let s = MockServer::start().await;
    Mock::given(body_partial_json(
        json!({"variables": {"key": "k1", "agent": "codex"}}),
    ))
    .respond_with(data(
        &json!({"startTask": {"task": "151", "command": "start", "duplicate": false}}),
    ))
    .mount(&s)
    .await;
    Mock::given(body_partial_json(
        json!({"variables": {"id": "151", "key": "k2"}}),
    ))
    .respond_with(data(
        &json!({"commandOutcome": {"state": "RECORDED", "unchanged": false, "reason": null}}),
    ))
    .mount(&s)
    .await;
    Mock::given(body_partial_json(json!({"variables": {"id": "9"}})))
        .respond_with(data(&json!({"task": null})))
        .mount(&s)
        .await;
    let (mut e, mut rx) = exec(&s);
    let command = crate::api::commands::Command::Start {
        agent: Some("codex".into()),
    };
    e.run(vec![Effect::Command {
        id: "151".into(),
        key: "k1".into(),
        command,
    }]);
    assert!(
        matches!(rx.recv().await, Some(Msg::CommandSent(k, Ok(r))) if k == "k1" && r.command == "start")
    );
    e.run(vec![Effect::PollOutcome {
        id: "151".into(),
        key: "k2".into(),
        after: Duration::ZERO,
    }]);
    assert!(
        matches!(rx.recv().await, Some(Msg::Outcome(k, Ok(o))) if k == "k2" && o.state == "RECORDED")
    );
    e.run(vec![Effect::LoadCommandTask {
        id: "9".into(),
        request: 4,
    }]);
    assert!(matches!(
        rx.recv().await,
        Some(Msg::CommandTask(4, Ok(None)))
    ));
}

#[tokio::test]
async fn a_search_and_its_timer_answer_their_edit() {
    let s = MockServer::start().await;
    let found = json!({"searchTasks": [{"id": "12", "project": "gordon", "title": "t",
        "status": "BACKLOG", "mode": "DO", "agent": null, "updatedAt": "2026-12-23T10:00:00Z", "tags": []}]});
    Mock::given(body_partial_json(json!({"variables": {"query": "rust"}})))
        .respond_with(data(&found))
        .mount(&s)
        .await;
    let (mut e, mut rx) = exec(&s);
    e.run(vec![Effect::SearchTimer {
        edit: 3,
        after: Duration::ZERO,
    }]);
    assert!(matches!(rx.recv().await, Some(Msg::SearchTimer(3))));
    e.run(vec![Effect::Search {
        query: "rust".into(),
        edit: 4,
    }]);
    assert!(
        matches!(rx.recv().await, Some(Msg::Search(4, Ok((t, false)))) if t.len() == 1 && t[0].id == "12")
    );
}

#[tokio::test]
async fn the_operations_reads_answer_their_message() {
    let s = MockServer::start().await;
    Mock::given(body_string_contains("query PodsStatus"))
        .respond_with(data(&json!({ "pods": { "status": "UP" } })))
        .mount(&s)
        .await;
    Mock::given(body_string_contains("query Pods "))
        .respond_with(data(&json!({ "pods": crate::fixtures::pods_json() })))
        .mount(&s)
        .await;
    Mock::given(body_string_contains("accountLimits"))
        .respond_with(data(&json!({ "accountLimits": [] })))
        .mount(&s)
        .await;
    Mock::given(body_string_contains("githubRateLimits"))
        .respond_with(
            wiremock::ResponseTemplate::new(503).set_body_json(json!({ "error": "busy" })),
        )
        .mount(&s)
        .await;
    let (mut e, mut rx) = exec(&s);
    e.run(vec![Effect::LoadPodsStatus]);
    assert!(matches!(rx.recv().await, Some(Msg::PodsStatus(Ok(st))) if st == "UP"));
    e.run(vec![Effect::LoadPods(5)]);
    assert!(matches!(rx.recv().await, Some(Msg::Pods(5, Ok(p))) if p == crate::fixtures::pods()));
    e.run(vec![Effect::LoadLimits(6)]);
    assert!(
        matches!(rx.recv().await, Some(Msg::Limits(6, Ok(a), Err(g))) if a.is_empty() && g.to_string() == "Gordon is unavailable: busy")
    );
}

#[tokio::test]
async fn a_build_output_read_resumes_after_the_position_held() {
    let s = MockServer::start().await;
    Mock::given(body_partial_json(
        json!({ "variables": { "name": "build-3" } }),
    ))
    .respond_with(data(&json!({ "buildOutput": {
        "taskUid": "u1", "runName": "build-3", "events": 8, "ended": "" } })))
    .mount(&s)
    .await;
    // Only a read after the held position answers: an Executor that drops
    // held reads from the start and gets no answer.
    Mock::given(body_partial_json(
        json!({ "variables": { "uid": "u1", "after": "7" } }),
    ))
    .respond_with(data(&json!({ "runEvents": {
        "events": [{ "pos": "8", "event": "{}" }], "next": null } })))
    .mount(&s)
    .await;
    let (mut e, mut rx) = exec(&s);
    e.run(vec![Effect::LoadBuildOutput {
        name: "build-3".into(),
        held: Some(("u1".into(), "7".into())),
        read: 8,
    }]);
    let Some(Msg::BuildOutput(8, Ok(Some(got)))) = rx.recv().await else {
        panic!("not the build output of read 8");
    };
    let pos: Vec<&str> = got.events.iter().map(|e| e.pos.as_str()).collect();
    assert_eq!(pos, vec!["8"]);
}

#[tokio::test]
async fn a_build_cancel_and_its_outcome_answer_with_their_key() {
    let s = MockServer::start().await;
    Mock::given(body_partial_json(
        json!({ "variables": { "id": "3", "key": "k1" } }),
    ))
    .respond_with(data(
        &json!({ "cancelBuild": { "build": "3", "duplicate": false } }),
    ))
    .mount(&s)
    .await;
    Mock::given(body_partial_json(json!({ "variables": { "key": "k1" } })))
        .respond_with(data(&json!({ "cancelBuildOutcome": {
            "state": "RECORDED", "unchanged": false, "reason": null } })))
        .mount(&s)
        .await;
    let (mut e, mut rx) = exec(&s);
    e.run(vec![Effect::CancelBuild {
        id: "3".into(),
        key: "k1".into(),
    }]);
    assert!(
        matches!(rx.recv().await, Some(Msg::CancelBuildSent(k, Ok(r))) if k == "k1" && r.build == "3")
    );
    e.run(vec![Effect::PollCancelBuild {
        key: "k1".into(),
        after: Duration::ZERO,
    }]);
    assert!(
        matches!(rx.recv().await, Some(Msg::CancelBuildOutcome(k, Ok(o))) if k == "k1" && o.state == "RECORDED")
    );
}

#[tokio::test(start_paused = true)]
async fn a_poll_timer_answers_once_its_time_has_passed() {
    const AFTER: Duration = Duration::from_secs(10);
    const EARLY: Duration = Duration::from_millis(9999);
    let (tx, mut rx) = mpsc::channel(16);
    let mut e = Executor::new(client("http://127.0.0.1:9"), tx, no_alerts(), None);
    e.run(vec![Effect::PollTimer {
        poll: 3,
        after: AFTER,
    }]);
    assert!(
        tokio::time::timeout(EARLY, rx.recv()).await.is_err(),
        "not before its time"
    );
    assert!(matches!(rx.recv().await, Some(Msg::PollTimer(3))));
}

#[tokio::test]
async fn the_builds_subscription_tags_its_updates_and_a_new_one_or_a_stop_aborts_it() {
    let s = MockServer::start().await;
    Mock::given(path("/api/graphql"))
        .respond_with(sse("").set_delay(HELD))
        .mount(&s)
        .await;
    let (mut e, mut rx) = exec(&s);
    e.run(vec![Effect::FollowBuilds(1)]);
    assert!(matches!(
        rx.recv().await,
        Some(Msg::Builds(1, BuildsUpdate::Status(Status::Connecting)))
    ));
    e.run(vec![Effect::FollowBuilds(2)]);
    assert!(matches!(
        rx.recv().await,
        Some(Msg::Builds(2, BuildsUpdate::Status(Status::Connecting)))
    ));
    e.run(vec![Effect::StopBuilds]);
    assert!(e.builds.is_none());
    drop(e);
    let closed = tokio::time::timeout(ABORT_BOUND, rx.recv()).await;
    assert!(
        matches!(closed, Ok(None)),
        "the replaced subscription was not aborted"
    );
}

#[tokio::test]
async fn task_creation_effects_answer_their_number_edit_or_key() {
    use crate::api::newtask::NewTask;
    use crate::app::newtask::NewTaskEffect;
    let s = MockServer::start().await;
    let parsed = json!({"parseQuickAdd": {"line": "fix", "title": "fix", "project": "g",
        "agent": null, "mode": "DO", "effort": null, "cores": null, "memory": null,
        "local": false, "manualSteps": false, "autoMerge": false, "ok": true, "problems": [],
        "relations": [], "chips": []}});
    for (matcher, answer) in [
        (
            json!({"variables": {"line": "fix", "project": "g"}}),
            parsed,
        ),
        (
            json!({"variables": {"key": "k1", "title": "fix"}}),
            json!({"createTask": {"project": "g", "command": "create-task", "duplicate": false}}),
        ),
        (
            json!({"variables": {"project": "g", "key": "k2"}}),
            json!({"createTaskOutcome": {"state": "RECORDED", "unchanged": false, "reason": null}}),
        ),
        (
            json!({"variables": {"query": "fix"}}),
            json!({"searchTasks": [{"id": "77", "project": "g", "title": "fix", "status": "BACKLOG",
                "mode": "DO", "agent": null, "updatedAt": "2026-12-23T10:00:00Z", "tags": []}]}),
        ),
    ] {
        Mock::given(body_partial_json(matcher))
            .respond_with(data(&answer))
            .mount(&s)
            .await;
    }
    Mock::given(body_string_contains("newTaskOptions"))
        .respond_with(data(&json!({"newTaskOptions": []})))
        .mount(&s)
        .await;
    let (mut e, mut rx) = exec(&s);
    let run = |e: &mut Executor, fx: NewTaskEffect| e.run(vec![Effect::NewTask(fx)]);
    run(&mut e, NewTaskEffect::LoadOptions(5));
    assert!(matches!(rx.recv().await, Some(Msg::NewTaskOptions(5, Ok(o))) if o.is_empty()));
    run(
        &mut e,
        NewTaskEffect::QuickAddTimer {
            edit: 6,
            after: Duration::ZERO,
        },
    );
    assert!(matches!(rx.recv().await, Some(Msg::QuickAddTimer(6))));
    let (line, project) = ("fix".into(), Some("g".into()));
    run(
        &mut e,
        NewTaskEffect::Parse {
            line,
            project,
            edit: 7,
        },
    );
    assert!(matches!(rx.recv().await, Some(Msg::QuickAdd(7, Ok(q))) if q.title == "fix"));
    let task = NewTask {
        project: "g".into(),
        title: "fix".into(),
        description: String::new(),
        fields: crate::api::newtask::Fields::default(),
    };
    let key = "k1".to_string();
    run(
        &mut e,
        NewTaskEffect::Create {
            key,
            task: Box::new(task),
        },
    );
    assert!(
        matches!(rx.recv().await, Some(Msg::CreateSent(k, Ok(r))) if k == "k1" && !r.duplicate)
    );
    let (project, key) = ("g".to_string(), "k2".to_string());
    run(
        &mut e,
        NewTaskEffect::PollOutcome {
            project,
            key,
            after: Duration::ZERO,
        },
    );
    assert!(
        matches!(rx.recv().await, Some(Msg::CreateOutcome(k, Ok(o))) if k == "k2" && o.state == "RECORDED")
    );
    let (key, project, title) = ("k3".to_string(), "g".to_string(), "fix".to_string());
    run(
        &mut e,
        NewTaskEffect::Find {
            key,
            project,
            title,
        },
    );
    assert!(
        matches!(rx.recv().await, Some(Msg::CreatedFound(k, Ok(Some(id)))) if k == "k3" && id == "77")
    );
}

#[tokio::test]
async fn subtask_reads_answer_their_page_and_request() {
    use crate::app::proposals::{SubtasksEffect, SubtasksMsg};
    let s = MockServer::start().await;
    let row = |id: &str| {
        json!({"id": id, "project": "gordon", "title": "T", "status": "RUNNING", "mode": "DO",
            "agent": null, "updatedAt": "2026-12-23T10:00:00Z"})
    };
    Mock::given(body_string_contains("taskGraph"))
        .respond_with(data(&json!({"taskGraph": {"task": row("151"),
            "subtasks": [row("152")], "edges": [], "lastMessages": [],
            "schedule": {"parallel": false, "nodes": []}}})))
        .mount(&s)
        .await;
    Mock::given(body_string_contains("ownProposal"))
        .respond_with(data(
            &json!({"task": {"id": "152", "title": "T", "status": "BACKLOG",
            "ownProposal": {"id": "p7", "state": "PROPOSED",
                "parent": {"id": "151", "title": "P"}}}}),
        ))
        .mount(&s)
        .await;
    let (mut e, mut rx) = exec(&s);
    e.run(vec![Effect::Subtasks(SubtasksEffect::LoadGraph {
        id: "151".into(),
        generation: 3,
        request: 7,
    })]);
    assert!(matches!(
        rx.recv().await,
        Some(Msg::Subtasks(SubtasksMsg::Graph {
            generation: 3,
            request: 7,
            result: Ok(Some(g)),
        })) if g.task.id == "151" && g.subtasks[0].id == "152"
    ));
    e.run(vec![Effect::Subtasks(SubtasksEffect::LoadProposal {
        id: "152".into(),
        request: 8,
    })]);
    assert!(matches!(
        rx.recv().await,
        Some(Msg::Subtasks(SubtasksMsg::Proposal(8, Ok(Some(t)))))
            if t.id == "152" && t.own_proposal.as_ref().is_some_and(|p| p.id == "p7")
    ));
}
