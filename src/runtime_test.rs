use std::time::Duration;

use serde_json::json;
use wiremock::matchers::{body_partial_json, body_string_contains, path};
use wiremock::{Mock, MockServer};

use super::*;
use crate::alert::{Alert, Alerter};
use crate::api::model::CommandReceipt;
use crate::fixtures::{Shared, client, data, no_alerts, sse};
use crate::stream::{Status, Update};

/// A stream answer that would hold the connection far past any test.
const HELD: Duration = Duration::from_secs(3600);

fn exec(s: &MockServer) -> (Executor, mpsc::Receiver<Msg>) {
    let (tx, rx) = mpsc::channel(16);
    (Executor::new(client(&s.uri()), tx, no_alerts()), rx)
}

#[tokio::test]
async fn reads_answer_their_message() {
    let s = MockServer::start().await;
    Mock::given(body_partial_json(
        json!({"query": "query Projects { projects }"}),
    ))
    .respond_with(data(&json!({"projects": ["gordon"]})))
    .mount(&s)
    .await;
    Mock::given(body_partial_json(
        json!({"query": "query ChatProjects { chatProjects }"}),
    ))
    .respond_with(data(&json!({"chatProjects": ["puckdb"]})))
    .mount(&s)
    .await;
    let (mut e, mut rx) = exec(&s);
    e.run(vec![Effect::LoadProjects]);
    assert!(matches!(rx.recv().await, Some(Msg::Projects(Ok(p))) if p == vec!["gordon"]));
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
    let mut e = Executor::new(client("http://127.0.0.1:9"), tx, no_alerts());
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
    assert!(matches!(rx.recv().await, Some(Msg::Marked(Some(t), Ok(1))) if t == "151"));
    e.run(vec![Effect::MarkRead {
        up_to: "40".into(),
        task: None,
    }]);
    assert!(matches!(rx.recv().await, Some(Msg::Marked(None, Ok(3)))));
}

#[tokio::test]
async fn an_alert_is_written_to_the_terminal_in_the_configured_mode() {
    let (tx, _rx) = mpsc::channel(16);
    let out = Shared::default();
    let alerter = Alerter::new(Alert::Osc777, Box::new(out.clone()));
    let mut e = Executor::new(client("http://127.0.0.1:9"), tx, alerter);
    e.run(vec![Effect::Alert("2 new notifications".into())]);
    assert_eq!(
        out.written(),
        b"\x1b]777;notify;Gordon;2 new notifications\x07"
    );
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
