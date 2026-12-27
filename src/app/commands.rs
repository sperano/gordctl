//! Which commands fit a task's state, and how the menu, the confirm
//! dialog and the notices name each. The rules are the web app's
//! (`rowCommands` in Gordon's web/src/lib/commands.ts) and the worker's
//! refusals (internal/route): the worker still decides from the fresh
//! task, and its outcome says why when it refuses.

use crate::api::commands::Command;
use crate::api::model::{CommandTask, RunSummary};

/// The statuses of an open task: neither done nor won't do.
pub(crate) const OPEN: [&str; 6] = [
    "BACKLOG",
    "QUEUED",
    "RUNNING",
    "WAITING_ON_YOU",
    "REVIEW",
    "READY_TO_MERGE",
];
/// The statuses a start fits: an open task not started yet.
const STARTABLE: [&str; 2] = ["BACKLOG", "QUEUED"];
/// The statuses a cancel fits: a run under way, or a start waiting.
const CANCELLABLE: [&str; 2] = ["RUNNING", "QUEUED"];
/// The status a merge now fits: the readiness gate found the pull
/// request's head ready to merge.
const MERGEABLE: &str = "READY_TO_MERGE";
/// The status of a task whose merged pull request bound post-merge
/// steps: it waits on the owner's go.
const STEPS_WAITING: &str = "WAITING_ON_YOU";
/// The statuses in which the task's pull request is open: a move is
/// refused then (the web app's `PR_OPEN`).
const PR_OPEN: [&str; 2] = ["REVIEW", "READY_TO_MERGE"];
/// The run family of the task's agent run (Go's run.AgentFamilies).
const AGENT_FAMILY: &str = "task-implement";
/// The state of a run no longer live.
const RUN_FINISHED: &str = "finished";
/// The phase of a run whose Kelos Task failed.
const PHASE_FAILED: &str = "Failed";

/// Whether an agent run of the task is live.
pub(crate) fn live(runs: &[RunSummary]) -> bool {
    runs.iter()
        .any(|r| r.family == AGENT_FAMILY && r.state != RUN_FINISHED)
}

/// Whether the latest run a restart submits again finished failed.
fn latest_failed(runs: &[RunSummary]) -> bool {
    runs.iter()
        .find(|r| r.restartable)
        .is_some_and(|r| r.state == RUN_FINISHED && r.phase.as_deref() == Some(PHASE_FAILED))
}

/// The commands that fit t, in the menu's order. An archived task is
/// read-only: it takes only a cancel, when it is running or queued. A
/// move fits an open task with no live agent run and no open pull
/// request (the web app's `moveTargets`), a delete any task neither
/// archived nor deleted.
pub fn offered(t: &CommandTask) -> Vec<Command> {
    let status = t.status.as_str();
    let open = OPEN.contains(&status);
    let writable = open && !t.archived && !t.deleted;
    let live = live(&t.runs);
    let mut out = Vec::new();
    if writable && !live && STARTABLE.contains(&status) {
        out.push(Command::Start { agent: None });
    }
    if writable && !live && latest_failed(&t.runs) {
        out.push(Command::Restart);
    }
    if writable && !t.pull_requests.is_empty() {
        out.push(Command::Rereview);
    }
    // A merge now: the task's auto merge, when on, merges it instead.
    if writable && !t.auto_merge && status == MERGEABLE && !t.pull_requests.is_empty() {
        out.push(Command::MergePullRequest);
    }
    if writable {
        out.push(if t.auto_merge {
            Command::CancelMergeWhenGreen
        } else {
            Command::MergeWhenGreen
        });
    }
    let merged = t.pull_requests.iter().any(|p| p.merge_sha.is_some());
    if writable && status == STEPS_WAITING && merged {
        out.push(Command::RunSteps);
    }
    if writable {
        out.push(Command::SetFixSuggestions(!t.fix_suggestions));
    }
    if writable && !live && !PR_OPEN.contains(&status) && !t.move_projects.is_empty() {
        out.push(Command::Move(String::new()));
    }
    if writable {
        out.push(Command::Complete);
        out.push(Command::Close);
    }
    if CANCELLABLE.contains(&status) {
        out.push(Command::Cancel);
    }
    if !t.archived && !t.deleted {
        out.push(Command::Delete);
    }
    out
}

/// What the menu lists for command.
pub fn label(command: &Command) -> &'static str {
    match command {
        Command::Start { .. } => "Start",
        Command::Cancel => "Cancel the run",
        Command::Restart => "Restart the failed run",
        Command::Complete => "Close as done",
        Command::Close => "Close as won't do",
        Command::Rereview => "Re-review the pull request",
        Command::MergeWhenGreen => "Merge when green",
        Command::CancelMergeWhenGreen => "Stop merging when green",
        Command::MergePullRequest => "Merge the pull request now",
        Command::RunSteps => "Run the post-merge steps",
        Command::SetFixSuggestions(true) => "Fix review suggestions: turn on",
        Command::SetFixSuggestions(false) => "Fix review suggestions: turn off",
        Command::SetAgent(_) => "Agent",
        Command::SetMode { .. } => "Mode",
        Command::SetAccount(_) => "Account",
        Command::SetResources { .. } => "Cores and memory",
        Command::Move(_) => "Move to another project",
        Command::Delete => "Delete the task",
        Command::SetRelation { remove: false, .. } => "Add a relation",
        Command::SetRelation { remove: true, .. } => "Remove a relation",
        Command::ApproveSubtasks(_) => "Approve",
        Command::RejectSubtasks(_) => "Reject",
    }
}

/// What the notices call command.
pub fn name(command: &Command) -> &'static str {
    match command {
        Command::Start { .. } => "start",
        Command::Cancel => "cancel",
        Command::Restart => "restart",
        Command::Complete => "close as done",
        Command::Close => "close as won't do",
        Command::Rereview => "re-review",
        Command::MergeWhenGreen => "merge when green",
        Command::CancelMergeWhenGreen => "stop merging when green",
        Command::MergePullRequest => "merge",
        Command::RunSteps => "post-merge steps",
        Command::SetFixSuggestions(true) => "fix suggestions on",
        Command::SetFixSuggestions(false) => "fix suggestions off",
        Command::SetAgent(_) => "agent change",
        Command::SetMode { .. } => "mode change",
        Command::SetAccount(_) => "account change",
        Command::SetResources { .. } => "cores and memory change",
        Command::Move(_) => "move",
        Command::Delete => "delete",
        Command::SetRelation { remove: false, .. } => "new relation",
        Command::SetRelation { remove: true, .. } => "relation removal",
        Command::ApproveSubtasks(p) if p.len() == 1 => "approval of a proposal",
        Command::ApproveSubtasks(_) => "approval of proposals",
        Command::RejectSubtasks(p) if p.len() == 1 => "rejection of a proposal",
        Command::RejectSubtasks(_) => "rejection of proposals",
    }
}

/// The question asked before a delete (the web app's).
pub const DELETE_QUESTION: &str = "Delete the task: its runs cancelled, its pull request closed, \
     closed as won't do and left out of the board, the list and the inbox";

/// The question asked before command, for one that stops work, closes
/// the task, merges or runs post-merge steps; None sends at once.
pub fn confirm(command: &Command) -> Option<&'static str> {
    match command {
        Command::Cancel => Some("Cancel the task's run"),
        Command::Complete => Some("Close as done, its runs cancelled"),
        Command::Close => Some("Close as won't do, its runs cancelled"),
        Command::MergeWhenGreen => Some("Merge the pull request once it is green"),
        Command::MergePullRequest => Some("Merge the pull request now"),
        Command::RunSteps => Some("Run the next post-merge step"),
        Command::Delete => Some(DELETE_QUESTION),
        Command::ApproveSubtasks(_) => Some("Approve the proposals"),
        Command::RejectSubtasks(_) => Some("Reject the proposals"),
        Command::Start { .. }
        | Command::Restart
        | Command::Rereview
        | Command::CancelMergeWhenGreen
        | Command::SetFixSuggestions(_)
        | Command::SetAgent(_)
        | Command::SetMode { .. }
        | Command::SetAccount(_)
        | Command::SetResources { .. }
        | Command::Move(_)
        | Command::SetRelation { .. } => None,
    }
}

#[cfg(test)]
#[path = "commands_test.rs"]
mod tests;
