//! Where Gordon is and the API token that opens it.

use std::fmt;
use std::path::{Path, PathBuf};

use url::Url;

/// Every API token starts with this (internal/apitoken in Gordon).
pub const TOKEN_PREFIX: &str = "gordon_pat_";
/// The base64url characters after the prefix: 256 bits, unpadded.
pub const TOKEN_SECRET_CHARS: usize = 43;
/// The token file read when neither the variable nor the flag names one,
/// under the user's configuration directory.
pub const DEFAULT_TOKEN_FILE: &str = "gordctl/token";
/// The file holding the server URL when neither the flag nor its
/// variable gives one, under the user's configuration directory.
pub const DEFAULT_SERVER_FILE: &str = "gordctl/server";
/// The configuration directory named when the user has none.
const FALLBACK_CONFIG_DIR: &str = "~/.config";

/// What is wrong with the configuration.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ConfigError {
    #[error("the server URL {0:?} is not a URL")]
    BadUrl(String),
    #[error("the server URL must be https or http, not {0:?}")]
    BadScheme(String),
    #[error("the server URL must not carry a user, a password, a query or a fragment")]
    UrlExtras,
    #[error(
        "refusing to send the API token over plain http to {0}: use https, or pass --allow-http"
    )]
    PlainHttp(String),
    #[error("no API token: set GORDON_TOKEN, pass --token-file, or write it to {0}")]
    NoToken(String),
    #[error("no server URL: set GORDON_URL, pass --server, or write it to {0}")]
    NoServer(String),
    #[error("--server or GORDON_URL: {0}")]
    ServerSetting(String),
    #[error("the server file {path}: {reason}")]
    ServerFile { path: String, reason: String },
    #[error("cannot read the token file {path}: {reason}")]
    TokenFile { path: String, reason: String },
    #[error(
        "--web-url or GORDON_WEB_URL: {0:?} is not an http(s) URL without a user, a password, a query or a fragment"
    )]
    BadWebUrl(String),
    #[error(
        "the API token is not a Gordon token: it starts with gordon_pat_ followed by 43 base64url characters"
    )]
    BadToken,
    #[error(
        "the API token from {0} is not a Gordon token: it starts with gordon_pat_ followed by 43 base64url characters"
    )]
    BadTokenIn(String),
}

/// Gordon's token listener: its base URL, ending in a slash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Server(Url);

impl Server {
    /// Parses raw, refusing plain http but to a loopback host unless
    /// allow_http is set: the token is a bearer secret.
    pub fn parse(raw: &str, allow_http: bool) -> Result<Self, ConfigError> {
        let mut url = Url::parse(raw.trim()).map_err(|_| ConfigError::BadUrl(raw.to_string()))?;
        match url.scheme() {
            "https" => {}
            "http" if allow_http || is_loopback(&url) => {}
            "http" => {
                return Err(ConfigError::PlainHttp(
                    url.host_str().unwrap_or_default().to_string(),
                ));
            }
            other => return Err(ConfigError::BadScheme(other.to_string())),
        }
        if url.host_str().is_none_or(str::is_empty) {
            return Err(ConfigError::BadUrl(raw.to_string()));
        }
        if !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return Err(ConfigError::UrlExtras);
        }
        if !url.path().ends_with('/') {
            let path = format!("{}/", url.path());
            url.set_path(&path);
        }
        Ok(Self(url))
    }

    /// path (relative, no leading slash) under the base.
    pub fn join(&self, path: &str) -> Url {
        self.0
            .join(path)
            .expect("a relative path joins any base URL")
    }

    /// segments under the base, each percent-encoded as one path segment:
    /// a '/', '?' or '#' in one stays inside it. A segment of dots alone
    /// ('.', '..') is still resolved, as the URL standard says; the task
    /// ids joined are the server's own, never one.
    pub fn join_segments(&self, segments: &[&str]) -> Url {
        let mut url = self.0.clone();
        url.path_segments_mut()
            .expect("an http(s) base has path segments")
            .pop_if_empty()
            .extend(segments);
        url
    }

    /// The host, for messages.
    pub fn host(&self) -> &str {
        self.0.host_str().unwrap_or_default()
    }
}

impl fmt::Display for Server {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0.as_str())
    }
}

/// The web app's base URL (not the token listener's): the task pages
/// the browser opens and the links copied are under it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebUrl(Url);

impl WebUrl {
    /// Parses raw: an http(s) URL with a host and no user, password,
    /// query or fragment. No token is sent there, so plain http is taken.
    pub fn parse(raw: &str) -> Result<Self, ConfigError> {
        let bad = || ConfigError::BadWebUrl(raw.to_string());
        let mut url = Url::parse(raw.trim()).map_err(|_| bad())?;
        let plain = url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none();
        if !matches!(url.scheme(), "https" | "http")
            || url.host_str().is_none_or(str::is_empty)
            || !plain
        {
            return Err(bad());
        }
        url.path_segments_mut()
            .expect("an http(s) URL has path segments")
            .pop_if_empty();
        Ok(Self(url))
    }

    /// The web page of the task of that Gordon id.
    pub fn task_page(&self, id: &str) -> String {
        let mut url = self.0.clone();
        url.path_segments_mut()
            .expect("an http(s) URL has path segments")
            .extend(["tasks", id]);
        url.into()
    }
}

/// Where the server URL came from, named in the messages that ask to fix it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServerOrigin {
    /// --server, or GORDON_URL.
    Setting,
    /// The server file under the configuration directory.
    File(PathBuf),
}

impl fmt::Display for ServerOrigin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Setting => f.write_str("--server or GORDON_URL"),
            Self::File(p) => write!(f, "the server file {}", p.display()),
        }
    }
}

/// Where the server URL comes from, first match wins: the flag (or its
/// variable), the default file under config_dir.
pub struct ServerSource<'a> {
    pub value: Option<&'a str>,
    pub config_dir: Option<&'a Path>,
}

impl ServerSource<'_> {
    /// Reads and parses the server URL, refusing plain http as
    /// [`Server::parse`] does.
    pub fn load(&self, allow_http: bool) -> Result<(Server, ServerOrigin), ConfigError> {
        if let Some(v) = self.value.filter(|v| !v.trim().is_empty()) {
            let server = Server::parse(v, allow_http)
                .map_err(|e| ConfigError::ServerSetting(e.to_string()))?;
            return Ok((server, ServerOrigin::Setting));
        }
        let Some(p) = self.config_dir.map(|d| d.join(DEFAULT_SERVER_FILE)) else {
            return Err(ConfigError::NoServer(format!(
                "{FALLBACK_CONFIG_DIR}/{DEFAULT_SERVER_FILE}"
            )));
        };
        let in_file = |reason: String| ConfigError::ServerFile {
            path: p.display().to_string(),
            reason,
        };
        let raw = match std::fs::read_to_string(&p) {
            Ok(raw) => raw,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(ConfigError::NoServer(p.display().to_string()));
            }
            Err(e) => return Err(in_file(format!("cannot read it: {e}"))),
        };
        if raw.trim().is_empty() {
            return Err(in_file("it is empty".into()));
        }
        let server = Server::parse(&raw, allow_http).map_err(|e| in_file(e.to_string()))?;
        Ok((server, ServerOrigin::File(p)))
    }
}

fn is_loopback(url: &Url) -> bool {
    match url.host() {
        Some(url::Host::Domain(d)) => d.eq_ignore_ascii_case("localhost"),
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    }
}

/// An API token. Its Debug never shows the secret.
#[derive(Clone, PartialEq, Eq)]
pub struct Token(String);

impl Token {
    /// raw, trimmed, if it is shaped as a Gordon token.
    pub fn parse(raw: &str) -> Result<Self, ConfigError> {
        let t = raw.trim();
        let secret = t.strip_prefix(TOKEN_PREFIX).ok_or(ConfigError::BadToken)?;
        let base64url = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
        if secret.len() != TOKEN_SECRET_CHARS || !secret.chars().all(base64url) {
            return Err(ConfigError::BadToken);
        }
        Ok(Self(t.to_string()))
    }

    /// The token, for the Authorization header only.
    pub fn secret(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Token(<redacted>)")
    }
}

/// Where the token came from, named in the messages that ask to fix it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenOrigin {
    /// GORDON_TOKEN.
    Variable,
    /// The file --token-file (or GORDON_TOKEN_FILE) names.
    File(PathBuf),
    /// The token file under the configuration directory.
    DefaultFile(PathBuf),
}

impl fmt::Display for TokenOrigin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Variable => f.write_str("GORDON_TOKEN"),
            Self::File(p) => write!(
                f,
                "the token file {} (--token-file or GORDON_TOKEN_FILE)",
                p.display()
            ),
            Self::DefaultFile(p) => write!(f, "the token file {}", p.display()),
        }
    }
}

/// Where the token comes from, first match wins: the variable's value,
/// the file the flag (or its variable) names, the default file under
/// config_dir.
pub struct TokenSource<'a> {
    pub value: Option<&'a str>,
    pub file: Option<&'a Path>,
    pub config_dir: Option<&'a Path>,
}

impl TokenSource<'_> {
    /// Reads the token, and where it came from.
    pub fn load(&self) -> Result<(Token, TokenOrigin), ConfigError> {
        if let Some(v) = self.value.filter(|v| !v.trim().is_empty()) {
            return parsed(v, TokenOrigin::Variable);
        }
        if let Some(f) = self.file {
            let raw = std::fs::read_to_string(f).map_err(|e| file_error(f, &e))?;
            return parsed(&raw, TokenOrigin::File(f.to_path_buf()));
        }
        let default = self.config_dir.map(|d| d.join(DEFAULT_TOKEN_FILE));
        match default {
            Some(p) => match std::fs::read_to_string(&p) {
                Ok(raw) => parsed(&raw, TokenOrigin::DefaultFile(p)),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    Err(ConfigError::NoToken(p.display().to_string()))
                }
                Err(e) => Err(file_error(&p, &e)),
            },
            None => Err(ConfigError::NoToken(format!(
                "{FALLBACK_CONFIG_DIR}/{DEFAULT_TOKEN_FILE}"
            ))),
        }
    }
}

/// raw parsed as a token, a malformed one named by its origin.
fn parsed(raw: &str, origin: TokenOrigin) -> Result<(Token, TokenOrigin), ConfigError> {
    match Token::parse(raw) {
        Ok(t) => Ok((t, origin)),
        Err(_) => Err(ConfigError::BadTokenIn(origin.to_string())),
    }
}

fn file_error(path: &Path, e: &std::io::Error) -> ConfigError {
    ConfigError::TokenFile {
        path: path.display().to_string(),
        reason: e.to_string(),
    }
}

/// The user's configuration directory: `$XDG_CONFIG_HOME`, else
/// `$HOME/.config`. A relative `$XDG_CONFIG_HOME` is ignored, as the XDG
/// base directory specification says.
pub fn config_dir(xdg: Option<&str>, home: Option<&str>) -> Option<PathBuf> {
    match (
        xdg.filter(|x| Path::new(x).is_absolute()),
        home.filter(|h| !h.is_empty()),
    ) {
        (Some(x), _) => Some(PathBuf::from(x)),
        (None, Some(h)) => Some(Path::new(h).join(".config")),
        (None, None) => None,
    }
}

#[cfg(test)]
#[path = "config_test.rs"]
mod tests;
