//! The task commands: the read of what a command menu needs of a task,
//! the mutations that queue each command, and `commandOutcome`, which
//! says what the worker made of one.

use serde::Deserialize;
use serde_json::{Value, json};

use super::model::{CommandOutcome, CommandReceipt, CommandTask};
use super::{ApiError, Client};

/// The fields a command menu decides from.
const COMMAND_TASK_QUERY: &str = "query CommandTask($id: ID!) { task(id: $id) { id title status \
     archived deleted autoMerge fixSuggestions agent agents pullRequests { number mergeSha } \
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
    RunSteps,
    /// Turns the task's fix-suggestions flag on (true) or off.
    SetFixSuggestions(bool),
}

/// Every command, with placeholder arguments: what the schema test sends.
#[cfg(test)]
pub const ALL: [Command; 10] = [
    Command::Start { agent: None },
    Command::Cancel,
    Command::Restart,
    Command::Complete,
    Command::Close,
    Command::Rereview,
    Command::MergeWhenGreen,
    Command::CancelMergeWhenGreen,
    Command::RunSteps,
    Command::SetFixSuggestions(true),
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
            Self::RunSteps => "runSteps",
            Self::SetFixSuggestions(_) => "setFixSuggestions",
        }
    }

    /// The mutation's document: its operation is named after it.
    pub fn document(&self) -> String {
        let m = self.mutation();
        let (params, args) = match self {
            Self::Start { .. } => (", $agent: String", ", agent: $agent"),
            Self::SetFixSuggestions(_) => (", $on: Boolean!", ", on: $on"),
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
