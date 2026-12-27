use jiff::civil::date;
use jiff::tz::{self, TimeZone};
use serde_json::json;
use wiremock::matchers::body_partial_json;
use wiremock::{Mock, MockServer};

use super::*;
use crate::fixtures::{client, data};

const FIELDS: &str = "{ id priority tags { name color } snoozedUntil snoozedUntilUnblocked }";

/// Los Angeles in winter, as a fixed offset: no tz database read.
fn pacific() -> TimeZone {
    tz::offset(-8).to_time_zone()
}

#[test]
fn each_edit_is_its_mutation_with_its_own_arguments() {
    assert_eq!(
        TaskEdit::Priority(None).document(),
        format!(
            "mutation SetPriority($id: ID!, $priority: TaskPriority) {{ setPriority(id: $id, priority: $priority) {FIELDS} }}"
        )
    );
    assert_eq!(
        TaskEdit::Tags(vec![]).document(),
        format!(
            "mutation SetTags($id: ID!, $tags: [String!]!) {{ setTags(id: $id, tags: $tags) {FIELDS} }}"
        )
    );
    assert_eq!(
        TaskEdit::Snooze(Snooze::Days(1)).document(),
        format!(
            "mutation SnoozeTask($id: ID!, $days: Int, $until: Time, $untilUnblocked: Boolean) {{ snoozeTask(id: $id, days: $days, until: $until, untilUnblocked: $untilUnblocked) {FIELDS} }}"
        )
    );
    assert_eq!(
        TaskEdit::Unsnooze.document(),
        format!("mutation UnsnoozeTask($id: ID!) {{ unsnoozeTask(id: $id) {FIELDS} }}")
    );
}

#[test]
fn variables_carry_only_the_edits_own_argument() {
    let v = |e: TaskEdit| e.variables("151", &TimeZone::UTC).unwrap();
    assert_eq!(
        v(TaskEdit::Priority(Some("HIGH".into()))),
        json!({"id": "151", "priority": "HIGH"})
    );
    assert_eq!(
        v(TaskEdit::Priority(None)),
        json!({"id": "151", "priority": null})
    );
    assert_eq!(
        v(TaskEdit::Tags(vec!["ux".into(), "api".into()])),
        json!({"id": "151", "tags": ["ux", "api"]})
    );
    assert_eq!(
        v(TaskEdit::Snooze(Snooze::Days(7))),
        json!({"id": "151", "days": 7})
    );
    assert_eq!(
        v(TaskEdit::Snooze(Snooze::UntilUnblocked)),
        json!({"id": "151", "untilUnblocked": true})
    );
    assert_eq!(v(TaskEdit::Unsnooze), json!({"id": "151"}));
}

#[test]
fn a_date_is_the_start_of_that_day_in_the_time_zone_given() {
    let e = TaskEdit::Snooze(Snooze::Until(date(2027, 1, 4)));
    assert_eq!(
        e.variables("151", &pacific()).unwrap(),
        json!({"id": "151", "until": "2027-01-04T08:00:00Z"})
    );
    assert_eq!(
        e.variables("151", &TimeZone::UTC).unwrap(),
        json!({"id": "151", "until": "2027-01-04T00:00:00Z"})
    );
}

fn settings_json() -> serde_json::Value {
    json!({
        "task": {
            "id": "151", "title": "Rust TUI", "status": "BACKLOG", "archived": false,
            "deleted": false, "mode": "DO", "opsTarget": null, "opsTargets": ["CLUSTER"],
            "agent": "claude-opus", "agents": ["claude-opus", "codex"],
            "account": null, "accountChoices": [{"name": "team", "default": true}],
            "cores": "2", "memory": null,
            "coreChoices": [{"name": "2", "default": true}], "memoryChoices": [],
            "priority": "HIGH", "tags": [{"name": "ux", "color": "#ff0000"}],
            "snoozedUntil": null, "snoozedUntilUnblocked": false, "openBlockers": 1,
            "runs": [{"family": "task-implement", "state": "active", "phase": null,
                      "restartable": false}]
        },
        "tags": [{"name": "api"}, {"name": "ux"}]
    })
}

#[tokio::test]
async fn settings_reads_the_task_and_every_tag_name() {
    let server = MockServer::start().await;
    Mock::given(body_partial_json(json!({"variables": {"id": "151"}})))
        .respond_with(data(&settings_json()))
        .mount(&server)
        .await;
    let s = settings(&client(&server.uri()), "151")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(s.tags, ["api", "ux"]);
    assert_eq!(s.task.agents, ["claude-opus", "codex"]);
    assert_eq!(
        s.task.account_choices,
        [Choice {
            name: "team".into(),
            default: true
        }]
    );
    assert_eq!(s.task.cores.as_deref(), Some("2"));
    assert_eq!(s.task.open_blockers, 1);
    assert_eq!(
        s.task.runs,
        [crate::api::model::RunSummary {
            family: "task-implement".into(),
            state: "active".into(),
            phase: None,
            restartable: false,
        }]
    );
}

#[tokio::test]
async fn settings_of_no_task_is_none() {
    let server = MockServer::start().await;
    Mock::given(body_partial_json(json!({"variables": {"id": "9"}})))
        .respond_with(data(&json!({"task": null, "tags": []})))
        .mount(&server)
        .await;
    assert_eq!(settings(&client(&server.uri()), "9").await.unwrap(), None);
}

#[tokio::test]
async fn edit_answers_the_task_its_mutation_returns() {
    let server = MockServer::start().await;
    Mock::given(body_partial_json(json!({
        "variables": {"id": "151", "until": "2027-01-04T08:00:00Z"}
    })))
    .respond_with(data(&json!({"snoozeTask": {
        "id": "151", "priority": null, "tags": [],
        "snoozedUntil": "2027-01-04T08:00:00Z", "snoozedUntilUnblocked": false
    }})))
    .mount(&server)
    .await;
    let e = TaskEdit::Snooze(Snooze::Until(date(2027, 1, 4)));
    let t = edit_in(&client(&server.uri()), "151", &e, &pacific())
        .await
        .unwrap();
    assert_eq!(t.snoozed_until.as_deref(), Some("2027-01-04T08:00:00Z"));
    assert!(!t.snoozed_until_unblocked);
}

#[tokio::test]
async fn an_answer_without_the_mutation_is_a_decode_error() {
    let server = MockServer::start().await;
    Mock::given(body_partial_json(json!({"variables": {"id": "151"}})))
        .respond_with(data(&json!({"other": null})))
        .mount(&server)
        .await;
    let r = edit_in(
        &client(&server.uri()),
        "151",
        &TaskEdit::Unsnooze,
        &TimeZone::UTC,
    )
    .await;
    assert_eq!(
        r.unwrap_err(),
        ApiError::Decode("an answer without unsnoozeTask".into())
    );
}

fn related(id: &str) -> serde_json::Value {
    json!({"id": id, "title": format!("task {id}"), "project": "gordon", "status": "BACKLOG"})
}

#[tokio::test]
async fn settings_reads_the_description_and_every_relation_kind() {
    let server = MockServer::start().await;
    let mut v = settings_json();
    v["task"]["description"] = json!("<p>x</p>");
    v["task"]["descriptionFormat"] = json!("HTML");
    v["task"]["relations"] = json!({
        "parents": [related("1")], "subtasks": [related("2")],
        "blockedBy": [related("3")], "blocking": [related("4")], "related": [related("5")]
    });
    Mock::given(body_partial_json(json!({"variables": {"id": "151"}})))
        .respond_with(data(&v))
        .mount(&server)
        .await;
    let t = settings(&client(&server.uri()), "151")
        .await
        .unwrap()
        .unwrap()
        .task;
    assert_eq!(
        t.description(),
        crate::api::edits::TaskDescription {
            id: "151".into(),
            description: Some("<p>x</p>".into()),
            description_format: "HTML".into(),
        }
    );
    let ids =
        |v: &[crate::api::edits::RelatedTask]| v.iter().map(|t| t.id.clone()).collect::<Vec<_>>();
    let r = &t.relations;
    assert_eq!(
        [
            ids(&r.parents),
            ids(&r.subtasks),
            ids(&r.blocked_by),
            ids(&r.blocking),
            ids(&r.related)
        ],
        [["1"], ["2"], ["3"], ["4"], ["5"]]
    );
    assert_eq!(r.parents[0].title, "task 1");
    assert_eq!(r.parents[0].project, "gordon");
}
