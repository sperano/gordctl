use super::*;

use apollo_compiler::{ExecutableDocument, Schema};
use serde_json::json;
use wiremock::matchers::body_partial_json;
use wiremock::{Mock, MockServer};

use crate::fixtures::{client, data};

/// Gordon's schema, copied from its internal/graph at the commit in
/// `schema/VERSION`, relative to the crate.
const SCHEMA_DIR: &str = "schema";

/// The copy of Gordon's schema, its files read in name order.
fn schema() -> apollo_compiler::validation::Valid<Schema> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(SCHEMA_DIR);
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "graphqls"))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no schema file in {}", dir.display());
    let mut builder = Schema::builder();
    for f in &files {
        builder = builder.parse(std::fs::read_to_string(f).unwrap(), f);
    }
    builder.build().unwrap().validate().unwrap()
}

#[test]
fn every_operation_fits_gordons_schema() {
    let schema = schema();
    for (i, d) in documents().iter().enumerate() {
        let r =
            ExecutableDocument::parse_and_validate(&schema, d, format!("operation-{i}.graphql"));
        assert!(r.is_ok(), "{d}\n{}", r.unwrap_err().errors);
    }
}

#[test]
fn the_schema_check_refuses_an_unknown_field() {
    let r = ExecutableDocument::parse_and_validate(
        &schema(),
        "query Q { projects nope }",
        "bad.graphql",
    );
    let errors = r.unwrap_err().errors.to_string();
    assert!(
        errors.contains("type `Query` does not have a field `nope`"),
        "{errors}"
    );
}

#[test]
fn every_operation_is_named_once() {
    let names: Vec<String> = documents()
        .iter()
        .map(|d| d.split(['(', ' ', '{']).nth(1).unwrap().to_string())
        .collect();
    let mut unique = names.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), names.len(), "{names:?}");
}

#[test]
fn message_keys_are_gordons() {
    assert_eq!(message_key("151", "k-1"), "command/task/151/web-k-1");
    assert_eq!(
        refusal_key("151", "k-1"),
        "command/task/151/web-k-1/refused"
    );
}

#[test]
fn new_keys_fit_gordons_key_rules() {
    let k = new_key();
    // 1 to 124 of A-Z a-z 0-9 . _ : ~ - (graph.MaxCommandKeyLength).
    assert_eq!(k.len(), 36);
    assert!(
        k.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'),
        "{k}"
    );
    assert_ne!(k, new_key());
}

#[test]
fn last_entry_is_the_newest_id() {
    let e = |id: &str| TranscriptEntry {
        id: id.into(),
        at: String::new(),
        source: String::new(),
        kind: String::new(),
        author: String::new(),
        detail: String::new(),
        reference: String::new(),
        body: String::new(),
        key: None,
    };
    assert_eq!(last_entry(&[e("3"), e("9")]), Some("9"));
    assert_eq!(last_entry(&[]), None);
}

fn found_json(n: usize) -> serde_json::Value {
    let tasks: Vec<serde_json::Value> = (0..n)
        .map(|i| {
            json!({"id": i.to_string(), "project": "gordon", "title": "t", "status": "BACKLOG",
                "mode": "DO", "agent": null, "updatedAt": "2026-12-23T10:00:00Z",
                "tags": [{"name": "ui"}]})
        })
        .collect();
    json!({ "searchTasks": tasks })
}

#[tokio::test]
async fn search_sends_the_trimmed_query_and_one_more_than_it_shows() {
    let s = MockServer::start().await;
    Mock::given(body_partial_json(
        json!({"variables": {"query": "rust tui", "limit": SEARCH_LIMIT + 1}}),
    ))
    .respond_with(data(&found_json(2)))
    .expect(1)
    .mount(&s)
    .await;
    let (tasks, cut) = search_tasks(&client(&s.uri()), "  rust tui ")
        .await
        .unwrap();
    assert!(!cut);
    let ids: Vec<&str> = tasks.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, vec!["0", "1"]);
    assert_eq!(tasks[0].tags[0].name, "ui");
}

#[tokio::test]
async fn search_past_its_limit_is_cut_to_it() {
    let s = MockServer::start().await;
    Mock::given(body_partial_json(json!({"variables": {"query": "t"}})))
        .respond_with(data(&found_json(SEARCH_LIMIT + 1)))
        .mount(&s)
        .await;
    let (tasks, cut) = search_tasks(&client(&s.uri()), "t").await.unwrap();
    assert!(cut);
    assert_eq!(tasks.len(), SEARCH_LIMIT);
    assert_eq!(tasks.last().map(|t| t.id.as_str()), Some("49"));
}

#[tokio::test]
async fn search_of_exactly_its_limit_is_not_cut() {
    let s = MockServer::start().await;
    Mock::given(body_partial_json(json!({"variables": {"query": "t"}})))
        .respond_with(data(&found_json(SEARCH_LIMIT)))
        .mount(&s)
        .await;
    let (tasks, cut) = search_tasks(&client(&s.uri()), "t").await.unwrap();
    assert!(!cut);
    assert_eq!(tasks.len(), SEARCH_LIMIT);
}
