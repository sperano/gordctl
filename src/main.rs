//! gordctl: a terminal client of Gordon's web API on its token
//! listener. GraphQL draws the inbox, the board, the chats, the
//! notifications and the task pages; each task page follows its event stream (server-sent events)
//! for the live run and the asks' replies; `gordctl ask` puts one
//! question to the ask lane from a shell; `gordctl completions` prints a
//! shell's completion script.

mod alert;
mod api;
mod app;
mod ask;
mod browser;
mod check;
mod config;
mod desktop;
mod editor;
mod markup;
mod runevent;
mod runtime;
mod settings;
mod state;
mod stream;
mod text;
mod ui;

#[cfg(test)]
mod fixtures;

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use clap::{Args, CommandFactory, Parser, Subcommand};
use clap_complete::Shell;

use crate::api::Client;
use crate::app::Chat;
use crate::ask::Target;
use crate::check::Origins;
use crate::config::{ConfigError, ServerSource, TokenSource, WebUrl};

/// The prefix of every error printed.
const NAME: &str = env!("CARGO_PKG_NAME");

/// A terminal client for Gordon.
#[derive(Parser, Debug)]
#[command(version, about)]
struct Cli {
    #[command(flatten)]
    conn: Conn,
    /// The web app's URL, under which the task pages opened in the
    /// browser and the links copied are.
    #[arg(long, env = "GORDON_WEB_URL")]
    web_url: Option<String>,
    #[command(subcommand)]
    command: Option<Command>,
}

/// Where Gordon is and how to authenticate.
#[derive(Args, Debug)]
struct Conn {
    /// The token listener's base URL (GORDON_API_LISTEN_ADDR behind its route)
    /// (default: the URL in $XDG_CONFIG_HOME/gordctl/server).
    #[arg(long, env = "GORDON_URL")]
    server: Option<String>,
    /// A file holding the API token (default: $XDG_CONFIG_HOME/gordctl/token);
    /// GORDON_TOKEN, when set, wins.
    #[arg(long, env = "GORDON_TOKEN_FILE")]
    token_file: Option<PathBuf>,
    /// Send the token over plain http to a host other than loopback.
    #[arg(long)]
    allow_http: bool,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Ask a task, a project's chat or the global chat one question, and
    /// print the reply as it streams.
    Ask {
        /// The task asked (its Gordon id).
        #[arg(long, conflicts_with_all = ["project", "global"], required_unless_present_any = ["project", "global"])]
        task: Option<String>,
        /// Ask the project's chat instead.
        #[arg(long, conflicts_with = "global")]
        project: Option<String>,
        /// Ask the global chat instead.
        #[arg(long)]
        global: bool,
        /// How long to wait for the reply, in seconds.
        #[arg(long, default_value_t = ask::DEFAULT_TIMEOUT.as_secs())]
        timeout: u64,
        /// The question.
        #[arg(required = true, num_args = 1..)]
        question: Vec<String>,
    },
    /// Print the completion script of a shell (bash, zsh, fish, ...),
    /// without reading any setting or reaching Gordon.
    Completions {
        /// The shell completed.
        #[arg(value_enum)]
        shell: Shell,
    },
}

/// The completion script of `shell`, built in memory: `generate` panics
/// on a failed write, which stdout must report as an error instead.
fn completions(shell: Shell) -> Vec<u8> {
    let mut out = Vec::new();
    clap_complete::generate(shell, &mut Cli::command(), NAME, &mut out);
    out
}

/// The client conn and the environment configure, and where its
/// settings came from.
fn client(conn: &Conn) -> Result<(Client, Origins), String> {
    let dir = user_config_dir();
    let (server, server_origin) = ServerSource {
        value: conn.server.as_deref(),
        config_dir: dir.as_deref(),
    }
    .load(conn.allow_http)
    .map_err(|e| e.to_string())?;
    let value = std::env::var("GORDON_TOKEN").ok();
    let (token, token_origin) = TokenSource {
        value: value.as_deref(),
        file: conn.token_file.as_deref(),
        config_dir: dir.as_deref(),
    }
    .load()
    .map_err(|e| e.to_string())?;
    let origins = Origins {
        server: server_origin,
        token: token_origin,
    };
    let c = Client::new(server, token).map_err(|e| e.to_string())?;
    Ok((c, origins))
}

/// The user's configuration directory, from the environment.
fn user_config_dir() -> Option<PathBuf> {
    let xdg = std::env::var("XDG_CONFIG_HOME").ok();
    let home = std::env::var("HOME").ok();
    config::config_dir(xdg.as_deref(), home.as_deref())
}

/// The client, checked against Gordon before anything is drawn or sent.
async fn checked_client(conn: &Conn) -> Result<Client, String> {
    let (c, origins) = client(conn)?;
    check::check(&c, &origins).await?;
    Ok(c)
}

/// The web app's URL the interactive client takes: None for a
/// subcommand, which opens no page, or when none is set.
fn web_url(command: Option<&Command>, raw: Option<&str>) -> Result<Option<WebUrl>, ConfigError> {
    match raw.filter(|r| command.is_none() && !r.trim().is_empty()) {
        Some(r) => WebUrl::parse(r).map(Some),
        None => Ok(None),
    }
}

/// Where the board's project is remembered between runs.
fn project_file() -> Option<PathBuf> {
    let xdg = std::env::var("XDG_STATE_HOME").ok();
    let home = std::env::var("HOME").ok();
    state::state_dir(xdg.as_deref(), home.as_deref()).map(|d| d.join(state::PROJECT_FILE))
}

fn target(task: Option<String>, project: Option<String>, global: bool) -> Target {
    match (task, project) {
        (Some(t), _) => Target::Task(t),
        (None, Some(p)) => Target::Chat(Chat::Project(p)),
        (None, None) if global => Target::Chat(Chat::Global),
        (None, None) => unreachable!("clap requires --task, --project or --global"),
    }
}

/// Writes the completion script to `out`; a failed write is reported on `err`.
fn print_completions(shell: Shell, out: &mut impl Write, err: &mut impl Write) -> ExitCode {
    match out
        .write_all(&completions(shell))
        .and_then(|()| out.flush())
    {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            // Nothing is left to report to if stderr fails too.
            let _ = writeln!(err, "{NAME}: {e}");
            ExitCode::FAILURE
        }
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    if let Some(Command::Completions { shell }) = cli.command {
        return print_completions(shell, &mut std::io::stdout(), &mut std::io::stderr());
    }
    let web = match web_url(cli.command.as_ref(), cli.web_url.as_deref()) {
        Ok(w) => w,
        Err(e) => return fail(&e.to_string()),
    };
    let prefs = match terminal_settings(cli.command.as_ref()) {
        Ok(p) => p,
        Err(e) => return fail(&e),
    };
    let c = match checked_client(&cli.conn).await {
        Ok(c) => c,
        Err(e) => return fail(&e),
    };
    let result = match cli.command {
        None => runtime::run(c, web, &prefs, project_file())
            .await
            .map_err(|e| e.to_string()),
        Some(Command::Ask {
            task,
            project,
            global,
            timeout,
            question,
        }) => {
            let text = question.join(" ");
            let mut out = std::io::stdout();
            ask::ask(
                &c,
                target(task, project, global),
                &text,
                Duration::from_secs(timeout),
                &mut out,
            )
            .await
            .map_err(|e| e.to_string())
        }
        Some(Command::Completions { .. }) => unreachable!("printed before the client"),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => fail(&e),
    }
}

/// The terminal client's preferences (command None), read before
/// anything is drawn so a malformed file is one message; `ask` reads none.
fn terminal_settings(command: Option<&Command>) -> Result<settings::Settings, String> {
    match command {
        None => settings::load(user_config_dir().as_deref()).map_err(|e| e.to_string()),
        Some(_) => Ok(settings::Settings::default()),
    }
}

/// Reports e and fails.
fn fail(e: &str) -> ExitCode {
    eprintln!("{NAME}: {e}");
    ExitCode::FAILURE
}

#[cfg(test)]
#[path = "main_test.rs"]
mod tests;
