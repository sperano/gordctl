//! An agent's subtasks: the proposals on a parent's page and a
//! subtask's own (`agentSubtasks`, `ownProposal`), the read of one
//! task's own proposal the inbox decides from, and the parent's
//! dependency view (`taskGraph`). The go and the no-go are task commands
//! (`Command::ApproveSubtasks`, `Command::RejectSubtasks`).

use serde::Deserialize;
use serde_json::json;

use super::model::{TaskSummary, TranscriptEntry};
use super::{ApiError, Client};

/// The fields of a task page's proposals (the web app's
/// `AGENT_SUBTASKS_FIELDS`, without the resources this client does not
/// draw).
pub const AGENT_SUBTASKS_FIELDS: &str = "agentSubtasks { \
     proposals { id title mode state task blockedBy outcome failure } wake { id members } }";

/// The fields of a task's own proposal (the web app's
/// `OWN_PROPOSAL_FIELDS`).
pub const OWN_PROPOSAL_FIELDS: &str = "ownProposal { id state parent { id title } }";

/// The state of a proposal waiting for the owner's go.
pub const PROPOSED: &str = "PROPOSED";

/// The outcomes of a subtask closed before the owner's go: a go no
/// longer changes anything (the web app's `CLOSED_OUTCOMES`).
const CLOSED_OUTCOMES: [&str; 2] = ["done", "wont_do"];

fn own_proposal_query() -> String {
    format!(
        "query OwnProposal($id: ID!) {{ task(id: $id) {{ id title status {OWN_PROPOSAL_FIELDS} }} }}"
    )
}

/// The fields of a subtask in the graph: a task row's.
const GRAPH_TASK_FIELDS: &str = "id project title status mode agent updatedAt";

fn graph_query() -> String {
    format!(
        "query TaskGraph($id: ID!) {{ taskGraph(id: $id) {{ \
         task {{ {GRAPH_TASK_FIELDS} }} subtasks {{ {GRAPH_TASK_FIELDS} }} \
         edges {{ task blockedBy }} \
         lastMessages {{ task entry {{ id at source kind author detail ref body key }} }} \
         schedule {{ parallel nodes {{ task state }} }} }} }}"
    )
}

/// The subtasks a task's agent created, proposals included
/// (`AgentSubtasks`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct AgentSubtasks {
    /// Every subtask, in creation order.
    pub proposals: Vec<SubtaskProposal>,
    /// The wake the agent waits for; None when none is pending.
    #[serde(default)]
    pub wake: Option<PendingWake>,
}

impl AgentSubtasks {
    /// The proposals still waiting for the owner's go.
    pub fn waiting(&self) -> impl Iterator<Item = &SubtaskProposal> {
        self.proposals.iter().filter(|p| p.awaits_go())
    }
}

/// An agent's subtask, created or still to be (`SubtaskProposal`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubtaskProposal {
    /// What approveSubtasks and rejectSubtasks take.
    pub id: String,
    pub title: String,
    pub mode: String,
    pub state: String,
    /// The created task's id; None until the worker created it.
    #[serde(default)]
    pub task: Option<String>,
    /// The proposals of the same parent it waits for.
    #[serde(default)]
    pub blocked_by: Vec<String>,
    /// What happened to it once settled; None while not.
    #[serde(default)]
    pub outcome: Option<String>,
    /// Why a FAILED one could not be created.
    #[serde(default)]
    pub failure: Option<String>,
}

impl SubtaskProposal {
    /// Whether it still waits for the owner's go: proposed, and its task
    /// not closed meanwhile (the web app's `awaitsGo`).
    pub fn awaits_go(&self) -> bool {
        self.state == PROPOSED
            && !self
                .outcome
                .as_deref()
                .is_some_and(|o| CLOSED_OUTCOMES.contains(&o))
    }
}

/// A recorded "wake me when these are done" (`PendingWake`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PendingWake {
    pub id: String,
    /// The proposals it waits for.
    pub members: Vec<String>,
}

/// The proposal an agent's subtask was created for (`OwnProposal`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct OwnProposal {
    /// What approveSubtasks and rejectSubtasks take.
    pub id: String,
    pub state: String,
    /// The task whose agent proposed it, the id the decision is sent on;
    /// None when Gordon holds no such task.
    #[serde(default)]
    pub parent: Option<ParentRef>,
}

/// A proposal's parent, as `ownProposal` names it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ParentRef {
    pub id: String,
    pub title: String,
}

/// A task and its own proposal, what the inbox decides from.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposalTask {
    pub id: String,
    pub title: String,
    pub status: String,
    #[serde(default)]
    pub own_proposal: Option<OwnProposal>,
}

/// The parent page (`TaskGraph`): its subtasks, the blocked-by edges
/// between them and each one's last message.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskGraph {
    pub task: TaskSummary,
    /// Ordered by id.
    pub subtasks: Vec<TaskSummary>,
    pub edges: Vec<GraphEdge>,
    /// The last message of each subtask that has one.
    pub last_messages: Vec<TaskMessage>,
    pub schedule: ChainSchedule,
}

impl TaskGraph {
    /// Subtask id's last message, if it has one.
    pub fn last_message(&self, id: &str) -> Option<&TranscriptEntry> {
        self.last_messages
            .iter()
            .find(|m| m.task == id)
            .map(|m| &m.entry)
    }

    /// Subtask id's state as the scheduler sees it, if it has one.
    pub fn schedule_state(&self, id: &str) -> Option<&str> {
        self.schedule
            .nodes
            .iter()
            .find(|n| n.task == id)
            .map(|n| n.state.as_str())
    }
}

/// A blocked-by relation between two subtasks: task waits for
/// `blocked_by`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphEdge {
    pub task: String,
    pub blocked_by: String,
}

/// A subtask's newest message (`TaskMessage`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct TaskMessage {
    pub task: String,
    pub entry: TranscriptEntry,
}

/// How the scheduler runs the subtasks (`ChainSchedule`), trimmed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct ChainSchedule {
    /// Side by side, else one at a time.
    pub parallel: bool,
    pub nodes: Vec<ScheduleNode>,
}

/// A subtask's state in the scheduler (`ScheduleNode`), trimmed.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ScheduleNode {
    pub task: String,
    pub state: String,
}

/// Task id with its own proposal; None when there is no such task.
pub async fn own_proposal(c: &Client, id: &str) -> Result<Option<ProposalTask>, ApiError> {
    #[derive(Deserialize)]
    struct Data {
        task: Option<ProposalTask>,
    }
    let d: Data = c
        .graphql(&own_proposal_query(), json!({ "id": id }))
        .await?;
    Ok(d.task)
}

/// Task id's subtask graph; None when there is no such task.
pub async fn graph(c: &Client, id: &str) -> Result<Option<TaskGraph>, ApiError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Data {
        task_graph: Option<TaskGraph>,
    }
    let d: Data = c.graphql(&graph_query(), json!({ "id": id })).await?;
    Ok(d.task_graph)
}

/// Every operation of this module, for the schema test.
#[cfg(test)]
pub fn documents() -> Vec<String> {
    vec![own_proposal_query(), graph_query()]
}

#[cfg(test)]
#[path = "subtasks_test.rs"]
mod tests;
