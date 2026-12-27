use std::sync::{Arc, Mutex};

use serde_json::json;
use wiremock::matchers::{body_string_contains, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;
use crate::fixtures::{builds, builds_json, client, sse};

const GRAPHQL: &str = "/api/graphql";
const BAD_TOKEN: &str = "missing, invalid, expired or revoked API token";

/// Follows the subscription on s to its end: every update, and the
/// waits between attempts (none waited for real).
async fn run(s: &MockServer) -> (Vec<BuildsUpdate>, Vec<Duration>) {
    let (tx, mut rx) = mpsc::channel(64);
    let waits = Arc::new(Mutex::new(Vec::new()));
    let w = waits.clone();
    let wait = move |d| {
        w.lock().unwrap().push(d);
        std::future::ready(())
    };
    follow_with(client(&s.uri()), tx, wait).await;
    let mut got = Vec::new();
    while let Ok(u) = rx.try_recv() {
        got.push(u);
    }
    let waits = waits.lock().unwrap().clone();
    (got, waits)
}

fn next(answer: &serde_json::Value) -> String {
    format!("event: next\ndata: {answer}\n\n")
}

const COMPLETE: &str = "event: complete\n\n";

/// The refusal that ends every test's stream.
async fn then_refuse(s: &MockServer) {
    Mock::given(path(GRAPHQL))
        .respond_with(ResponseTemplate::new(401).set_body_json(json!({ "error": BAD_TOKEN })))
        .mount(s)
        .await;
}

fn stopped() -> BuildsUpdate {
    BuildsUpdate::Status(Status::Stopped(format!(
        "Gordon refused the API token: {BAD_TOKEN}"
    )))
}

fn retrying(wait: Duration, reason: &str) -> BuildsUpdate {
    BuildsUpdate::Status(Status::Retrying {
        wait,
        reason: reason.into(),
    })
}

#[tokio::test]
async fn answers_are_sent_and_a_stream_ended_after_one_reconnects_after_the_planned_wait() {
    let s = MockServer::start().await;
    let body = format!(
        ": ping\n\n{}{COMPLETE}",
        next(&json!({ "data": { "builds": builds_json() } }))
    );
    Mock::given(method("POST"))
        .and(path(GRAPHQL))
        .and(header("accept", "text/event-stream"))
        .and(body_string_contains("subscription Builds"))
        .respond_with(sse(&body))
        .up_to_n_times(1)
        .mount(&s)
        .await;
    then_refuse(&s).await;
    let (got, waits) = run(&s).await;
    assert_eq!(
        got,
        vec![
            BuildsUpdate::Status(Status::Connecting),
            BuildsUpdate::Status(Status::Open),
            BuildsUpdate::Builds(builds()),
            BuildsUpdate::Status(Status::Connecting),
            stopped(),
        ]
    );
    assert_eq!(waits, vec![policy::INITIAL_DELAY]);
}

#[tokio::test]
async fn an_error_answer_retries_with_its_message_and_the_wait_doubles() {
    let s = MockServer::start().await;
    let errors = next(&json!({ "data": null, "errors": [{ "message": "unavailable" }] }));
    Mock::given(path(GRAPHQL))
        .respond_with(sse(&errors))
        .up_to_n_times(1)
        .mount(&s)
        .await;
    Mock::given(path(GRAPHQL))
        .respond_with(sse(COMPLETE))
        .up_to_n_times(1)
        .mount(&s)
        .await;
    then_refuse(&s).await;
    let (got, waits) = run(&s).await;
    assert_eq!(got[2], retrying(policy::INITIAL_DELAY, "unavailable"));
    assert_eq!(
        got[5],
        retrying(
            policy::INITIAL_DELAY * 2,
            "the stream ended without an answer"
        )
    );
    assert_eq!(got.last(), Some(&stopped()));
    assert_eq!(
        waits,
        vec![policy::INITIAL_DELAY, policy::INITIAL_DELAY * 2]
    );
}

#[tokio::test]
async fn a_busy_server_and_a_stream_of_keepalives_alone_retry() {
    let s = MockServer::start().await;
    Mock::given(path(GRAPHQL))
        .respond_with(ResponseTemplate::new(503).set_body_json(json!({ "error": "busy" })))
        .up_to_n_times(1)
        .mount(&s)
        .await;
    Mock::given(path(GRAPHQL))
        .respond_with(sse(": ping\n\n"))
        .up_to_n_times(1)
        .mount(&s)
        .await;
    then_refuse(&s).await;
    let (got, waits) = run(&s).await;
    assert_eq!(
        got[1],
        retrying(policy::INITIAL_DELAY, "Gordon is unavailable: busy")
    );
    assert_eq!(
        got[4],
        retrying(
            policy::INITIAL_DELAY * 2,
            "the stream ended without an answer"
        )
    );
    assert_eq!(
        waits,
        vec![policy::INITIAL_DELAY, policy::INITIAL_DELAY * 2]
    );
}

#[tokio::test]
async fn a_dropped_reader_ends_the_follow() {
    let s = MockServer::start().await;
    let (tx, rx) = mpsc::channel(1);
    drop(rx);
    follow_with(client(&s.uri()), tx, |_| std::future::ready(())).await;
    assert!(s.received_requests().await.unwrap().is_empty());
}

#[test]
fn decode_reads_the_builds_or_says_why_there_are_none() {
    let ok = json!({ "data": { "builds": builds_json() } }).to_string();
    assert_eq!(decode(&ok), Ok(builds()));
    assert_eq!(
        decode(r#"{"data":null}"#),
        Err("a builds answer without data".to_string())
    );
    let two = r#"{"errors":[{"message":"a"},{"message":"b"}]}"#;
    assert_eq!(decode(two), Err("a; b".to_string()));
    assert!(
        decode("not json")
            .unwrap_err()
            .starts_with("an unreadable builds answer: ")
    );
}
