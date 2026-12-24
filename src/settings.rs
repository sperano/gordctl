//! The config file, `$XDG_CONFIG_HOME/gordctl/config.toml`: the
//! client's preferences. A missing file is every default; a malformed
//! one, or a key it does not know, stops the client with one message.

use std::path::Path;

use serde::Deserialize;

use crate::alert::Alert;

/// The config file, under the user's configuration directory.
pub const CONFIG_FILE: &str = "gordctl/config.toml";

/// What the config file sets.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub notifications: NotificationSettings,
}

/// The `[notifications]` table.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct NotificationSettings {
    /// How a new notification alerts: off, bell, osc9 or osc777.
    pub alert: Alert,
}

/// The config file that cannot be read or does not parse.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error("the config file {path}: {reason}")]
pub struct SettingsError {
    pub path: String,
    pub reason: String,
}

/// The settings of the config file under config_dir; every default
/// when there is no directory or no file.
pub fn load(config_dir: Option<&Path>) -> Result<Settings, SettingsError> {
    let Some(p) = config_dir.map(|d| d.join(CONFIG_FILE)) else {
        return Ok(Settings::default());
    };
    let error = |reason: String| SettingsError {
        path: p.display().to_string(),
        reason,
    };
    match std::fs::read_to_string(&p) {
        Ok(raw) => toml::from_str(&raw).map_err(|e| error(e.message().to_string())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Settings::default()),
        Err(e) => Err(error(format!("cannot read it: {e}"))),
    }
}

#[cfg(test)]
#[path = "settings_test.rs"]
mod tests;
