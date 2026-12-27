//! The task commands: the read of what a command menu needs of a task,
//! the mutations that queue each command, and `commandOutcome`, which
//! says what the worker made of one.

use serde::Deserialize;
use serde_json::{Value, json};

use super::model::{CommandOutcome, CommandReceipt, CommandTask};
use super::{ApiError, Client};

/// The fields a command menu decides from.
const COMMAND_TASK_QUERY: &str = "query CommandTask($id: ID!) { task(id: $id) { id title status \
     archived deleted autoMerge fixSuggestions agent agents moveProjects \
     pullRequests { number mergeSha } \
     runs { family state phase restartable } } }";

const OUTCOME_QUERY: &str = "query CommandOutcome($id: ID!, $key: String!) { \
     commandOutcome(id: $id, key: $key) { state unchanged reason } }";

/// What a receipt carries.
const RECEIPT_FIELDS: &str = "task command duplicate";

/// A command the menu sends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// A start; agent is assigned when the task has none (None: the
    /// project's default agent).
    Start {
        agent: Option<String>,
    },
    Cancel,
    Restart,
    /// A close as done.
    Complete,
    /// A close as won't do.
    Close,
    Rereview,
    MergeWhenGreen,
    CancelMergeWhenGreen,
    /// The pull request merged now, at the head found ready to merge.
    MergePullRequest,
    RunSteps,
    /// Turns the task's fix-suggestions flag on (true) or off.
    SetFixSuggestions(bool),
    /// The agent the task's next runs take.
    SetAgent(String),
    /// The task's mode: OPS with its target, or DO (target None).
    SetMode {
        mode: String,
        ops_target: Option<String>,
    },
    /// The task's account choice ("": the runner's default).
    SetAccount(String),
    /// The task's cores and memory choices, set together ("": the default).
    SetResources {
        cores: String,
        memory: String,
    },
    /// The task moved to that project ("" in the menu: the project is
    /// chosen next).
    Move(String),
    /// The task deleted: filed by mistake.
    Delete,
    /// A relation of the task to the task other (a Gordon id), as kind
    /// (`RelationKind`) says: added, or removed with remove.
    SetRelation {
        kind: String,
        other: String,
        remove: bool,
    },
    /// The owner's go for the task's agent subtask proposals, by their
    /// proposal ids (the ones the owner saw).
    ApproveSubtasks(Vec<String>),
    /// The owner's no-go for them, as `ApproveSubtasks` takes them.
    RejectSubtasks(Vec<String>),
}

/// Every command, with placeholder arguments: what the schema test sends.
#[cfg(test)]
pub const ALL: [Command; 20] = [
    Command::Start { agent: None },
    Command::Cancel,
    Command::Restart,
    Command::Complete,
    Command::Close,
    Command::Rereview,
    Command::MergeWhenGreen,
    Command::CancelMergeWhenGreen,
    Command::MergePullRequest,
    Command::RunSteps,
    Command::SetFixSuggestions(true),
    Command::SetAgent(String::new()),
    Command::SetMode {
        mode: String::new(),
        ops_target: None,
    },
    Command::SetAccount(String::new()),
    Command::SetResources {
        cores: String::new(),
        memory: String::new(),
    },
    Command::Move(String::new()),
    Command::Delete,
    Command::SetRelation {
        kind: String::new(),
        other: String::new(),
        remove: false,
    },
    Command::ApproveSubtasks(Vec::new()),
    Command::RejectSubtasks(Vec::new()),
];

impl Command {
    /// The mutation that queues it.
    pub fn mutation(&self) -> &'static str {
        match self {
            Self::Start { .. } => "startTask",
            Self::Cancel => "cancelTask",
            Self::Restart => "restartTask",
            Self::Complete => "completeTask",
            Self::Close => "closeTask",
            Self::Rereview => "rereview",
            Self::MergeWhenGreen => "mergeWhenGreen",
            Self::CancelMergeWhenGreen => "cancelMergeWhenGreen",
            Self::MergePullRequest => "mergePullRequest",
            Self::RunSteps => "runSteps",
            Self::SetFixSuggestions(_) => "setFixSuggestions",
            Self::SetAgent(_) => "setAgent",
            Self::SetMode { .. } => "setMode",
            Self::SetAccount(_) => "setAccount",
            Self::SetResources { .. } => "setResources",
            Self::Move(_) => "moveTask",
            Self::Delete => "deleteTask",
            Self::SetRelation { .. } => "setRelation",
            Self::ApproveSubtasks(_) => "approveSubtasks",
            Self::RejectSubtasks(_) => "rejectSubtasks",
        }
    }

    /// The mutation's document: its operation is named after it.
    pub fn document(&self) -> String {
        let m = self.mutation();
        let (params, args) = match self {
            Self::Start { .. } => (", $agent: String", ", agent: $agent"),
            Self::SetFixSuggestions(_) => (", $on: Boolean!", ", on: $on"),
            Self::SetAgent(_) => (", $agent: String!", ", agent: $agent"),
            Self::SetMode { .. } => (
                ", $mode: TaskMode!, $opsTarget: OpsTarget",
                ", mode: $mode, opsTarget: $opsTarget",
            ),
            Self::SetAccount(_) => (", $account: String!", ", account: $account"),
            Self::SetResources { .. } => (
                ", $cores: String!, $memory: String!",
                ", cores: $cores, memory: $memory",
            ),
            Self::Move(_) => (", $project: String!", ", project: $project"),
            Self::SetRelation { .. } => (
                ", $kind: RelationKind!, $other: ID!, $remove: Boolean",
                ", kind: $kind, other: $other, remove: $remove",
            ),
            Self::ApproveSubtasks(_) | Self::RejectSubtasks(_) => {
                (", $proposals: [ID!]!", ", proposals: $proposals")
            }
            _ => ("", ""),
        };
        format!(
            "mutation {}($id: ID!, $key: String!{params}) {{ {m}(id: $id, key: $key{args}) {{ {RECEIPT_FIELDS} }} }}",
            operation_name(m)
        )
    }

    /// The mutation's variables for task id under key.
    pub fn variables(&self, id: &str, key: &str) -> Value {
        let mut v = json!({ "id": id, "key": key });
        match self {
            Self::Start { agent } => v["agent"] = json!(agent),
            Self::SetFixSuggestions(on) => v["on"] = json!(on),
            Self::SetAgent(agent) => v["agent"] = json!(agent),
            Self::SetMode { mode, ops_target } => {
                v["mode"] = json!(mode);
                v["opsTarget"] = json!(ops_target);
            }
            Self::SetAccount(account) => v["account"] = json!(account),
            Self::SetResources { cores, memory } => {
                v["cores"] = json!(cores);
                v["memory"] = json!(memory);
            }
            Self::Move(project) => v["project"] = json!(project),
            Self::SetRelation {
                kind,
                other,
                remove,
            } => {
                v["kind"] = json!(kind);
                v["other"] = json!(other);
                v["remove"] = json!(remove);
            }
            Self::ApproveSubtasks(proposals) | Self::RejectSubtasks(proposals) => {
                v["proposals"] = json!(proposals);
            }
            _ => {}
        }
        v
    }
}

/// A mutation's operation name: its name, capitalised.
fn operation_name(mutation: &str) -> String {
    let mut c = mutation.chars();
    c.next()
        .map(|f| f.to_ascii_uppercase().to_string() + c.as_str())
        .unwrap_or_default()
}

/// What a command menu needs of task id; None when there is no such task.
pub async fn command_task(c: &Client, id: &str) -> Result<Option<CommandTask>, ApiError> {
    #[derive(Deserialize)]
    struct Data {
        task: Option<CommandTask>,
    }
    let d: Data = c.graphql(COMMAND_TASK_QUERY, json!({ "id": id })).await?;
    Ok(d.task)
}

/// Queues command on task id under key.
pub async fn send(
    c: &Client,
    id: &str,
    key: &str,
    command: &Command,
) -> Result<CommandReceipt, ApiError> {
    let mut d: serde_json::Map<String, Value> = c
        .graphql(&command.document(), command.variables(id, key))
        .await?;
    let receipt = d
        .remove(command.mutation())
        .ok_or_else(|| ApiError::Decode(format!("an answer without {}", command.mutation())))?;
    serde_json::from_value(receipt).map_err(|e| ApiError::Decode(e.to_string()))
}

/// What became of the command stored on task id under key.
pub async fn outcome(c: &Client, id: &str, key: &str) -> Result<CommandOutcome, ApiError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Data {
        command_outcome: CommandOutcome,
    }
    let d: Data = c
        .graphql(OUTCOME_QUERY, json!({ "id": id, "key": key }))
        .await?;
    Ok(d.command_outcome)
}

/// Every operation of this module, for the schema test.
#[cfg(test)]
pub fn documents() -> Vec<String> {
    let mut out = vec![COMMAND_TASK_QUERY.to_string(), OUTCOME_QUERY.to_string()];
    out.extend(ALL.iter().map(Command::document));
    out
}

#[cfg(test)]
#[path = "commands_test.rs"]
mod tests;
