//! Follows Gordon's `builds` subscription: POST /api/graphql with
//! `Accept: text/event-stream`, an `event: next` per answer (the builds
//! now, then again whenever they change) and `event: complete` when the
//! stream ends (its 30 minutes' lifetime, a deploy). The token listener
//! serves it as the web listener does, checking the token again while it
//! lasts. It reconnects as the task stream does (`policy::Backoff`).

use std::time::Duration;

use eventsource_stream::Eventsource;
use futures_util::StreamExt;
use serde::Deserialize;
use tokio::sync::mpsc;

use super::Status;
use super::policy::{self, Backoff, EventGuard, Next};
use crate::api::infra::{self, model::Builds};
use crate::api::{self, ApiError, Client};

/// The event of one answer. gqlgen ends the stream with `event:
/// complete` and no data, which eventsource-stream drops (it keeps only
/// events with data): the end of the body is the stream's end.
const EVENT_NEXT: &str = "next";

/// What the subscription tells its reader.
#[derive(Debug, Clone, PartialEq)]
pub enum BuildsUpdate {
    Builds(Builds),
    Status(Status),
}

/// How one connection ended.
enum Ended {
    /// The body ended; answered says whether an answer came first.
    Complete { answered: bool },
    /// The connection broke, or the stream answered errors.
    Broken(String),
    /// The server refused to open it.
    Refused(ApiError),
    /// The reader went away.
    Dropped,
}

/// Follows the builds subscription, sending every answer and status
/// change to tx, until a refusal no retry lifts or tx closes.
pub async fn follow(client: Client, tx: mpsc::Sender<BuildsUpdate>) {
    follow_with(client, tx, tokio::time::sleep).await;
}

/// follow, waiting between attempts with wait_for (tests pass one that
/// records the waits and returns at once).
pub async fn follow_with<W, F>(client: Client, tx: mpsc::Sender<BuildsUpdate>, wait_for: W)
where
    W: Fn(Duration) -> F,
    F: Future<Output = ()>,
{
    let mut backoff = Backoff::default();
    loop {
        if tx
            .send(BuildsUpdate::Status(Status::Connecting))
            .await
            .is_err()
        {
            return;
        }
        let (next, reason) = match connect(&client, &mut backoff, &tx).await {
            Ended::Dropped => return,
            Ended::Complete { answered: true } => (Next::Retry(backoff.planned()), None),
            Ended::Complete { answered: false } => (
                Next::Retry(backoff.failed(None)),
                Some("the stream ended without an answer".to_string()),
            ),
            Ended::Broken(why) => (Next::Retry(backoff.failed(None)), Some(why)),
            Ended::Refused(e) => (after_refusal(&e, &mut backoff), Some(e.to_string())),
        };
        let wait = match next {
            Next::Stop(why) => {
                let _ = tx.send(BuildsUpdate::Status(Status::Stopped(why))).await;
                return;
            }
            Next::Retry(wait) => wait,
        };
        if let Some(reason) = reason {
            let status = Status::Retrying { wait, reason };
            if tx.send(BuildsUpdate::Status(status)).await.is_err() {
                return;
            }
        }
        (wait_for)(wait).await;
    }
}

/// What a refused connection means: a 429, a timeout or a server error
/// retries; any other refusal (the token, a schema Gordon no longer
/// takes) stops.
fn after_refusal(e: &ApiError, backoff: &mut Backoff) -> Next {
    match e {
        ApiError::TooMany { retry_after, .. } => Next::Retry(backoff.failed(*retry_after)),
        e if e.is_transient() => Next::Retry(backoff.failed(None)),
        e => Next::Stop(e.to_string()),
    }
}

/// One connection: opens it and forwards its answers until it ends.
async fn connect(client: &Client, backoff: &mut Backoff, tx: &mpsc::Sender<BuildsUpdate>) -> Ended {
    let req = client.graphql_stream(&infra::builds_subscription());
    let resp = match req.send().await {
        Ok(r) => r,
        Err(e) => return Ended::Broken(api::transport(e).to_string()),
    };
    if !resp.status().is_success() {
        return Ended::Refused(api::refused(resp).await);
    }
    if tx.send(BuildsUpdate::Status(Status::Open)).await.is_err() {
        return Ended::Dropped;
    }
    let mut guard = EventGuard::default();
    let bytes = resp.bytes_stream().map(move |chunk| match chunk {
        Ok(b) if guard.feed(&b) => Ok(b),
        Ok(_) => Err(format!(
            "an event larger than {} bytes",
            policy::MAX_EVENT_BYTES
        )),
        Err(e) => Err(api::transport(e).to_string()),
    });
    let mut events = bytes.eventsource();
    let mut answered = false;
    while let Some(item) = events.next().await {
        let ev = match item {
            Ok(ev) => ev,
            Err(e) => return Ended::Broken(e.to_string()),
        };
        if ev.event != EVENT_NEXT {
            continue;
        }
        let builds = match decode(&ev.data) {
            Ok(b) => b,
            Err(why) => return Ended::Broken(why),
        };
        answered = true;
        backoff.opened();
        if tx.send(BuildsUpdate::Builds(builds)).await.is_err() {
            return Ended::Dropped;
        }
    }
    Ended::Complete { answered }
}

/// The builds of one `next` event's answer, or why it has none.
pub(crate) fn decode(data: &str) -> Result<Builds, String> {
    #[derive(Deserialize)]
    struct Data {
        builds: Builds,
    }
    #[derive(Deserialize)]
    struct Message {
        message: String,
    }
    #[derive(Deserialize)]
    struct Answer {
        data: Option<Data>,
        #[serde(default)]
        errors: Vec<Message>,
    }
    let a: Answer =
        serde_json::from_str(data).map_err(|e| format!("an unreadable builds answer: {e}"))?;
    if !a.errors.is_empty() {
        let messages: Vec<String> = a.errors.into_iter().map(|m| m.message).collect();
        return Err(messages.join("; "));
    }
    a.data
        .map(|d| d.builds)
        .ok_or_else(|| "a builds answer without data".to_string())
}

#[cfg(test)]
#[path = "builds_test.rs"]
mod tests;
