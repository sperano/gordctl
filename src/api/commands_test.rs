use serde_json::json;
use wiremock::matchers::{body_json, body_partial_json};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;
use crate::api::model::{MergedPullRequest, RunSummary};
use crate::fixtures::{self, client, data};

const RECEIPT: &str = "{ task command duplicate }";

#[test]
fn each_command_is_its_mutation_with_its_own_arguments() {
    let start = Command::Start { agent: None }.document();
    assert_eq!(
        start,
        format!(
            "mutation StartTask($id: ID!, $key: String!, $agent: String) {{ startTask(id: $id, key: $key, agent: $agent) {RECEIPT} }}"
        )
    );
    assert_eq!(
        Command::SetFixSuggestions(false).document(),
        format!(
            "mutation SetFixSuggestions($id: ID!, $key: String!, $on: Boolean!) {{ setFixSuggestions(id: $id, key: $key, on: $on) {RECEIPT} }}"
        )
    );
    assert_eq!(
        Command::CancelMergeWhenGreen.document(),
        format!(
            "mutation CancelMergeWhenGreen($id: ID!, $key: String!) {{ cancelMergeWhenGreen(id: $id, key: $key) {RECEIPT} }}"
        )
    );
    assert_eq!(
        Command::MergePullRequest.document(),
        format!(
            "mutation MergePullRequest($id: ID!, $key: String!) {{ mergePullRequest(id: $id, key: $key) {RECEIPT} }}"
        )
    );
    assert_eq!(
        Command::MergePullRequest.variables("151", "k"),
        json!({"id": "151", "key": "k"})
    );
    let names: Vec<&str> = ALL.iter().map(Command::mutation).collect();
    assert_eq!(
        names,
        [
            "startTask",
            "cancelTask",
            "restartTask",
            "completeTask",
            "closeTask",
            "rereview",
            "mergeWhenGreen",
            "cancelMergeWhenGreen",
            "mergePullRequest",
            "runSteps",
            "setFixSuggestions",
            "setAgent",
            "setMode",
            "setAccount",
            "setResources",
            "moveTask",
            "deleteTask",
            "setRelation",
            "approveSubtasks",
            "rejectSubtasks"
        ]
    );
}

#[test]
fn the_decisions_carry_the_proposals_they_decide() {
    let approve = Command::ApproveSubtasks(vec!["p1".into(), "p2".into()]);
    assert_eq!(
        approve.document(),
        format!(
            "mutation ApproveSubtasks($id: ID!, $key: String!, $proposals: [ID!]!) {{ approveSubtasks(id: $id, key: $key, proposals: $proposals) {RECEIPT} }}"
        )
    );
    assert_eq!(
        approve.variables("100", "k"),
        json!({"id": "100", "key": "k", "proposals": ["p1", "p2"]})
    );
    let reject = Command::RejectSubtasks(vec!["p3".into()]);
    assert_eq!(
        reject.document(),
        format!(
            "mutation RejectSubtasks($id: ID!, $key: String!, $proposals: [ID!]!) {{ rejectSubtasks(id: $id, key: $key, proposals: $proposals) {RECEIPT} }}"
        )
    );
    assert_eq!(
        reject.variables("100", "k"),
        json!({"id": "100", "key": "k", "proposals": ["p3"]})
    );
}

#[test]
fn variables_carry_the_agent_and_the_flag_only_where_taken() {
    let agent = Some("codex".to_string());
    assert_eq!(
        Command::Start { agent }.variables("151", "k"),
        json!({"id": "151", "key": "k", "agent": "codex"})
    );
    assert_eq!(
        Command::Start { agent: None }.variables("151", "k"),
        json!({"id": "151", "key": "k", "agent": null})
    );
    assert_eq!(
        Command::SetFixSuggestions(true).variables("151", "k"),
        json!({"id": "151", "key": "k", "on": true})
    );
    assert_eq!(
        Command::Close.variables("151", "k"),
        json!({"id": "151", "key": "k"})
    );
}

#[test]
fn the_settings_commands_carry_their_values() {
    assert_eq!(
        Command::SetMode {
            mode: "OPS".into(),
            ops_target: None
        }
        .document(),
        format!(
            "mutation SetMode($id: ID!, $key: String!, $mode: TaskMode!, $opsTarget: OpsTarget) {{ setMode(id: $id, key: $key, mode: $mode, opsTarget: $opsTarget) {RECEIPT} }}"
        )
    );
    assert_eq!(
        Command::SetAgent("codex".into()).variables("151", "k"),
        json!({"id": "151", "key": "k", "agent": "codex"})
    );
    let ops = Command::SetMode {
        mode: "OPS".into(),
        ops_target: Some("AWS".into()),
    };
    assert_eq!(
        ops.variables("151", "k"),
        json!({"id": "151", "key": "k", "mode": "OPS", "opsTarget": "AWS"})
    );
    let back = Command::SetMode {
        mode: "DO".into(),
        ops_target: None,
    };
    assert_eq!(
        back.variables("151", "k"),
        json!({"id": "151", "key": "k", "mode": "DO", "opsTarget": null})
    );
    assert_eq!(
        Command::SetAccount(String::new()).variables("151", "k"),
        json!({"id": "151", "key": "k", "account": ""})
    );
    let resources = Command::SetResources {
        cores: "4".into(),
        memory: String::new(),
    };
    assert_eq!(
        resources.variables("151", "k"),
        json!({"id": "151", "key": "k", "cores": "4", "memory": ""})
    );
}

#[test]
fn a_move_names_its_project_and_a_relation_its_kind_task_and_removal() {
    assert_eq!(
        Command::Move("gordon".into()).document(),
        format!(
            "mutation MoveTask($id: ID!, $key: String!, $project: String!) {{ moveTask(id: $id, key: $key, project: $project) {RECEIPT} }}"
        )
    );
    assert_eq!(
        Command::Move("gordon".into()).variables("151", "k"),
        json!({"id": "151", "key": "k", "project": "gordon"})
    );
    assert_eq!(
        Command::Delete.document(),
        format!(
            "mutation DeleteTask($id: ID!, $key: String!) {{ deleteTask(id: $id, key: $key) {RECEIPT} }}"
        )
    );
    let relation = Command::SetRelation {
        kind: "BLOCKED_BY".into(),
        other: "12".into(),
        remove: true,
    };
    assert_eq!(
        relation.document(),
        format!(
            "mutation SetRelation($id: ID!, $key: String!, $kind: RelationKind!, $other: ID!, $remove: Boolean) {{ setRelation(id: $id, key: $key, kind: $kind, other: $other, remove: $remove) {RECEIPT} }}"
        )
    );
    assert_eq!(
        relation.variables("151", "k"),
        json!({"id": "151", "key": "k", "kind": "BLOCKED_BY", "other": "12", "remove": true})
    );
}

#[tokio::test]
async fn send_posts_the_mutation_and_reads_its_receipt() {
    let s = MockServer::start().await;
    let c = Command::Start {
        agent: Some("codex".into()),
    };
    Mock::given(body_json(
        json!({"query": c.document(), "variables": c.variables("151", "k1")}),
    ))
    .respond_with(data(
        &json!({"startTask": {"task": "151", "command": "start", "duplicate": true}}),
    ))
    .expect(1)
    .mount(&s)
    .await;
    let r = send(&client(&s.uri()), "151", "k1", &c).await.unwrap();
    assert_eq!(
        r,
        CommandReceipt {
            task: "151".into(),
            command: "start".into(),
            duplicate: true
        }
    );
}

#[tokio::test]
async fn an_answer_without_the_mutations_field_is_unreadable() {
    let s = MockServer::start().await;
    Mock::given(body_partial_json(json!({"variables": {"key": "k1"}})))
        .respond_with(data(&json!({"other": {}})))
        .mount(&s)
        .await;
    let e = send(&client(&s.uri()), "151", "k1", &Command::Close)
        .await
        .unwrap_err();
    assert_eq!(e, ApiError::Decode("an answer without closeTask".into()));
}

#[tokio::test]
async fn outcome_reads_the_state_and_reason() {
    let s = MockServer::start().await;
    Mock::given(body_json(json!({"query": OUTCOME_QUERY, "variables": {"id": "151", "key": "k1"}})))
        .respond_with(data(&json!({"commandOutcome": {"state": "REFUSED", "unchanged": true, "reason": "auto-merge-set"}})))
        .mount(&s)
        .await;
    let o = outcome(&client(&s.uri()), "151", "k1").await.unwrap();
    assert_eq!(
        o,
        CommandOutcome {
            state: "REFUSED".into(),
            unchanged: true,
            reason: Some("auto-merge-set".into())
        }
    );
}

#[tokio::test]
async fn command_task_reads_the_state_or_none() {
    let s = MockServer::start().await;
    let t = json!({"id": "151", "title": "Rust TUI", "status": "WAITING_ON_YOU", "archived": false,
        "deleted": false, "autoMerge": true, "fixSuggestions": false, "agent": null, "agents": ["codex"],
        "moveProjects": ["gordon", "puckdb"], "pullRequests": [{"number": 4, "mergeSha": "abc"}],
        "runs": [{"family": "task-implement", "state": "finished", "phase": "Failed", "restartable": true}]});
    Mock::given(body_json(
        json!({"query": COMMAND_TASK_QUERY, "variables": {"id": "151"}}),
    ))
    .respond_with(data(&json!({"task": t})))
    .mount(&s)
    .await;
    Mock::given(body_partial_json(json!({"variables": {"id": "9"}})))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"data": {"task": null}})))
        .mount(&s)
        .await;
    let c = client(&s.uri());
    let mut want = fixtures::command_task("WAITING_ON_YOU");
    want.auto_merge = true;
    want.agent = None;
    want.agents = vec!["codex".into()];
    want.move_projects = vec!["gordon".into(), "puckdb".into()];
    want.pull_requests = vec![MergedPullRequest {
        number: 4,
        merge_sha: Some("abc".into()),
    }];
    want.runs = vec![RunSummary {
        family: "task-implement".into(),
        state: "finished".into(),
        phase: Some("Failed".into()),
        restartable: true,
    }];
    assert_eq!(command_task(&c, "151").await.unwrap(), Some(want));
    assert_eq!(command_task(&c, "9").await.unwrap(), None);
}
