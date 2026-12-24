use serde_json::json;
use wiremock::matchers::{body_partial_json, body_string_contains};
use wiremock::{Mock, MockServer};

use super::*;
use crate::api::infra::model::PodResources;
use crate::fixtures::{client, data, pods_json};

fn stream_json(uid: &str, ended: &str) -> serde_json::Value {
    json!({ "taskUid": uid, "runName": "build-3", "events": 2, "ended": ended })
}

fn event(pos: &str) -> serde_json::Value {
    json!({ "pos": pos, "event": format!(r#"{{"kind":"raw","raw":{{"text":"line {pos}"}}}}"#) })
}

async fn header_answers(s: &MockServer, stream: serde_json::Value) {
    Mock::given(body_partial_json(
        json!({ "variables": { "name": "build-3" } }),
    ))
    .respond_with(data(&json!({ "buildOutput": stream })))
    .expect(1)
    .mount(s)
    .await;
}

async fn page_answers(s: &MockServer, after: serde_json::Value, events: &[&str], next: bool) {
    let page = json!({
        "events": events.iter().map(|p| event(p)).collect::<Vec<_>>(),
        "next": next.then(|| events.last().unwrap().to_string()),
    });
    Mock::given(body_partial_json(
        json!({ "variables": { "uid": "u1", "after": after, "limit": OUTPUT_PAGE } }),
    ))
    .respond_with(data(&json!({ "runEvents": page })))
    .expect(1)
    .mount(s)
    .await;
}

#[tokio::test]
async fn build_output_reads_the_header_then_every_page_after_the_position_held() {
    let s = MockServer::start().await;
    header_answers(&s, stream_json("u1", "")).await;
    page_answers(&s, json!("7"), &["8", "9"], true).await;
    page_answers(&s, json!("9"), &["10"], false).await;
    let got = build_output(&client(&s.uri()), "build-3", Some(("u1", "7")))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(got.stream.task_uid, "u1");
    let pos: Vec<&str> = got.events.iter().map(|e| e.pos.as_str()).collect();
    assert_eq!(pos, vec!["8", "9", "10"]);
    assert!(!got.more);
}

#[tokio::test]
async fn build_output_of_another_stream_reads_it_from_its_start() {
    let s = MockServer::start().await;
    header_answers(&s, stream_json("u1", "run_finished")).await;
    page_answers(&s, json!(null), &["1"], false).await;
    let got = build_output(&client(&s.uri()), "build-3", Some(("u0", "7")))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        got.events,
        vec![StoredEvent {
            pos: "1".into(),
            event: r#"{"kind":"raw","raw":{"text":"line 1"}}"#.into()
        }]
    );
    assert_eq!(got.stream.ended, "run_finished");
}

#[tokio::test]
async fn build_output_stops_at_its_page_cap_and_says_more_is_stored() {
    let s = MockServer::start().await;
    header_answers(&s, stream_json("u1", "")).await;
    let page = json!({ "events": [event("5")], "next": "5" });
    Mock::given(body_string_contains("runEvents"))
        .respond_with(data(&json!({ "runEvents": page })))
        .expect(u64::try_from(MAX_OUTPUT_PAGES).unwrap())
        .mount(&s)
        .await;
    let got = build_output(&client(&s.uri()), "build-3", None)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(got.events.len(), MAX_OUTPUT_PAGES);
    assert!(got.more);
}

#[tokio::test]
async fn build_output_is_none_while_gordon_holds_no_stream() {
    let s = MockServer::start().await;
    header_answers(&s, json!(null)).await;
    let got = build_output(&client(&s.uri()), "build-3", None).await;
    assert_eq!(got, Ok(None));
}

#[tokio::test]
async fn cancel_build_sends_the_id_and_key_and_reads_its_outcome() {
    let s = MockServer::start().await;
    Mock::given(body_partial_json(
        json!({ "variables": { "id": "b-3", "key": "k" } }),
    ))
    .respond_with(data(
        &json!({ "cancelBuild": { "build": "b-3", "duplicate": true } }),
    ))
    .expect(1)
    .mount(&s)
    .await;
    Mock::given(body_string_contains("cancelBuildOutcome"))
        .respond_with(data(&json!({ "cancelBuildOutcome": {
            "state": "REFUSED", "unchanged": false, "reason": "build-finished" } })))
        .expect(1)
        .mount(&s)
        .await;
    let c = client(&s.uri());
    let r = cancel_build(&c, "b-3", "k").await.unwrap();
    assert_eq!(
        r,
        CancelBuildReceipt {
            build: "b-3".into(),
            duplicate: true
        }
    );
    let o = cancel_build_outcome(&c, "k").await.unwrap();
    assert_eq!(
        (o.state.as_str(), o.reason.as_deref()),
        ("REFUSED", Some("build-finished"))
    );
}

#[tokio::test]
async fn pods_and_their_status_are_read() {
    let s = MockServer::start().await;
    Mock::given(body_string_contains("query PodsStatus"))
        .respond_with(data(&json!({ "pods": { "status": "OFF" } })))
        .mount(&s)
        .await;
    Mock::given(body_string_contains("query Pods "))
        .respond_with(data(&json!({ "pods": pods_json() })))
        .mount(&s)
        .await;
    let c = client(&s.uri());
    assert_eq!(pods_status(&c).await, Ok("OFF".to_string()));
    let p = pods(&c).await.unwrap();
    assert_eq!(p.status, "UP");
    assert_eq!(p.pods.len(), 2);
    let run = &p.pods[0];
    assert_eq!(run.task_id.as_deref(), Some("151"));
    assert_eq!(
        run.usage,
        Some(PodResources {
            cpu_millis: 250,
            memory_bytes: 512 << 20
        })
    );
    assert_eq!(
        run.limits,
        PodResources {
            cpu_millis: 2000,
            memory_bytes: 4 << 30
        }
    );
    assert_eq!(p.pods[1].task_id, None);
    assert_eq!(p.pods[1].usage, None);
}

#[tokio::test]
async fn the_limits_are_read_apart() {
    let s = MockServer::start().await;
    let account = json!({ "credential": "claude-oauth-primary", "runner": "claude-code",
        "account": "primary", "default": true, "state": "LIMITED", "lastSuccessAt": null,
        "windows": [{ "type": "five_hour", "resetsAt": "2026-12-23T15:00:00Z",
            "resetKnown": true, "active": true }],
        "usage": { "state": "WARNING", "plan": "max", "readAt": "2026-12-23T10:00:00Z",
            "error": "", "windows": [{ "type": "weekly", "usedPercent": 82.5, "resetsAt": null }] } });
    Mock::given(body_string_contains("accountLimits"))
        .respond_with(data(&json!({ "accountLimits": [account] })))
        .mount(&s)
        .await;
    let gh = json!({ "resource": "core", "limit": 5000, "remaining": 4000, "used": 1000,
        "resetsAt": "2026-12-23T11:00:00Z", "readAt": "2026-12-23T10:00:00Z" });
    Mock::given(body_string_contains("githubRateLimits"))
        .respond_with(data(&json!({ "githubRateLimits": [gh] })))
        .mount(&s)
        .await;
    let c = client(&s.uri());
    let a = account_limits(&c).await.unwrap();
    assert_eq!(a[0].account.as_deref(), Some("primary"));
    assert_eq!(a[0].windows[0].kind, "five_hour");
    let usage = a[0].usage.as_ref().unwrap();
    assert!((usage.windows[0].used_percent - 82.5).abs() < f64::EPSILON);
    assert_eq!(usage.windows[0].resets_at, None);
    let g = github_rate_limits(&c).await.unwrap();
    assert_eq!((g[0].resource.as_str(), g[0].remaining), ("core", 4000));
}
