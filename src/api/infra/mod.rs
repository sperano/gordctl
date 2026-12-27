//! The operations screens' reads and the build cancel: the image builds
//! (the `builds` subscription, `buildOutput` and its `runEvents`,
//! `cancelBuild` and its outcome), the agents' pods, and the accounts'
//! and GitHub's limits. The selection sets are the web app's
//! (web/src/lib/builds.ts, buildoutput.ts, pods.ts, limits.ts in Gordon),
//! trimmed to the fields drawn here.

pub mod model;

use serde::Deserialize;
use serde_json::json;

use super::model::{CommandOutcome, RunStream};
use super::{ApiError, Client};
use model::{AccountLimit, CancelBuildReceipt, GitHubRateLimit, Pods, StoredEvent};

/// The events one `runEvents` read asks for (the schema's default).
pub const OUTPUT_PAGE: u32 = 500;
/// The most `runEvents` pages one output read takes: a longer output is
/// read on by the next read.
pub const MAX_OUTPUT_PAGES: usize = 10;

const BUILD_FIELDS: &str = "id image environment kind ref branch sha state reason requestedBy \
     attempt taskName createdAt startedAt finishedAt cancelledBy node";

/// The builds subscription, which `crate::stream::builds` follows.
pub fn builds_subscription() -> String {
    format!(
        "subscription Builds {{ builds {{ snapshot {{ generatedAt \
         builders {{ platform address state workers since error }} \
         queues {{ image environment running {{ {BUILD_FIELDS} }} pending {{ {BUILD_FIELDS} }} \
         finished {{ {BUILD_FIELDS} }} }} }} }} }}"
    )
}

const BUILD_OUTPUT_QUERY: &str = "query BuildOutput($name: String!) { \
     buildOutput(taskName: $name) { taskUid runName events ended } }";
const RUN_EVENTS_QUERY: &str = "query BuildRunEvents($uid: String!, $after: ID, $limit: Int) { \
     runEvents(taskUid: $uid, after: $after, limit: $limit) { events { pos event } next } }";
const CANCEL_BUILD: &str = "mutation CancelBuild($id: String!, $key: String!) { \
     cancelBuild(id: $id, key: $key) { build duplicate } }";
const CANCEL_OUTCOME_QUERY: &str = "query CancelBuildOutcome($key: String!) { \
     cancelBuildOutcome(key: $key) { state unchanged reason } }";

const RESOURCES: &str = "cpuMillis memoryBytes";

fn pods_query() -> String {
    format!(
        "query Pods {{ pods {{ status namespace metrics truncated pods {{ name kind description \
         detail taskId phase node ready containers restarts requests {{ {RESOURCES} }} \
         limits {{ {RESOURCES} }} usage {{ {RESOURCES} }} }} }} }}"
    )
}

const PODS_STATUS_QUERY: &str = "query PodsStatus { pods { status } }";
const LIMITS_QUERY: &str = "query AccountLimits { accountLimits { credential runner account \
     default state lastSuccessAt windows { type resetsAt resetKnown active } \
     usage { state plan readAt error windows { type usedPercent resetsAt } } } }";
const GITHUB_LIMITS_QUERY: &str = "query GitHubRateLimits { \
     githubRateLimits { resource limit remaining used resetsAt readAt } }";

/// What one read of a build's output found: the stream's header and
/// the events stored after the position held.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputRead {
    pub stream: RunStream,
    pub events: Vec<StoredEvent>,
    /// Whether more events are stored than this read took
    /// (`MAX_OUTPUT_PAGES`).
    pub more: bool,
}

/// The stored output of build Task name, read after held (a stream's
/// Task UID and the position of its last event held): every event of a
/// stream whose UID is not held's. None while Gordon holds no stream of
/// it.
pub async fn build_output(
    c: &Client,
    name: &str,
    held: Option<(&str, &str)>,
) -> Result<Option<OutputRead>, ApiError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Data {
        build_output: Option<RunStream>,
    }
    let d: Data = c
        .graphql(BUILD_OUTPUT_QUERY, json!({ "name": name }))
        .await?;
    let Some(stream) = d.build_output else {
        return Ok(None);
    };
    let mut after = held
        .filter(|(uid, _)| *uid == stream.task_uid)
        .map(|(_, pos)| pos.to_owned());
    let mut events = Vec::new();
    let mut more = false;
    for page in 0..MAX_OUTPUT_PAGES {
        let p = run_events(c, &stream.task_uid, after.as_deref()).await?;
        let full = p.next.is_some() && !p.events.is_empty();
        if let Some(last) = p.events.last() {
            after = Some(last.pos.clone());
        }
        events.extend(p.events);
        if !full {
            break;
        }
        more = page + 1 == MAX_OUTPUT_PAGES;
    }
    Ok(Some(OutputRead {
        stream,
        events,
        more,
    }))
}

#[derive(Deserialize)]
struct EventPage {
    events: Vec<StoredEvent>,
    #[serde(default)]
    next: Option<String>,
}

async fn run_events(c: &Client, uid: &str, after: Option<&str>) -> Result<EventPage, ApiError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Data {
        run_events: EventPage,
    }
    let vars = json!({ "uid": uid, "after": after, "limit": OUTPUT_PAGE });
    let d: Data = c.graphql(RUN_EVENTS_QUERY, vars).await?;
    Ok(d.run_events)
}

/// Queues the cancel of build id under key.
pub async fn cancel_build(c: &Client, id: &str, key: &str) -> Result<CancelBuildReceipt, ApiError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Data {
        cancel_build: CancelBuildReceipt,
    }
    let d: Data = c
        .graphql(CANCEL_BUILD, json!({ "id": id, "key": key }))
        .await?;
    Ok(d.cancel_build)
}

/// What became of the cancelBuild stored under key.
pub async fn cancel_build_outcome(c: &Client, key: &str) -> Result<CommandOutcome, ApiError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Data {
        cancel_build_outcome: CommandOutcome,
    }
    let d: Data = c
        .graphql(CANCEL_OUTCOME_QUERY, json!({ "key": key }))
        .await?;
    Ok(d.cancel_build_outcome)
}

/// The agents' live pods.
pub async fn pods(c: &Client) -> Result<Pods, ApiError> {
    #[derive(Deserialize)]
    struct Data {
        pods: Pods,
    }
    let d: Data = c.graphql(&pods_query(), json!({})).await?;
    Ok(d.pods)
}

/// Whether the pods page is on: the pods' status alone (OFF, UP, DOWN).
pub async fn pods_status(c: &Client) -> Result<String, ApiError> {
    #[derive(Deserialize)]
    struct Status {
        status: String,
    }
    #[derive(Deserialize)]
    struct Data {
        pods: Status,
    }
    let d: Data = c.graphql(PODS_STATUS_QUERY, json!({})).await?;
    Ok(d.pods.status)
}

/// The agents' subscription accounts and their limits.
pub async fn account_limits(c: &Client) -> Result<Vec<AccountLimit>, ApiError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Data {
        account_limits: Vec<AccountLimit>,
    }
    let d: Data = c.graphql(LIMITS_QUERY, json!({})).await?;
    Ok(d.account_limits)
}

/// The GitHub App installation's rate limits.
pub async fn github_rate_limits(c: &Client) -> Result<Vec<GitHubRateLimit>, ApiError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Data {
        github_rate_limits: Vec<GitHubRateLimit>,
    }
    let d: Data = c.graphql(GITHUB_LIMITS_QUERY, json!({})).await?;
    Ok(d.github_rate_limits)
}

/// Every operation of this module, for the schema test.
#[cfg(test)]
pub fn documents() -> Vec<String> {
    vec![
        builds_subscription(),
        BUILD_OUTPUT_QUERY.to_string(),
        RUN_EVENTS_QUERY.to_string(),
        CANCEL_BUILD.to_string(),
        CANCEL_OUTCOME_QUERY.to_string(),
        pods_query(),
        PODS_STATUS_QUERY.to_string(),
        LIMITS_QUERY.to_string(),
        GITHUB_LIMITS_QUERY.to_string(),
    ]
}

#[cfg(test)]
#[path = "mod_test.rs"]
mod tests;
