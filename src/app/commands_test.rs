use super::*;
use crate::api::model::MergedPullRequest;
use crate::fixtures::command_task;

use Command::{
    CancelMergeWhenGreen, Close, Complete, Delete, MergePullRequest, MergeWhenGreen, Move,
    Rereview, Restart, RunSteps, SetFixSuggestions,
};

fn start() -> Command {
    Command::Start { agent: None }
}

fn run(family: &str, state: &str, phase: Option<&str>, restartable: bool) -> RunSummary {
    RunSummary {
        family: family.into(),
        state: state.into(),
        phase: phase.map(str::to_owned),
        restartable,
    }
}

fn failed_run() -> RunSummary {
    run(AGENT_FAMILY, RUN_FINISHED, Some(PHASE_FAILED), true)
}

fn pr(merge_sha: Option<&str>) -> MergedPullRequest {
    MergedPullRequest {
        number: 4,
        merge_sha: merge_sha.map(str::to_owned),
    }
}

/// What every open, writable task takes, after the commands its state adds.
fn always(fix_on: bool) -> [Command; 4] {
    [MergeWhenGreen, SetFixSuggestions(fix_on), Complete, Close]
}

#[test]
fn a_backlog_task_starts_and_closes_but_cancels_nothing() {
    let mut want = vec![start()];
    want.extend(always(true));
    want.push(Delete);
    assert_eq!(offered(&command_task("BACKLOG")), want);
}

#[test]
fn a_queued_task_starts_again_or_cancels_its_start() {
    let mut want = vec![start()];
    want.extend(always(true));
    want.extend([Command::Cancel, Delete]);
    assert_eq!(offered(&command_task("QUEUED")), want);
}

#[test]
fn a_running_task_cancels_but_does_not_start() {
    let mut t = command_task("RUNNING");
    t.runs = vec![run(AGENT_FAMILY, "active", None, true)];
    let mut want = always(true).to_vec();
    want.extend([Command::Cancel, Delete]);
    assert_eq!(offered(&t), want);
}

#[test]
fn a_live_agent_run_holds_the_start_and_the_restart() {
    let mut t = command_task("BACKLOG");
    t.runs = vec![run(AGENT_FAMILY, "submitting", None, true), failed_run()];
    let mut want = always(true).to_vec();
    want.push(Delete);
    assert_eq!(offered(&t), want);
    t.runs[0] = run("review", "active", None, false);
    assert_eq!(
        offered(&t)[..2],
        [start(), Restart],
        "another family's run is not the agent's"
    );
    t.runs = vec![failed_run(), run(AGENT_FAMILY, "active", None, false)];
    assert!(
        !offered(&t).contains(&Restart),
        "a live run the restart skips still holds it"
    );
    assert!(!offered(&t).contains(&start()));
}

#[test]
fn a_restart_needs_the_latest_restartable_run_finished_failed() {
    let mut t = command_task("WAITING_ON_YOU");
    t.runs = vec![failed_run()];
    assert_eq!(offered(&t)[0], Restart);
    let succeeded = run(AGENT_FAMILY, RUN_FINISHED, Some("Succeeded"), true);
    t.runs = vec![succeeded.clone(), failed_run()];
    assert!(
        !offered(&t).contains(&Restart),
        "an older failure is not restarted"
    );
    let review = run("review", RUN_FINISHED, Some("Succeeded"), false);
    t.runs = vec![review, failed_run()];
    assert!(
        offered(&t).contains(&Restart),
        "runs a restart skips do not count"
    );
    t.runs = vec![run(AGENT_FAMILY, RUN_FINISHED, None, true)];
    assert!(!offered(&t).contains(&Restart), "no phase observed");
}

#[test]
fn a_pull_request_adds_the_rereview_and_auto_merge_shows_its_setting() {
    let mut t = command_task("REVIEW");
    t.pull_requests = vec![pr(None)];
    t.auto_merge = true;
    t.fix_suggestions = true;
    assert_eq!(
        offered(&t),
        [
            Rereview,
            CancelMergeWhenGreen,
            SetFixSuggestions(false),
            Complete,
            Close,
            Delete
        ]
    );
}

#[test]
fn a_ready_pull_request_merges_now_unless_auto_merge_is_on() {
    let mut t = command_task(MERGEABLE);
    t.pull_requests = vec![pr(None)];
    assert_eq!(
        offered(&t),
        [
            Rereview,
            MergePullRequest,
            MergeWhenGreen,
            SetFixSuggestions(true),
            Complete,
            Close,
            Delete
        ]
    );
    assert_eq!(label(&MergePullRequest), "Merge the pull request now");
    assert_eq!(
        confirm(&MergePullRequest),
        Some("Merge the pull request now")
    );
    t.auto_merge = true;
    assert!(!offered(&t).contains(&MergePullRequest), "auto merge is on");
    t.auto_merge = false;
    t.status = "REVIEW".into();
    assert!(
        !offered(&t).contains(&MergePullRequest),
        "not ready to merge"
    );
    t.status = MERGEABLE.into();
    t.pull_requests = vec![];
    assert!(!offered(&t).contains(&MergePullRequest), "no pull request");
    t.pull_requests = vec![pr(None)];
    for flag in ["archived", "deleted"] {
        t.archived = flag == "archived";
        t.deleted = flag == "deleted";
        assert_eq!(offered(&t), [], "{flag}");
    }
}

#[test]
fn post_merge_steps_wait_on_the_owner_after_a_recorded_merge() {
    let mut t = command_task("WAITING_ON_YOU");
    t.pull_requests = vec![pr(Some("abc"))];
    assert_eq!(
        offered(&t),
        [
            Rereview,
            MergeWhenGreen,
            RunSteps,
            SetFixSuggestions(true),
            Complete,
            Close,
            Delete
        ]
    );
    t.status = "REVIEW".into();
    assert!(!offered(&t).contains(&RunSteps), "not waiting on the owner");
    t.status = "WAITING_ON_YOU".into();
    t.pull_requests = vec![pr(None)];
    assert!(!offered(&t).contains(&RunSteps), "no merge recorded");
}

#[test]
fn a_closed_task_takes_only_a_delete() {
    for status in ["DONE", "WONT_DO", "SOMETHING_NEW"] {
        let mut t = command_task(status);
        t.pull_requests = vec![pr(Some("abc"))];
        t.runs = vec![failed_run()];
        t.move_projects = vec!["gordon".into()];
        assert_eq!(offered(&t), [Delete], "{status}");
    }
}

#[test]
fn an_archived_task_only_cancels_and_a_deleted_one_too() {
    for flag in ["archived", "deleted"] {
        let mut t = command_task("RUNNING");
        t.archived = flag == "archived";
        t.deleted = flag == "deleted";
        t.pull_requests = vec![pr(None)];
        assert_eq!(offered(&t), [Command::Cancel], "{flag}");
        t.status = "BACKLOG".into();
        assert_eq!(offered(&t), [], "{flag}");
    }
}

#[test]
fn the_ones_that_stop_close_merge_or_run_steps_ask_first() {
    let asked: Vec<&str> = crate::api::commands::ALL
        .iter()
        .filter(|c| confirm(c).is_some())
        .map(name)
        .collect();
    assert_eq!(
        asked,
        [
            "cancel",
            "close as done",
            "close as won't do",
            "merge when green",
            "merge",
            "post-merge steps",
            "delete",
            "approval of proposals",
            "rejection of proposals"
        ]
    );
}

#[test]
fn a_decision_is_named_for_one_proposal_or_several() {
    let one = vec!["p1".to_string()];
    let two = vec!["p1".to_string(), "p2".to_string()];
    assert_eq!(
        name(&Command::ApproveSubtasks(one.clone())),
        "approval of a proposal"
    );
    assert_eq!(
        name(&Command::ApproveSubtasks(two.clone())),
        "approval of proposals"
    );
    assert_eq!(
        name(&Command::RejectSubtasks(one)),
        "rejection of a proposal"
    );
    assert_eq!(
        name(&Command::RejectSubtasks(two)),
        "rejection of proposals"
    );
    assert_eq!(label(&Command::ApproveSubtasks(vec![])), "Approve");
    assert_eq!(label(&Command::RejectSubtasks(vec![])), "Reject");
}

#[test]
fn fix_suggestions_are_named_by_what_the_choice_does() {
    assert_eq!(
        label(&SetFixSuggestions(true)),
        "Fix review suggestions: turn on"
    );
    assert_eq!(
        label(&SetFixSuggestions(false)),
        "Fix review suggestions: turn off"
    );
    assert_eq!(name(&SetFixSuggestions(false)), "fix suggestions off");
}

#[test]
fn a_move_fits_an_open_idle_task_whose_pull_request_is_not_open() {
    let mut t = command_task("BACKLOG");
    assert!(
        !offered(&t).contains(&Move(String::new())),
        "no project to move to"
    );
    t.move_projects = vec!["gordon".into()];
    let mut want = vec![start(), MergeWhenGreen, SetFixSuggestions(true)];
    want.extend([Move(String::new()), Complete, Close, Delete]);
    assert_eq!(offered(&t), want);
    for status in PR_OPEN {
        t.status = status.into();
        assert!(!offered(&t).contains(&Move(String::new())), "{status}");
    }
    t.status = "WAITING_ON_YOU".into();
    assert!(offered(&t).contains(&Move(String::new())));
    t.runs = vec![run(AGENT_FAMILY, "active", None, false)];
    assert!(!offered(&t).contains(&Move(String::new())), "a live run");
    t.runs = vec![];
    t.archived = true;
    assert!(!offered(&t).contains(&Move(String::new())), "archived");
}

#[test]
fn a_delete_asks_first_naming_what_it_does() {
    assert_eq!(label(&Delete), "Delete the task");
    assert_eq!(confirm(&Delete), Some(DELETE_QUESTION));
    assert_eq!(label(&Move(String::new())), "Move to another project");
    assert_eq!(confirm(&Move("gordon".into())), None);
    let add = Command::SetRelation {
        kind: "RELATED".into(),
        other: "12".into(),
        remove: false,
    };
    assert_eq!(
        (label(&add), name(&add)),
        ("Add a relation", "new relation")
    );
    let remove = Command::SetRelation {
        kind: "RELATED".into(),
        other: "12".into(),
        remove: true,
    };
    assert_eq!(
        (label(&remove), name(&remove)),
        ("Remove a relation", "relation removal")
    );
}
