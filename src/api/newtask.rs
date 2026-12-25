//! Task creation: what a new task may take in each project
//! (`newTaskOptions`), the quick-add line as Gordon reads it
//! (`parseQuickAdd`: the grammar lives in Go only, nothing here reads a
//! token), the `createTask` command and `createTaskOutcome`, which says
//! what the worker made of it. The selection sets are the web app's
//! (web/src/lib/newtask.ts in Gordon).

use serde::{Deserialize, Serialize};
use serde_json::json;

use super::model::{CommandOutcome, TaskSummary};
use super::ops::{self, MAX_SEARCH_BYTES};
use super::{ApiError, Client};

const OPTIONS_QUERY: &str = "query NewTaskOptions { newTaskOptions { project defaultAgent \
     defaultMode defaultEffort modes defaultAutoMerge opsTargets \
     agents { name efforts accounts { name default } } \
     cores { name default } memory { name default } } }";

const PARSE_QUERY: &str = "query ParseQuickAdd($line: String!, $project: String) { \
     parseQuickAdd(line: $line, project: $project) { line title project agent mode effort \
     cores memory local manualSteps autoMerge ok problems relations { kind task title } \
     chips { kind start end text value detail error } } }";

const CREATE_MUTATION: &str = "mutation CreateTask($project: String!, $key: String!, \
     $title: String!, $description: String, $fields: NewTaskFields) { \
     createTask(project: $project, key: $key, title: $title, description: $description, \
     fields: $fields) { project command duplicate } }";

const CREATE_OUTCOME_QUERY: &str = "query CreateTaskOutcome($project: String!, $key: String!) { \
     createTaskOutcome(project: $project, key: $key) { state unchanged reason } }";

/// The longest quick-add line Gordon parses, in bytes.
pub const MAX_LINE_BYTES: usize = 2048;
/// The longest title `createTask` takes, in bytes.
pub const MAX_TITLE_BYTES: usize = 250;
/// The longest description `createTask` takes, in bytes (16 KiB).
pub const MAX_DESCRIPTION_BYTES: usize = 16 << 10;

/// What a new task may take in one project (`NewTaskProject`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewTaskProject {
    pub project: String,
    /// The agent a task takes when it names none; None when the project
    /// has none.
    #[serde(default)]
    pub default_agent: Option<String>,
    pub default_mode: String,
    /// None: the agent's own.
    #[serde(default)]
    pub default_effort: Option<String>,
    pub modes: Vec<String>,
    pub default_auto_merge: bool,
    /// The targets an OPS task may take; empty when none covers it.
    #[serde(default)]
    pub ops_targets: Vec<String>,
    pub agents: Vec<NewTaskAgent>,
    #[serde(default)]
    pub cores: Vec<Choice>,
    #[serde(default)]
    pub memory: Vec<Choice>,
}

/// An agent a new task may be assigned to (`NewTaskAgent`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct NewTaskAgent {
    pub name: String,
    /// Empty when it takes none.
    #[serde(default)]
    pub efforts: Vec<String>,
    /// Empty when its runner lists none.
    #[serde(default)]
    pub accounts: Vec<Choice>,
}

/// A configured choice (cores, memory, account) and whether it is the
/// one taken without a choice.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Choice {
    pub name: String,
    pub default: bool,
}

/// A quick-add line as `createTask` would take it (`QuickAdd`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(clippy::struct_excessive_bools)] // the schema's flags, as it names them
pub struct QuickAdd {
    /// The line parsed, as sent.
    pub line: String,
    pub title: String,
    #[serde(default)]
    pub project: Option<String>,
    /// The line's agent, else the project's default.
    #[serde(default)]
    pub agent: Option<String>,
    #[serde(default)]
    pub mode: Option<String>,
    /// None: the agent's own.
    #[serde(default)]
    pub effort: Option<String>,
    #[serde(default)]
    pub cores: Option<String>,
    #[serde(default)]
    pub memory: Option<String>,
    pub local: bool,
    pub manual_steps: bool,
    pub auto_merge: bool,
    pub relations: Vec<QuickAddRelation>,
    pub chips: Vec<Chip>,
    /// Why the line cannot be saved besides its chips' errors.
    pub problems: Vec<String>,
    /// The line can be saved as parsed.
    pub ok: bool,
}

/// A relation a quick-add line sets.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct QuickAddRelation {
    /// PARENT, BLOCKED_BY or RELATED.
    pub kind: String,
    pub task: String,
    pub title: String,
}

/// A token of a quick-add line (`QuickAddChip`); start and end, UTF-16
/// offsets, are not read.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Chip {
    /// PROJECT, AGENT, MODE, FLAG, EFFORT, CORES, MEMORY or RELATION.
    pub kind: String,
    /// The token as written, sigil included.
    pub text: String,
    #[serde(default)]
    pub value: Option<String>,
    /// A related task's title.
    #[serde(default)]
    pub detail: Option<String>,
    /// Why the token sets nothing.
    #[serde(default)]
    pub error: Option<String>,
}

/// A stored `createTask` (`CreateTaskReceipt`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CreateReceipt {
    pub project: String,
    pub command: String,
    /// The key was sent before: the first task sent with it is the one
    /// decided.
    pub duplicate: bool,
}

/// A task to create.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewTask {
    pub project: String,
    pub title: String,
    pub description: String,
    pub fields: Fields,
}

/// A new task's typed fields (`NewTaskFields`): one left out takes the
/// project's default when the worker decides.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[allow(clippy::struct_excessive_bools)] // the schema's flags, as it names them
pub struct Fields {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ops_target: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cores: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    pub local: bool,
    pub manual_steps: bool,
    pub auto_merge: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub relations: Vec<Relation>,
    /// Once created, send the task its first message: start it (DO) or
    /// ask its description (ASK).
    pub send: bool,
}

/// A relation of the new task to task other (`NewTaskRelation`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Relation {
    pub kind: String,
    pub other: String,
}

/// What a new task may take in each configured project.
pub async fn options(c: &Client) -> Result<Vec<NewTaskProject>, ApiError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Data {
        new_task_options: Vec<NewTaskProject>,
    }
    let d: Data = c.graphql(OPTIONS_QUERY, json!({})).await?;
    Ok(d.new_task_options)
}

/// line as Gordon reads it, project the project of a line naming none.
pub async fn parse_quick_add(
    c: &Client,
    line: &str,
    project: Option<&str>,
) -> Result<QuickAdd, ApiError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Data {
        parse_quick_add: QuickAdd,
    }
    let vars = json!({ "line": line, "project": project });
    let d: Data = c.graphql(PARSE_QUERY, vars).await?;
    Ok(d.parse_quick_add)
}

/// Queues the creation of task under key: the same key in the same
/// project is one task, however often it is sent.
pub async fn create_task(c: &Client, task: &NewTask, key: &str) -> Result<CreateReceipt, ApiError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Data {
        create_task: CreateReceipt,
    }
    let d: Data = c.graphql(CREATE_MUTATION, variables(task, key)).await?;
    Ok(d.create_task)
}

/// The mutation's variables for task under key.
fn variables(task: &NewTask, key: &str) -> serde_json::Value {
    json!({
        "project": task.project,
        "key": key,
        "title": task.title,
        "description": task.description,
        "fields": task.fields,
    })
}

/// What became of the task stored in project under key.
pub async fn create_outcome(
    c: &Client,
    project: &str,
    key: &str,
) -> Result<CommandOutcome, ApiError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Data {
        create_task_outcome: CommandOutcome,
    }
    let vars = json!({ "project": project, "key": key });
    let d: Data = c.graphql(CREATE_OUTCOME_QUERY, vars).await?;
    Ok(d.create_task_outcome)
}

/// The Gordon id of the task created in project titled title: the newest
/// task of that project and exact title the search finds (`createTask`
/// answers no id); None when it finds none.
pub async fn find_created(
    c: &Client,
    project: &str,
    title: &str,
) -> Result<Option<String>, ApiError> {
    let (found, _) = ops::search_tasks(c, search_query(title)).await?;
    Ok(newest(&found, project, title.trim()))
}

/// The start of title that a search takes: within `MAX_SEARCH_BYTES`,
/// cut on a character boundary (a word cut short still matches, as a
/// search reads words within the title).
pub fn search_query(title: &str) -> &str {
    let t = title.trim();
    let mut end = t.len().min(MAX_SEARCH_BYTES);
    while !t.is_char_boundary(end) {
        end -= 1;
    }
    &t[..end]
}

/// The id of the newest task of found in project titled title (the
/// highest id: Gordon's ids grow).
fn newest(found: &[TaskSummary], project: &str, title: &str) -> Option<String> {
    found
        .iter()
        .filter(|t| t.project == project && t.title.trim() == title)
        .max_by_key(|t| (t.id.len(), t.id.as_str()))
        .map(|t| t.id.clone())
}

/// Every operation of this module, for the schema test.
#[cfg(test)]
pub fn documents() -> Vec<String> {
    [
        OPTIONS_QUERY,
        PARSE_QUERY,
        CREATE_MUTATION,
        CREATE_OUTCOME_QUERY,
    ]
    .map(str::to_owned)
    .to_vec()
}

#[cfg(test)]
#[path = "newtask_test.rs"]
mod tests;
