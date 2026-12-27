//! The schema's types this client reads, as gqlgen writes them (IDs are
//! strings, enums their upper-case names). Enums stay strings, so a value
//! a newer Gordon adds is shown rather than refused.

use serde::Deserialize;
use serde_json::Value;

use super::subtasks::{AgentSubtasks, OwnProposal};

/// A task's typed fields (`TaskSummary`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskSummary {
    pub id: String,
    pub project: String,
    pub title: String,
    pub status: String,
    pub mode: String,
    #[serde(default)]
    pub agent: Option<String>,
    #[serde(default)]
    pub updated_at: String,
    /// The owner's priority (`TaskPriority`), read on the board only.
    #[serde(default)]
    pub priority: Option<String>,
    /// The owner's tags, read on the board only.
    #[serde(default)]
    pub tags: Vec<TaskTag>,
    /// How many tasks blocking it are open, read on the board only.
    #[serde(default)]
    pub open_blockers: u32,
}

/// A tag as a task carries it (`TaskTag`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct TaskTag {
    pub name: String,
    /// A lowercase #rrggbb.
    #[serde(default)]
    pub color: String,
}

/// A project with the owner's marks on it (`ProjectEntry`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ProjectEntry {
    pub name: String,
    pub favorite: bool,
    pub archived: bool,
}

/// A mark the owner sets on a project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectMark {
    Favorite,
    Archived,
}

/// The inbox page (`Inbox`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Inbox {
    pub waiting_on_you: Vec<TaskSummary>,
    pub awaiting_approval: Vec<TaskSummary>,
    pub ready_to_merge: Vec<TaskSummary>,
    pub review: Vec<TaskSummary>,
}

/// One status column of the board (`BoardColumn`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct BoardColumn {
    pub status: String,
    pub total: u32,
    pub tasks: Vec<TaskSummary>,
}

/// The tasks awaiting the owner's go (`BoardLane`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct BoardLane {
    pub total: u32,
    pub tasks: Vec<TaskSummary>,
}

/// The board of one project, or of every project (`Board`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Board {
    #[serde(default)]
    pub project: Option<String>,
    pub columns: Vec<BoardColumn>,
    pub needs_approval: BoardLane,
}

/// A pull request of a task (`PullRequest`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PullRequest {
    pub repository: String,
    pub number: u64,
    pub url: String,
}

/// The tasks related to a task, by kind (`Relations`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Relations {
    pub parents: Vec<TaskSummary>,
    pub subtasks: Vec<TaskSummary>,
    pub blocked_by: Vec<TaskSummary>,
    pub blocking: Vec<TaskSummary>,
    pub related: Vec<TaskSummary>,
}

/// What a task's runs cost, as their runners reported it (`TaskCost`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskCost {
    /// COMPLETE, PARTIAL or UNKNOWN.
    pub status: String,
    /// A decimal string of USD; None when no cost is known.
    #[serde(default, rename = "costUSD")]
    pub cost_usd: Option<String>,
    /// Older run streams left out of the sum.
    #[serde(default)]
    pub omitted_runs: u32,
}

/// A transcript entry (`TranscriptEntry`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct TranscriptEntry {
    pub id: String,
    pub at: String,
    pub source: String,
    pub kind: String,
    pub author: String,
    #[serde(default)]
    pub detail: String,
    #[serde(default, rename = "ref")]
    pub reference: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub key: Option<String>,
}

/// A page of a transcript (`TranscriptPage`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct TranscriptPage {
    pub entries: Vec<TranscriptEntry>,
    #[serde(default)]
    pub next: Option<String>,
}

/// The task page (`Task`), with the first page of its transcript.
// The flags are the schema's own, each independent of the others.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: String,
    pub project: String,
    pub title: String,
    pub status: String,
    pub mode: String,
    #[serde(default)]
    pub agent: Option<String>,
    #[serde(default)]
    pub effort: Option<String>,
    pub local: bool,
    pub manual_steps: bool,
    pub fix_suggestions: bool,
    /// The trusted merge-when-green label.
    pub auto_merge: bool,
    /// When the owner's timed snooze ends; None without one.
    #[serde(default)]
    pub snoozed_until: Option<String>,
    pub snoozed_until_unblocked: bool,
    /// The open tasks blocking it.
    pub open_blockers: u32,
    #[serde(default)]
    pub priority: Option<String>,
    pub tags: Vec<TaskTag>,
    pub kind: String,
    pub message_modes: Vec<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub description_format: String,
    #[serde(default)]
    pub pull_requests: Vec<PullRequest>,
    pub relations: Relations,
    /// The task's runs, most recently created first.
    #[serde(default)]
    pub runs: Vec<Run>,
    /// The stored output of the task's runs, oldest first.
    #[serde(default)]
    pub run_streams: Vec<RunStream>,
    pub cost: TaskCost,
    /// The subtasks the task's agent created, proposals included.
    #[serde(default)]
    pub agent_subtasks: AgentSubtasks,
    /// When the task is an agent's subtask, its proposal; None otherwise.
    #[serde(default)]
    pub own_proposal: Option<OwnProposal>,
    pub transcript: TranscriptPage,
}

/// A run of a task (`Run`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    pub name: String,
    pub family: String,
    #[serde(default)]
    pub agent: Option<String>,
    /// submitting, active or finished.
    pub state: String,
    #[serde(default)]
    pub phase: Option<String>,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub end: Option<RunEnd>,
}

/// How a run generation ended (`RunEnd`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunEnd {
    pub phase: String,
    #[serde(default)]
    pub message: Option<String>,
    /// Signed as the schema's Int: a value out of range is left
    /// unshown rather than failing the read.
    #[serde(default)]
    pub duration_seconds: Option<i64>,
    #[serde(default)]
    pub head_sha: Option<String>,
    #[serde(default)]
    pub exit_code: Option<i64>,
    #[serde(default)]
    pub reason: Option<String>,
}

/// The runs of a task and their stored streams, read again after a run
/// event.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskRuns {
    pub runs: Vec<Run>,
    pub run_streams: Vec<RunStream>,
}

/// A page of a run stream's stored events (`RunEventPage`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct RunEventPage {
    pub events: Vec<StoredRunEvent>,
    #[serde(default)]
    pub next: Option<String>,
}

/// One stored event of a run stream (`RunEvent`): Lucarne's event as
/// JSON text.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct StoredRunEvent {
    pub pos: String,
    pub event: String,
}

/// A run stream's header (`RunStream`), sent again whenever it changes.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunStream {
    pub task_uid: String,
    pub run_name: String,
    #[serde(default)]
    pub events: u64,
    /// The oldest events Gordon dropped past its caps.
    #[serde(default)]
    pub dropped: u64,
    #[serde(default)]
    pub ended: String,
    #[serde(default)]
    pub created_at: String,
}

/// One event of a followed run: Lucarne's event as stored.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunEventData {
    pub task_uid: String,
    pub pos: String,
    pub event: Value,
}

/// An ask's reply while its Session's turn still streams it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Draft {
    pub key: String,
    pub author: String,
    pub body: String,
    #[serde(default)]
    pub at: String,
}

/// A stored command (`CommandReceipt`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CommandReceipt {
    pub task: String,
    pub command: String,
    pub duplicate: bool,
}

/// A project's chat task (`ProjectChat`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ProjectChat {
    pub id: String,
    pub project: String,
    pub session: String,
    pub variant: String,
}

/// The global chat task (`GlobalChat`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct GlobalChat {
    pub id: String,
}

/// The owner's unread notifications (`Notifications`): the newest listed
/// and how many are unread in all.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Notifications {
    pub unread: u32,
    pub items: Vec<Notification>,
}

/// A task entering a status that needs the owner (`Notification`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Notification {
    pub id: String,
    /// The task's Gordon id.
    pub task: String,
    pub title: String,
    pub project: String,
    pub kind: String,
    pub at: String,
}

/// What the worker made of a stored command (`CommandOutcome`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CommandOutcome {
    /// WAITING, RECORDED, REFUSED or FAILED.
    pub state: String,
    /// For REFUSED: the task was already as the command asked.
    #[serde(default)]
    pub unchanged: bool,
    #[serde(default)]
    pub reason: Option<String>,
}

/// A task as a command menu reads it: what decides the commands offered.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(clippy::struct_excessive_bools)] // the schema's flags, as it names them
pub struct CommandTask {
    pub id: String,
    pub title: String,
    pub status: String,
    pub archived: bool,
    pub deleted: bool,
    pub auto_merge: bool,
    pub fix_suggestions: bool,
    #[serde(default)]
    pub agent: Option<String>,
    /// The configured agents a task may take.
    #[serde(default)]
    pub agents: Vec<String>,
    /// The projects moveTask takes: every configured one but its own.
    #[serde(default)]
    pub move_projects: Vec<String>,
    #[serde(default)]
    pub pull_requests: Vec<MergedPullRequest>,
    /// The task's runs, most recently created first.
    #[serde(default)]
    pub runs: Vec<RunSummary>,
}

/// A pull request's number and its merge commit once merged.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MergedPullRequest {
    pub number: u64,
    #[serde(default)]
    pub merge_sha: Option<String>,
}

/// A run as the command menu reads it (`Run`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RunSummary {
    pub family: String,
    /// submitting, active or finished.
    pub state: String,
    #[serde(default)]
    pub phase: Option<String>,
    pub restartable: bool,
}
