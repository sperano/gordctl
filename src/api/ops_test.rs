use super::*;

use apollo_compiler::{ExecutableDocument, Schema};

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
