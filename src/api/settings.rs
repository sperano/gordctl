//! A task's settings: the read of what the settings menu offers (its
//! description and relations included), and the settings written at once
//! (priority, tags, snooze), each answering the task. The queued ones (agent, mode, account, resources) are
//! `commands::Command`s, followed through `commandOutcome`.

use jiff::civil::Date;
use jiff::tz::TimeZone;
use serde::Deserialize;
use serde_json::{Value, json};

use super::edits::{EditRelations, TaskDescription};
use super::model::{RunSummary, TaskTag};
use super::{ApiError, Client};

/// The fields the settings menu decides from, and every tag.
fn settings_query() -> String {
    format!(
        "query TaskSettings($id: ID!) {{ task(id: $id) {{ id title status \
         archived deleted mode opsTarget opsTargets agent agents account accountChoices {{ name default }} \
         cores memory coreChoices {{ name default }} memoryChoices {{ name default }} priority \
         tags {{ name color }} snoozedUntil snoozedUntilUnblocked openBlockers \
         runs {{ family state phase restartable }} description descriptionFormat {} }} \
         tags {{ name }} }}",
        super::edits::relations_fields()
    )
}

/// What a setting written at once answers of the task.
const EDITED_FIELDS: &str = "id priority tags { name color } snoozedUntil snoozedUntilUnblocked";

/// A choice the task may take (`AccountChoice`, `CoreChoice`,
/// `MemoryChoice`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Choice {
    pub name: String,
    /// The one taken without a choice of the task's own.
    pub default: bool,
}

/// A task as the settings menu reads it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsTask {
    pub id: String,
    pub title: String,
    pub status: String,
    pub archived: bool,
    pub deleted: bool,
    pub mode: String,
    #[serde(default)]
    pub ops_target: Option<String>,
    /// The targets setMode takes.
    pub ops_targets: Vec<String>,
    #[serde(default)]
    pub agent: Option<String>,
    /// The agents setAgent takes.
    pub agents: Vec<String>,
    #[serde(default)]
    pub account: Option<String>,
    pub account_choices: Vec<Choice>,
    #[serde(default)]
    pub cores: Option<String>,
    #[serde(default)]
    pub memory: Option<String>,
    pub core_choices: Vec<Choice>,
    pub memory_choices: Vec<Choice>,
    #[serde(default)]
    pub priority: Option<String>,
    pub tags: Vec<TaskTag>,
    #[serde(default)]
    pub snoozed_until: Option<String>,
    pub snoozed_until_unblocked: bool,
    pub open_blockers: u32,
    /// The task's runs, most recently created first.
    #[serde(default)]
    pub runs: Vec<RunSummary>,
    #[serde(default)]
    pub description: Option<String>,
    /// `HTML` or `MARKDOWN`.
    #[serde(default)]
    pub description_format: String,
    #[serde(default)]
    pub relations: EditRelations,
}

impl SettingsTask {
    /// The description as read.
    pub fn description(&self) -> TaskDescription {
        TaskDescription {
            id: self.id.clone(),
            description: self.description.clone(),
            description_format: self.description_format.clone(),
        }
    }
}

/// The settings read: the task and every tag's name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub task: SettingsTask,
    /// Every tag, by name: what setTags is offered.
    pub tags: Vec<String>,
}

/// How long a snooze lasts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Snooze {
    /// That many days from now.
    Days(u32),
    /// Until the start of that day, in the local time zone.
    Until(Date),
    /// Until no open task blocks it.
    UntilUnblocked,
}

/// A setting written at once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskEdit {
    /// The priority (None clears it).
    Priority(Option<String>),
    /// The task's whole set of tags, by name.
    Tags(Vec<String>),
    Snooze(Snooze),
    Unsnooze,
}

/// Every edit, with placeholder arguments: what the schema test sends.
#[cfg(test)]
pub fn all_edits() -> Vec<TaskEdit> {
    vec![
        TaskEdit::Priority(None),
        TaskEdit::Tags(Vec::new()),
        TaskEdit::Snooze(Snooze::UntilUnblocked),
        TaskEdit::Unsnooze,
    ]
}

/// What an edit answers of the task (`TaskSummary`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditedTask {
    pub id: String,
    #[serde(default)]
    pub priority: Option<String>,
    pub tags: Vec<TaskTag>,
    #[serde(default)]
    pub snoozed_until: Option<String>,
    pub snoozed_until_unblocked: bool,
}

impl TaskEdit {
    /// The mutation that writes it.
    pub fn mutation(&self) -> &'static str {
        match self {
            Self::Priority(_) => "setPriority",
            Self::Tags(_) => "setTags",
            Self::Snooze(_) => "snoozeTask",
            Self::Unsnooze => "unsnoozeTask",
        }
    }

    /// The mutation's document: its operation is named after it.
    pub fn document(&self) -> String {
        let (op, params, args) = match self {
            Self::Priority(_) => (
                "SetPriority",
                ", $priority: TaskPriority",
                ", priority: $priority",
            ),
            Self::Tags(_) => ("SetTags", ", $tags: [String!]!", ", tags: $tags"),
            Self::Snooze(_) => (
                "SnoozeTask",
                ", $days: Int, $until: Time, $untilUnblocked: Boolean",
                ", days: $days, until: $until, untilUnblocked: $untilUnblocked",
            ),
            Self::Unsnooze => ("UnsnoozeTask", "", ""),
        };
        let m = self.mutation();
        format!("mutation {op}($id: ID!{params}) {{ {m}(id: $id{args}) {{ {EDITED_FIELDS} }} }}")
    }

    /// The mutation's variables for task id, a date read in tz; a date
    /// tz cannot place is refused.
    pub fn variables(&self, id: &str, tz: &TimeZone) -> Result<Value, ApiError> {
        let mut v = json!({ "id": id });
        match self {
            Self::Priority(p) => v["priority"] = json!(p),
            Self::Tags(t) => v["tags"] = json!(t),
            Self::Snooze(Snooze::Days(d)) => v["days"] = json!(d),
            Self::Snooze(Snooze::Until(date)) => {
                let start = date
                    .to_zoned_datetime(tz.clone())
                    .map_err(|e| ApiError::Request(format!("no start of day {date}: {e}")))?;
                v["until"] = json!(start.timestamp().to_string());
            }
            Self::Snooze(Snooze::UntilUnblocked) => v["untilUnblocked"] = json!(true),
            Self::Unsnooze => {}
        }
        Ok(v)
    }
}

/// What the settings menu needs of task id; None when there is no such
/// task.
pub async fn settings(c: &Client, id: &str) -> Result<Option<Settings>, ApiError> {
    #[derive(Deserialize)]
    struct Name {
        name: String,
    }
    #[derive(Deserialize)]
    struct Data {
        task: Option<SettingsTask>,
        tags: Vec<Name>,
    }
    let d: Data = c.graphql(&settings_query(), json!({ "id": id })).await?;
    Ok(d.task.map(|task| Settings {
        task,
        tags: d.tags.into_iter().map(|t| t.name).collect(),
    }))
}

/// Writes edit on task id, a date read in the system's time zone.
pub async fn edit(c: &Client, id: &str, edit: &TaskEdit) -> Result<EditedTask, ApiError> {
    edit_in(c, id, edit, &TimeZone::system()).await
}

/// Writes edit on task id, a date read in tz.
pub async fn edit_in(
    c: &Client,
    id: &str,
    edit: &TaskEdit,
    tz: &TimeZone,
) -> Result<EditedTask, ApiError> {
    let mut d: serde_json::Map<String, Value> =
        c.graphql(&edit.document(), edit.variables(id, tz)?).await?;
    let task = d
        .remove(edit.mutation())
        .ok_or_else(|| ApiError::Decode(format!("an answer without {}", edit.mutation())))?;
    serde_json::from_value(task).map_err(|e| ApiError::Decode(e.to_string()))
}

/// Every operation of this module, for the schema test.
#[cfg(test)]
pub fn documents() -> Vec<String> {
    let mut out = vec![settings_query()];
    out.extend(all_edits().iter().map(TaskEdit::document));
    out
}

#[cfg(test)]
#[path = "settings_test.rs"]
mod tests;
