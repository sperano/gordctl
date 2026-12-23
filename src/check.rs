//! The first-run check: one read before the terminal is taken (or the
//! question sent), so a refused token or a server that cannot be reached
//! is one message naming the setting to fix, not an error inside the app.

use crate::api::{ApiError, Client, ops};
use crate::config::{ServerOrigin, TokenOrigin};

/// Where the client's settings came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Origins {
    pub server: ServerOrigin,
    pub token: TokenOrigin,
}

/// Where the API tokens are minted, for the refused token's message.
const MINT_HINT: &str = "mint one in the web app (Settings, API tokens)";
/// What the server setting must name, for a server that is not Gordon's API.
const LISTENER_HINT: &str = "set it to the token listener's URL";

/// Reads the project list: Ok when Gordon answers it with this token.
pub async fn check(c: &Client, origins: &Origins) -> Result<(), String> {
    ops::projects(c)
        .await
        .map(drop)
        .map_err(|e| explain(&e, &c.server().to_string(), origins))
}

/// The message for e, the error of the check's read of server.
pub fn explain(e: &ApiError, server: &str, origins: &Origins) -> String {
    let from = &origins.server;
    match e {
        ApiError::Unauthorized(m) => format!(
            "Gordon at {server} refused the API token from {} ({m}): {MINT_HINT}",
            origins.token
        ),
        ApiError::Transport(m) => format!("cannot reach Gordon at {server}, from {from}: {m}"),
        ApiError::NotFound(_) | ApiError::Decode(_) | ApiError::GraphQL(_) => {
            format!("{server}, from {from}, does not answer as Gordon's API ({e}): {LISTENER_HINT}")
        }
        _ => format!("Gordon at {server}, from {from}: {e}"),
    }
}

#[cfg(test)]
#[path = "check_test.rs"]
mod tests;
