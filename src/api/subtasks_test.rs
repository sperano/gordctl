use serde_json::json;
use wiremock::matchers::{body_json, body_partial_json};
use wiremock::{Mock, MockServer};

use super::*;
use crate::fixtures::{client, data, entry, summary};

fn proposal(id: &str, state: &str, outcome: Option<&str>) -> SubtaskProposal {
    SubtaskProposal {
        id: id.into(),
        title: format!("Proposal {id}"),
        mode: "DO".into(),
        state: state.into(),
        task: None,
        blocked_by: vec![],
        outcome: outcome.map(str::to_owned),
        failure: None,
    }
}

#[test]
fn a_proposal_awaits_the_go_while_proposed_and_its_task_not_closed() {
    assert!(proposal("1", PROPOSED, None).awaits_go());
    assert!(
        proposal("1", PROPOSED, Some("waiting_on_you")).awaits_go(),
        "a settled outcome other than a close still waits"
    );
    assert!(!proposal("1", PROPOSED, Some("done")).awaits_go());
    assert!(!proposal("1", PROPOSED, Some("wont_do")).awaits_go());
    assert!(!proposal("1", "APPROVED", None).awaits_go());
    assert!(!proposal("1", "REJECTED", None).awaits_go());
}

#[test]
fn waiting_keeps_the_proposals_that_await_the_go_in_order() {
    let a = AgentSubtasks {
        proposals: vec![
            proposal("1", PROPOSED, None),
            proposal("2", "APPROVED", None),
            proposal("3", PROPOSED, Some("done")),
            proposal("4", PROPOSED, None),
        ],
        wake: None,
    };
    let ids: Vec<&str> = a.waiting().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["1", "4"]);
}

fn graph_json() -> serde_json::Value {
    let row = |id: &str, title: &str| {
        json!({"id": id, "project": "gordon", "title": title, "status": "RUNNING", "mode": "DO",
            "agent": null, "updatedAt": "2026-12-23T10:00:00Z"})
    };
    json!({"task": row("100", "Parent"), "subtasks": [row("101", "A"), row("102", "B")],
        "edges": [{"task": "102", "blockedBy": "101"}],
        "lastMessages": [{"task": "101", "entry": {"id": "9", "at": "2026-12-23T10:00:00Z",
            "source": "gordon", "kind": "comment", "author": "owner", "detail": "", "ref": "",
            "body": "go on", "key": null}}],
        "schedule": {"parallel": true, "nodes": [{"task": "101", "state": "IN_FLIGHT"},
            {"task": "102", "state": "BLOCKED"}]}})
}

#[tokio::test]
async fn graph_reads_the_subtasks_edges_messages_and_schedule_or_none() {
    let s = MockServer::start().await;
    Mock::given(body_json(
        json!({"query": graph_query(), "variables": {"id": "100"}}),
    ))
    .respond_with(data(&json!({"taskGraph": graph_json()})))
    .mount(&s)
    .await;
    Mock::given(body_partial_json(json!({"variables": {"id": "9"}})))
        .respond_with(data(&json!({"taskGraph": null})))
        .mount(&s)
        .await;
    let c = client(&s.uri());
    let g = graph(&c, "100").await.unwrap().unwrap();
    let mut a = summary("101", "A");
    a.status = "RUNNING".into();
    a.agent = None;
    assert_eq!(g.subtasks[0], a);
    assert_eq!(
        g.edges,
        [GraphEdge {
            task: "102".into(),
            blocked_by: "101".into()
        }]
    );
    let mut want = entry("9", "comment", "go on", None);
    want.at = "2026-12-23T10:00:00Z".into();
    assert_eq!(g.last_message("101"), Some(&want));
    assert_eq!(g.last_message("102"), None);
    assert_eq!(g.schedule_state("102"), Some("BLOCKED"));
    assert_eq!(g.schedule_state("103"), None);
    assert!(g.schedule.parallel);
    assert_eq!(graph(&c, "9").await.unwrap(), None);
}

#[tokio::test]
async fn own_proposal_reads_the_proposal_and_its_parent_or_none() {
    let s = MockServer::start().await;
    let t = json!({"id": "151", "title": "Rust TUI", "status": "BACKLOG",
        "ownProposal": {"id": "p7", "state": "PROPOSED", "parent": {"id": "100", "title": "Parent"}}});
    Mock::given(body_json(
        json!({"query": own_proposal_query(), "variables": {"id": "151"}}),
    ))
    .respond_with(data(&json!({"task": t})))
    .mount(&s)
    .await;
    Mock::given(body_partial_json(json!({"variables": {"id": "152"}})))
        .respond_with(data(&json!({"task": {"id": "152", "title": "Plain",
            "status": "BACKLOG", "ownProposal": null}})))
        .mount(&s)
        .await;
    Mock::given(body_partial_json(json!({"variables": {"id": "9"}})))
        .respond_with(data(&json!({"task": null})))
        .mount(&s)
        .await;
    let c = client(&s.uri());
    let got = own_proposal(&c, "151").await.unwrap().unwrap();
    assert_eq!(
        got,
        ProposalTask {
            id: "151".into(),
            title: "Rust TUI".into(),
            status: "BACKLOG".into(),
            own_proposal: Some(OwnProposal {
                id: "p7".into(),
                state: PROPOSED.into(),
                parent: Some(ParentRef {
                    id: "100".into(),
                    title: "Parent".into()
                }),
            }),
        }
    );
    let plain = own_proposal(&c, "152").await.unwrap().unwrap();
    assert_eq!(plain.own_proposal, None);
    assert_eq!(own_proposal(&c, "9").await.unwrap(), None);
}
