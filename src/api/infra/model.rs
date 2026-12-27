//! The schema's types of the operations screens (builds.graphqls,
//! pods.graphqls, the limits of schema.graphqls and accounts.graphqls),
//! trimmed to the fields drawn. Enums and the store's states stay strings.

use serde::Deserialize;

/// The image build queues and builders (`Builds`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Builds {
    pub snapshot: BuildSnapshot,
}

/// One read of the queues (`BuildSnapshot`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildSnapshot {
    pub generated_at: String,
    pub builders: Vec<Builder>,
    pub queues: Vec<BuildQueue>,
}

/// One (image, environment) queue (`BuildQueue`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct BuildQueue {
    pub image: String,
    pub environment: String,
    #[serde(default)]
    pub running: Option<Build>,
    /// In start order.
    pub pending: Vec<Build>,
    /// The last ones, newest first.
    pub finished: Vec<Build>,
}

/// A build request (`Build`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Build {
    pub id: String,
    pub image: String,
    pub environment: String,
    /// manual or branch-head.
    pub kind: String,
    #[serde(rename = "ref")]
    pub reference: String,
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub sha: Option<String>,
    /// queued, waiting, running, succeeded, failed, superseded, deferred
    /// or cancelled.
    pub state: String,
    #[serde(default)]
    pub reason: Option<String>,
    pub requested_by: String,
    pub attempt: i64,
    /// The build's Kelos Task: its output is read by this name.
    #[serde(default)]
    pub task_name: Option<String>,
    pub created_at: String,
    #[serde(default)]
    pub started_at: Option<String>,
    #[serde(default)]
    pub finished_at: Option<String>,
    #[serde(default)]
    pub cancelled_by: Option<String>,
    #[serde(default)]
    pub node: Option<String>,
}

/// A BuildKit builder's latest probe (`Builder`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Builder {
    pub platform: String,
    pub address: String,
    /// healthy, unreachable or refused.
    pub state: String,
    pub workers: i64,
    pub since: String,
    #[serde(default)]
    pub error: Option<String>,
}

/// A stored cancelBuild (`CancelBuildReceipt`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CancelBuildReceipt {
    pub build: String,
    pub duplicate: bool,
}

/// One stored event of a run stream (`RunEvent`): Lucarne's event as
/// JSON text.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct StoredEvent {
    pub pos: String,
    pub event: String,
}

/// The agents' live pods (`Pods`).
#[allow(clippy::struct_field_names)] // the schema's names
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Pods {
    /// OFF, UP or DOWN.
    pub status: String,
    pub namespace: String,
    pub metrics: bool,
    pub truncated: bool,
    pub pods: Vec<Pod>,
}

/// One live pod (`Pod`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pod {
    pub name: String,
    /// RUN, SESSION or OTHER.
    pub kind: String,
    pub description: String,
    /// The description naming the run's task by its title.
    #[serde(default)]
    pub detail: Option<String>,
    #[serde(default)]
    pub task_id: Option<String>,
    /// Pending, Running or Unknown.
    pub phase: String,
    pub node: String,
    pub ready: i64,
    pub containers: i64,
    pub restarts: i64,
    pub requests: PodResources,
    pub limits: PodResources,
    #[serde(default)]
    pub usage: Option<PodResources>,
}

/// CPU and memory (`PodResources`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PodResources {
    pub cpu_millis: i64,
    pub memory_bytes: i64,
}

/// A subscription account and its limits (`AccountLimit`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountLimit {
    pub credential: String,
    pub runner: String,
    #[serde(default)]
    pub account: Option<String>,
    pub default: bool,
    /// UNKNOWN, CLEAR, LIMITED or INACTIVE.
    pub state: String,
    pub windows: Vec<LimitWindow>,
    #[serde(default)]
    pub last_success_at: Option<String>,
    #[serde(default)]
    pub usage: Option<AccountUsage>,
}

/// A limit stop, still in force or not (`active`) (`LimitWindow`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LimitWindow {
    #[serde(rename = "type")]
    pub kind: String,
    pub resets_at: String,
    /// False when resets_at is an hour after the stop, not a reported
    /// reset.
    pub reset_known: bool,
    pub active: bool,
}

/// What the account's provider says of its windows (`AccountUsage`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountUsage {
    /// OK, WARNING, LIMITED or ERROR.
    pub state: String,
    pub plan: String,
    pub windows: Vec<UsageWindow>,
    pub read_at: String,
    pub error: String,
}

/// One window of a provider's usage (`UsageWindow`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageWindow {
    #[serde(rename = "type")]
    pub kind: String,
    pub used_percent: f64,
    #[serde(default)]
    pub resets_at: Option<String>,
}

/// One GitHub rate limit budget (`GitHubRateLimit`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitHubRateLimit {
    pub resource: String,
    pub limit: i64,
    pub remaining: i64,
    pub used: i64,
    pub resets_at: String,
    pub read_at: String,
}
