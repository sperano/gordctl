use serde_json::json;
use wiremock::matchers::{body_json, body_partial_json};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;
use crate::fixtures::{client, data, summary};

/// A project's options as Gordon answers them.
fn options_json() -> serde_json::Value {
    json!({"newTaskOptions": [{
        "project": "gordctl", "defaultAgent": "claude-opus", "defaultMode": "DO",
        "defaultEffort": null, "modes": ["DO", "ASK"], "defaultAutoMerge": true,
        "opsTargets": [],
        "agents": [{"name": "claude-opus", "efforts": ["low", "high"],
                    "accounts": [{"name": "primary", "default": true}]}],
        "cores": [{"name": "small", "default": true}],
        "memory": []
    }]})
}

#[tokio::test]
async fn options_decode_every_field_the_form_offers() {
    let s = MockServer::start().await;
    Mock::given(body_partial_json(
        json!({"query": OPTIONS_QUERY, "variables": {}}),
    ))
    .respond_with(data(&options_json()))
    .mount(&s)
    .await;
    let got = options(&client(&s.uri())).await.unwrap();
    let want = NewTaskProject {
        project: "gordctl".into(),
        default_agent: Some("claude-opus".into()),
        default_mode: "DO".into(),
        default_effort: None,
        modes: vec!["DO".into(), "ASK".into()],
        default_auto_merge: true,
        ops_targets: vec![],
        agents: vec![NewTaskAgent {
            name: "claude-opus".into(),
            efforts: vec!["low".into(), "high".into()],
            accounts: vec![Choice {
                name: "primary".into(),
                default: true,
            }],
        }],
        cores: vec![Choice {
            name: "small".into(),
            default: true,
        }],
        memory: vec![],
    };
    assert_eq!(got, vec![want]);
}

#[tokio::test]
async fn a_line_is_parsed_with_the_project_of_a_line_naming_none() {
    let s = MockServer::start().await;
    let parsed = json!({"parseQuickAdd": {
        "line": "fix it @codex", "title": "fix it", "project": "gordctl", "agent": "codex",
        "mode": "DO", "effort": null, "cores": null, "memory": null, "local": false,
        "manualSteps": false, "autoMerge": true, "ok": true, "problems": [],
        "relations": [{"kind": "PARENT", "task": "12", "title": "Parent"}],
        "chips": [{"kind": "AGENT", "start": 7, "end": 13, "text": "@codex", "value": "codex",
                   "detail": null, "error": null}]
    }});
    Mock::given(body_partial_json(
        json!({"variables": {"line": "fix it @codex", "project": "gordctl"}}),
    ))
    .respond_with(data(&parsed))
    .mount(&s)
    .await;
    let q = parse_quick_add(&client(&s.uri()), "fix it @codex", Some("gordctl"))
        .await
        .unwrap();
    assert_eq!(q.title, "fix it");
    assert_eq!(q.agent.as_deref(), Some("codex"));
    assert!(q.auto_merge && q.ok);
    assert_eq!(
        q.relations,
        vec![QuickAddRelation {
            kind: "PARENT".into(),
            task: "12".into(),
            title: "Parent".into()
        }]
    );
    assert_eq!(
        q.chips,
        vec![Chip {
            kind: "AGENT".into(),
            text: "@codex".into(),
            value: Some("codex".into()),
            detail: None,
            error: None
        }]
    );
}

#[tokio::test]
async fn a_create_sends_only_the_fields_set_under_its_key() {
    let s = MockServer::start().await;
    let task = NewTask {
        project: "gordctl".into(),
        title: "Fix it".into(),
        description: "why".into(),
        fields: Fields {
            mode: Some("DO".into()),
            effort: Some("high".into()),
            auto_merge: true,
            relations: vec![Relation {
                kind: "PARENT".into(),
                other: "12".into(),
            }],
            ..Fields::default()
        },
    };
    Mock::given(body_json(json!({
        "query": CREATE_MUTATION,
        "variables": {"project": "gordctl", "key": "k1", "title": "Fix it", "description": "why",
            "fields": {"mode": "DO", "effort": "high", "local": false, "manualSteps": false,
                "autoMerge": true, "relations": [{"kind": "PARENT", "other": "12"}],
                "send": false}}
    })))
    .respond_with(data(
        &json!({"createTask": {"project": "gordctl", "command": "create-task", "duplicate": true}}),
    ))
    .mount(&s)
    .await;
    let r = create_task(&client(&s.uri()), &task, "k1").await.unwrap();
    assert_eq!(
        r,
        CreateReceipt {
            project: "gordctl".into(),
            command: "create-task".into(),
            duplicate: true
        }
    );
}

#[tokio::test]
async fn an_outcome_is_read_by_project_and_key() {
    let s = MockServer::start().await;
    Mock::given(body_partial_json(
        json!({"variables": {"project": "gordctl", "key": "k1"}}),
    ))
    .respond_with(data(
        &json!({"createTaskOutcome": {"state": "REFUSED", "unchanged": false, "reason": "no-agent"}}),
    ))
    .mount(&s)
    .await;
    let o = create_outcome(&client(&s.uri()), "gordctl", "k1")
        .await
        .unwrap();
    assert_eq!(o.state, "REFUSED");
    assert_eq!(o.reason.as_deref(), Some("no-agent"));
}

/// A task row of project, titled title.
fn row(id: &str, project: &str, title: &str) -> serde_json::Value {
    json!({"id": id, "project": project, "title": title, "status": "BACKLOG", "mode": "DO",
        "agent": null, "updatedAt": "2026-12-23T10:00:00Z", "tags": []})
}

#[tokio::test]
async fn the_created_task_is_the_newest_of_its_project_and_exact_title() {
    let s = MockServer::start().await;
    let found = json!({"searchTasks": [
        row("9", "gordctl", "Fix it"),
        row("100", "gordctl", "Fix it"),
        row("101", "gordon", "Fix it"),
        row("102", "gordctl", "Fix it again"),
    ]});
    Mock::given(body_partial_json(json!({"variables": {"query": "Fix it"}})))
        .respond_with(data(&found))
        .mount(&s)
        .await;
    let c = client(&s.uri());
    assert_eq!(
        find_created(&c, "gordctl", "Fix it").await.unwrap(),
        Some("100".into())
    );
    assert_eq!(find_created(&c, "puckdb", "Fix it").await.unwrap(), None);
}

#[tokio::test]
async fn a_failed_search_is_the_finds_error() {
    let s = MockServer::start().await;
    Mock::given(body_partial_json(json!({"variables": {"query": "x"}})))
        .respond_with(ResponseTemplate::new(503))
        .mount(&s)
        .await;
    let r = find_created(&client(&s.uri()), "gordctl", "x").await;
    assert!(matches!(r, Err(ApiError::Unavailable(_))), "{r:?}");
}

#[test]
fn a_long_title_is_searched_by_its_start_cut_on_a_character() {
    // 199 bytes, then a two-byte character across the limit.
    let title = format!("{}é tail", "a".repeat(MAX_SEARCH_BYTES - 1));
    assert_eq!(search_query(&title), "a".repeat(MAX_SEARCH_BYTES - 1));
    assert_eq!(search_query("  short  "), "short");
}

#[test]
fn newest_compares_ids_as_numbers() {
    let found = vec![summary("99", "t"), summary("100", "t"), summary("98", "t")];
    assert_eq!(newest(&found, "gordon", "t"), Some("100".into()));
}
