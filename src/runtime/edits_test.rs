use std::time::Duration;

use serde_json::json;
use tokio::sync::mpsc;
use wiremock::matchers::body_partial_json;
use wiremock::{Mock, MockServer};

use super::*;
use crate::fixtures::{client, data, no_alerts, summary};

fn exec(s: &MockServer) -> (Executor, mpsc::Receiver<Msg>) {
    let (tx, rx) = mpsc::channel(16);
    (Executor::new(client(&s.uri()), tx, no_alerts(), None), rx)
}

fn description(text: &str) -> serde_json::Value {
    json!({"id": "151", "description": text, "descriptionFormat": "MARKDOWN"})
}

#[tokio::test]
async fn the_description_is_read_and_written_answering_its_request() {
    let s = MockServer::start().await;
    Mock::given(body_partial_json(
        json!({"variables": {"id": "151", "description": "new"}}),
    ))
    .respond_with(data(&json!({"editDescription": description("new")})))
    .mount(&s)
    .await;
    Mock::given(body_partial_json(json!({"variables": {"id": "151"}})))
        .respond_with(data(&json!({"task": description("old")})))
        .mount(&s)
        .await;
    let (mut e, mut rx) = exec(&s);
    e.run(vec![Effect::Edits(EditsEffect::ReadDescription {
        id: "151".into(),
        request: 4,
    })]);
    let Some(Msg::Edits(EditsMsg::DescriptionRead(4, Ok(Some(d))))) = rx.recv().await else {
        panic!("not the read's answer")
    };
    assert_eq!(d.description.as_deref(), Some("old"));
    e.run(vec![Effect::Edits(EditsEffect::SaveDescription {
        id: "151".into(),
        text: "new".into(),
        request: 5,
    })]);
    let Some(Msg::Edits(EditsMsg::DescriptionSaved(5, Ok(d)))) = rx.recv().await else {
        panic!("not the save's answer")
    };
    assert_eq!(d.description.as_deref(), Some("new"));
}

#[tokio::test]
async fn a_search_answers_its_edit_and_a_timer_fires_once_its_time_passed() {
    let s = MockServer::start().await;
    Mock::given(body_partial_json(json!({"variables": {"query": "tui"}})))
        .respond_with(data(&json!({"searchTasks": [{
            "id": "12", "project": "gordon", "title": "TUI keys", "status": "WAITING_ON_YOU",
            "mode": "DO", "agent": "claude-opus", "updatedAt": "2026-12-23T10:00:00Z", "tags": []
        }]})))
        .mount(&s)
        .await;
    let (mut e, mut rx) = exec(&s);
    e.run(vec![Effect::Edits(EditsEffect::Find {
        query: "tui".into(),
        edit: 9,
    })]);
    let Some(Msg::Edits(EditsMsg::Found(9, Ok((tasks, false))))) = rx.recv().await else {
        panic!("not the search's answer")
    };
    assert_eq!(tasks, [summary("12", "TUI keys")]);
    e.run(vec![Effect::Edits(EditsEffect::FindTimer {
        edit: 3,
        after: Duration::ZERO,
    })]);
    assert!(matches!(
        rx.recv().await,
        Some(Msg::Edits(EditsMsg::FindTimer(3)))
    ));
}

#[test]
fn the_reply_box_and_the_description_editor_each_get_the_editors_answer() {
    let reply = Effect::Edit {
        generation: 2,
        text: "a".into(),
    };
    let (text, answer) = editing(&reply).expect("the reply box's text");
    assert_eq!(text, "a");
    assert!(matches!(answer(Ok("b".into())), Msg::Edited(2, Ok(t)) if t == "b"));
    let desc = Effect::Edits(EditsEffect::External { text: "d".into() });
    let (text, answer) = editing(&desc).expect("the description's text");
    assert_eq!(text, "d");
    assert!(matches!(
        answer(Err("vi: exit 1".into())),
        Msg::Edits(EditsMsg::External(Err(e))) if e == "vi: exit 1"
    ));
    assert!(editing(&Effect::StopFollow).is_none());
}
