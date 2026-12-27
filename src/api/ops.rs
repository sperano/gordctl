//! The operations the views run: the selection sets the web app reads
//! (web/src/lib/*.ts in Gordon), trimmed to the fields drawn here.

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::json;

use super::model::{
    Board, CommandReceipt, GlobalChat, Inbox, Notifications, ProjectChat, ProjectEntry,
    ProjectMark, RunEventPage, Task, TaskRuns, TaskSummary, TranscriptEntry, TranscriptPage,
};
use super::subtasks::{AGENT_SUBTASKS_FIELDS, OWN_PROPOSAL_FIELDS};
use super::{ApiError, Client};

/// The fields of a task row.
const SUMMARY_FIELDS: &str = "id project title status mode agent updatedAt tags { name }";

/// The most tasks a search shows (the web app's `SEARCH_LIMIT`).
pub const SEARCH_LIMIT: usize = 50;
/// The tasks a search asks for: one more than it shows, so a longer
/// answer says the list was cut.
const SEARCH_ASK: usize = SEARCH_LIMIT + 1;
/// The longest query Gordon searches, in bytes (trimmed).
pub const MAX_SEARCH_BYTES: usize = 200;

/// The entries one transcript read returns: this client's own page, a
/// fifth of the web app's (`PAGE_LIMIT` in web/src/lib/thread.ts).
pub const TRANSCRIPT_PAGE: u32 = 200;
/// The most transcript pages a task page reads: five pages, as the web
/// app reads, though of fewer entries.
pub const MAX_TRANSCRIPT_PAGES: usize = 5;

/// The details pane's fields of a task page.
fn details_fields() -> String {
    let rel = format!("{{ {SUMMARY_FIELDS} }}");
    format!(
        "effort local manualSteps fixSuggestions autoMerge snoozedUntil snoozedUntilUnblocked \
         openBlockers priority tags {{ name color }} \
         relations {{ parents {rel} subtasks {rel} blockedBy {rel} blocking {rel} related {rel} }} \
         cost {{ status costUSD omittedRuns }}"
    )
}

/// The fields of a board card: a task row's, and the owner's priority,
/// tags and the open blockers.
const CARD_FIELDS: &str = "priority openBlockers tags { name color }";

const ENTRY_FIELDS: &str = "id at source kind author detail ref body key";

/// The fields of the task's runs and of their stored streams (the run
/// pane's list).
const RUNS_FIELDS: &str = "runs { name family agent state phase createdAt \
     end { phase message durationSeconds headSha exitCode reason } } \
     runStreams { taskUid runName events dropped ended createdAt }";

/// The events one run event read returns: within the web app's 1000
/// (`PAGE_LIMIT` in web/src/lib/thread.ts), small enough that a page of
/// the run pane's held output stays a few megabytes at most.
pub const RUN_EVENT_PAGE: usize = 200;

fn inbox_query() -> String {
    format!(
        "query Inbox {{ inbox {{ waitingOnYou {{ {SUMMARY_FIELDS} }} awaitingApproval {{ {SUMMARY_FIELDS} }} \
         readyToMerge {{ {SUMMARY_FIELDS} }} review {{ {SUMMARY_FIELDS} }} }} }}"
    )
}

fn board_query() -> String {
    format!(
        "query Board($project: String) {{ board(project: $project) {{ project \
         columns {{ status total tasks {{ {SUMMARY_FIELDS} {CARD_FIELDS} }} }} \
         needsApproval {{ total tasks {{ {SUMMARY_FIELDS} {CARD_FIELDS} }} }} }} }}"
    )
}

fn task_query() -> String {
    format!(
        "query Task($id: ID!) {{ task(id: $id) {{ id project title status mode agent kind messageModes \
         description descriptionFormat pullRequests {{ repository number url }} {RUNS_FIELDS} {} \
         {AGENT_SUBTASKS_FIELDS} {OWN_PROPOSAL_FIELDS} \
         transcript(limit: {TRANSCRIPT_PAGE}) {{ entries {{ {ENTRY_FIELDS} }} next }} }} }}",
        details_fields()
    )
}

fn transcript_query() -> String {
    format!(
        "query Transcript($id: ID!, $after: ID) {{ task(id: $id) {{ \
         transcript(after: $after, limit: {TRANSCRIPT_PAGE}) {{ entries {{ {ENTRY_FIELDS} }} next }} }} }}"
    )
}

fn runs_query() -> String {
    format!("query TaskRuns($id: ID!) {{ task(id: $id) {{ {RUNS_FIELDS} }} }}")
}

fn run_events_query() -> String {
    format!(
        "query RunEvents($uid: String!, $after: ID) {{ \
         runEvents(taskUid: $uid, after: $after, limit: {RUN_EVENT_PAGE}) {{ events {{ pos event }} next }} }}"
    )
}

fn search_query() -> String {
    format!(
        "query SearchTasks($query: String!, $limit: Int) {{ \
         searchTasks(query: $query, limit: $limit) {{ {SUMMARY_FIELDS} }} }}"
    )
}

const PROJECTS_QUERY: &str = "query Projects { projects }";
const PROJECT_LIST_QUERY: &str = "query ProjectList { projectList { name favorite archived } }";
const SET_PROJECT_FAVORITE: &str = "mutation SetProjectFavorite($project: String!, $on: Boolean!) { \
     setProjectFavorite(project: $project, favorite: $on) { name favorite archived } }";
const SET_PROJECT_ARCHIVED: &str = "mutation SetProjectArchived($project: String!, $on: Boolean!) { \
     setProjectArchived(project: $project, archived: $on) { name favorite archived } }";
const CHAT_PROJECTS_QUERY: &str = "query ChatProjects { chatProjects }";
const GLOBAL_CHAT_QUERY: &str = "query GlobalChat { globalChat { id } }";
const OPEN_PROJECT_CHAT: &str = "mutation OpenProjectChat($project: String!) { \
     openProjectChat(project: $project) { id project session variant } }";
const NOTIFICATIONS_QUERY: &str =
    "query Notifications { notifications { unread items { id task title project kind at } } }";
const MARK_NOTIFICATIONS_READ: &str = "mutation MarkNotificationsRead($upTo: ID!, $task: ID) { \
     markNotificationsRead(upTo: $upTo, task: $task) }";
const SEND_MESSAGE: &str = "mutation SendMessage($id: ID!, $key: String!, $mode: MessageMode!, $text: String!) { \
     sendMessage(id: $id, key: $key, mode: $mode, text: $text) { task command duplicate } }";

/// The inbox.
pub async fn inbox(c: &Client) -> Result<Inbox, ApiError> {
    #[derive(Deserialize)]
    struct Data {
        inbox: Inbox,
    }
    let d: Data = c.graphql(&inbox_query(), json!({})).await?;
    Ok(d.inbox)
}

/// The board of project, or of every project for None.
pub async fn board(c: &Client, project: Option<&str>) -> Result<Board, ApiError> {
    #[derive(Deserialize)]
    struct Data {
        board: Board,
    }
    let d: Data = c
        .graphql(&board_query(), json!({ "project": project }))
        .await?;
    Ok(d.board)
}

/// The tasks of every project query (trimmed) finds, best first: up to
/// `SEARCH_LIMIT`, and whether Gordon found more.
pub async fn search_tasks(c: &Client, query: &str) -> Result<(Vec<TaskSummary>, bool), ApiError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Data {
        search_tasks: Vec<TaskSummary>,
    }
    let vars = json!({ "query": query.trim(), "limit": SEARCH_ASK });
    let mut d: Data = c.graphql(&search_query(), vars).await?;
    let cut = d.search_tasks.len() > SEARCH_LIMIT;
    d.search_tasks.truncate(SEARCH_LIMIT);
    Ok((d.search_tasks, cut))
}

/// The projects that have tasks.
pub async fn projects(c: &Client) -> Result<Vec<String>, ApiError> {
    #[derive(Deserialize)]
    struct Data {
        projects: Vec<String>,
    }
    let d: Data = c.graphql(PROJECTS_QUERY, json!({})).await?;
    Ok(d.projects)
}

/// The projects with the owner's marks: the favourites first, the
/// archived ones last.
pub async fn project_list(c: &Client) -> Result<Vec<ProjectEntry>, ApiError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Data {
        project_list: Vec<ProjectEntry>,
    }
    let d: Data = c.graphql(PROJECT_LIST_QUERY, json!({})).await?;
    Ok(d.project_list)
}

/// Sets project's mark to on, answering the project's marks.
pub async fn mark_project(
    c: &Client,
    project: &str,
    mark: ProjectMark,
    on: bool,
) -> Result<ProjectEntry, ApiError> {
    let (doc, field) = match mark {
        ProjectMark::Favorite => (SET_PROJECT_FAVORITE, "setProjectFavorite"),
        ProjectMark::Archived => (SET_PROJECT_ARCHIVED, "setProjectArchived"),
    };
    let mut d: HashMap<String, ProjectEntry> = c
        .graphql(doc, json!({ "project": project, "on": on }))
        .await?;
    d.remove(field)
        .ok_or_else(|| ApiError::Decode(format!("no {field} in the answer")))
}

/// The projects that have a chat (an ask Session).
pub async fn chat_projects(c: &Client) -> Result<Vec<String>, ApiError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Data {
        chat_projects: Vec<String>,
    }
    let d: Data = c.graphql(CHAT_PROJECTS_QUERY, json!({})).await?;
    Ok(d.chat_projects)
}

/// The global chat task.
pub async fn global_chat(c: &Client) -> Result<GlobalChat, ApiError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Data {
        global_chat: GlobalChat,
    }
    let d: Data = c.graphql(GLOBAL_CHAT_QUERY, json!({})).await?;
    Ok(d.global_chat)
}

/// project's chat task, created on its first open.
pub async fn open_project_chat(c: &Client, project: &str) -> Result<ProjectChat, ApiError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Data {
        open_project_chat: ProjectChat,
    }
    let d: Data = c
        .graphql(OPEN_PROJECT_CHAT, json!({ "project": project }))
        .await?;
    Ok(d.open_project_chat)
}

/// The unread notifications, newest first, and how many are unread.
pub async fn notifications(c: &Client) -> Result<Notifications, ApiError> {
    #[derive(Deserialize)]
    struct Data {
        notifications: Notifications,
    }
    let d: Data = c.graphql(NOTIFICATIONS_QUERY, json!({})).await?;
    Ok(d.notifications)
}

/// Marks read the unread notifications whose id is at most up_to, only
/// task's (a Gordon id) when given; answers how many were marked.
pub async fn mark_notifications_read(
    c: &Client,
    up_to: &str,
    task: Option<&str>,
) -> Result<i64, ApiError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Data {
        mark_notifications_read: i64,
    }
    let vars = json!({ "upTo": up_to, "task": task });
    let d: Data = c.graphql(MARK_NOTIFICATIONS_READ, vars).await?;
    Ok(d.mark_notifications_read)
}

/// The task page: the task and its transcript, every page up to
/// `MAX_TRANSCRIPT_PAGES`; None when there is no such task. truncated
/// reports a transcript longer than what was read.
pub async fn task(c: &Client, id: &str) -> Result<Option<(Task, bool)>, ApiError> {
    #[derive(Deserialize)]
    struct Data {
        task: Option<Task>,
    }
    let d: Data = c.graphql(&task_query(), json!({ "id": id })).await?;
    let Some(mut task) = d.task else {
        return Ok(None);
    };
    let mut next = task.transcript.next.take();
    for _ in 1..MAX_TRANSCRIPT_PAGES {
        let Some(after) = next else { break };
        let page = transcript_page(c, id, &after).await?;
        task.transcript.entries.extend(page.entries);
        next = page.next;
    }
    Ok(Some((task, next.is_some())))
}

/// The transcript page of task id after the entry after.
async fn transcript_page(c: &Client, id: &str, after: &str) -> Result<TranscriptPage, ApiError> {
    #[derive(Deserialize)]
    struct TaskPage {
        transcript: TranscriptPage,
    }
    #[derive(Deserialize)]
    struct Data {
        task: Option<TaskPage>,
    }
    let d: Data = c
        .graphql(&transcript_query(), json!({ "id": id, "after": after }))
        .await?;
    d.task
        .map(|t| t.transcript)
        .ok_or_else(|| ApiError::NotFound("no such task".into()))
}

/// Task id's runs and their stored streams; None when there is no such
/// task.
pub async fn task_runs(c: &Client, id: &str) -> Result<Option<TaskRuns>, ApiError> {
    #[derive(Deserialize)]
    struct Data {
        task: Option<TaskRuns>,
    }
    let d: Data = c.graphql(&runs_query(), json!({ "id": id })).await?;
    Ok(d.task)
}

/// The page of run stream uid's stored events after position after (0:
/// from the first).
pub async fn run_events(c: &Client, uid: &str, after: u64) -> Result<RunEventPage, ApiError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Data {
        run_events: RunEventPage,
    }
    let after = (after > 0).then(|| after.to_string());
    let d: Data = c
        .graphql(&run_events_query(), json!({ "uid": uid, "after": after }))
        .await?;
    Ok(d.run_events)
}

/// The newest entry of a transcript, which a stream resumes after.
pub fn last_entry(entries: &[TranscriptEntry]) -> Option<&str> {
    entries.last().map(|e| e.id.as_str())
}

/// Sends text to task id in mode (ASK, DO, NOTE, FAN_OUT) under key.
pub async fn send_message(
    c: &Client,
    id: &str,
    key: &str,
    mode: &str,
    text: &str,
) -> Result<CommandReceipt, ApiError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Data {
        send_message: CommandReceipt,
    }
    let vars = json!({ "id": id, "key": key, "mode": mode, "text": text });
    let d: Data = c.graphql(SEND_MESSAGE, vars).await?;
    Ok(d.send_message)
}

/// A fresh idempotency key: a retry after a lost answer must send the
/// same one.
pub fn new_key() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// The transcript key of the owner's message sent on task (its Gordon
/// id) under key: Gordon prefixes the client's key with `web-`.
pub fn message_key(task: &str, key: &str) -> String {
    format!("command/task/{task}/web-{key}")
}

/// The transcript key of the notice of that command refused.
pub fn refusal_key(task: &str, key: &str) -> String {
    format!("{}/refused", message_key(task, key))
}

/// Every operation this client sends, which the tests validate against
/// the copy of Gordon's schema in `schema/`.
#[cfg(test)]
pub fn documents() -> Vec<String> {
    let mut out = vec![
        inbox_query(),
        board_query(),
        task_query(),
        transcript_query(),
        runs_query(),
        run_events_query(),
        search_query(),
        PROJECTS_QUERY.to_string(),
        PROJECT_LIST_QUERY.to_string(),
        SET_PROJECT_FAVORITE.to_string(),
        SET_PROJECT_ARCHIVED.to_string(),
        CHAT_PROJECTS_QUERY.to_string(),
        GLOBAL_CHAT_QUERY.to_string(),
        OPEN_PROJECT_CHAT.to_string(),
        SEND_MESSAGE.to_string(),
        NOTIFICATIONS_QUERY.to_string(),
        MARK_NOTIFICATIONS_READ.to_string(),
    ];
    out.extend(super::commands::documents());
    out.extend(super::infra::documents());
    out.extend(super::edits::documents());
    out.extend(super::newtask::documents());
    out.extend(super::settings::documents());
    out.extend(super::subtasks::documents());
    out
}

#[cfg(test)]
#[path = "ops_test.rs"]
mod tests;
