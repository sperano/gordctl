//! A task's description and relations as the settings menu reads them,
//! the description read again before it is overwritten, and
//! `editDescription`, which writes it at once. The relations themselves
//! change through `setRelation`, a queued `commands::Command`.

use serde::Deserialize;
use serde_json::json;

use super::{ApiError, Client};

/// The most bytes of a description (`editDescription`'s bound).
pub const MAX_DESCRIPTION_BYTES: usize = 16 * 1024;

/// What a related task is shown with.
const RELATED_FIELDS: &str = "id title project status";

/// A task's relations by kind, as `EditRelations` reads them.
pub fn relations_fields() -> String {
    let r = RELATED_FIELDS;
    format!(
        "relations {{ parents {{ {r} }} subtasks {{ {r} }} blockedBy {{ {r} }} \
         blocking {{ {r} }} related {{ {r} }} }}"
    )
}

/// The description's fields.
const DESCRIPTION_FIELDS: &str = "id description descriptionFormat";

fn description_query() -> String {
    format!("query TaskDescription($id: ID!) {{ task(id: $id) {{ {DESCRIPTION_FIELDS} }} }}")
}

fn edit_description_mutation() -> String {
    format!(
        "mutation EditDescription($id: ID!, $description: String!) {{ \
         editDescription(id: $id, description: $description) {{ {DESCRIPTION_FIELDS} }} }}"
    )
}

/// A task related to the one edited.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RelatedTask {
    pub id: String,
    pub title: String,
    pub project: String,
    pub status: String,
}

/// The task's relations by kind.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditRelations {
    pub parents: Vec<RelatedTask>,
    pub subtasks: Vec<RelatedTask>,
    pub blocked_by: Vec<RelatedTask>,
    pub blocking: Vec<RelatedTask>,
    pub related: Vec<RelatedTask>,
}

/// A task's description as Gordon holds it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskDescription {
    pub id: String,
    #[serde(default)]
    pub description: Option<String>,
    /// `HTML` or `MARKDOWN`.
    pub description_format: String,
}

/// Task id's description now; None when there is no such task.
pub async fn description(c: &Client, id: &str) -> Result<Option<TaskDescription>, ApiError> {
    #[derive(Deserialize)]
    struct Data {
        task: Option<TaskDescription>,
    }
    let d: Data = c.graphql(&description_query(), json!({ "id": id })).await?;
    Ok(d.task)
}

/// Replaces task id's description with text (Markdown), answering what
/// Gordon stored.
pub async fn edit_description(
    c: &Client,
    id: &str,
    text: &str,
) -> Result<TaskDescription, ApiError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Data {
        edit_description: TaskDescription,
    }
    let vars = json!({ "id": id, "description": text });
    let d: Data = c.graphql(&edit_description_mutation(), vars).await?;
    Ok(d.edit_description)
}

/// Every operation of this module, for the schema test.
#[cfg(test)]
pub fn documents() -> Vec<String> {
    vec![description_query(), edit_description_mutation()]
}

#[cfg(test)]
#[path = "edits_test.rs"]
mod tests;
