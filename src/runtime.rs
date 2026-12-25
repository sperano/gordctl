//! Runs the app in the terminal: draws it, feeds it keys, answers and
//! the refresh clock, and carries out its effects.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use crossterm::event::{Event, EventStream, KeyEventKind};
use futures_util::StreamExt;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use crate::alert::Alerter;
use crate::api::commands::Command;
use crate::api::{Client, commands, infra, ops};
use crate::app::{App, Chat, Effect, Msg};
use crate::browser;
use crate::settings::Settings;
use crate::ui;
use crate::{state, stream};

/// How often the inbox and the board are read again while shown, and
/// the notifications on every screen: they have no stream (the web
/// app's 30 s).
pub const REFRESH_INTERVAL: Duration = Duration::from_secs(30);
/// The answers and stream events waiting for the app at most: a stream
/// waits while the app catches up.
pub const MSG_QUEUE: usize = 1024;
/// The stream events waiting for the forwarder at most.
const UPDATE_QUEUE: usize = 256;

/// Runs the client until the user quits, as settings say; project_file
/// remembers the board's project between runs (None: nothing is
/// remembered).
pub async fn run(
    client: Client,
    settings: &Settings,
    project_file: Option<PathBuf>,
) -> io::Result<()> {
    let alerter = Alerter::new(settings.notifications.alert, Box::new(io::stdout()));
    let mut terminal = ratatui::init();
    let result = event_loop(&mut terminal, client, alerter, project_file).await;
    ratatui::restore();
    result
}

async fn event_loop(
    terminal: &mut ratatui::DefaultTerminal,
    client: Client,
    alerter: Alerter,
    project_file: Option<PathBuf>,
) -> io::Result<()> {
    let (tx, mut rx) = mpsc::channel(MSG_QUEUE);
    let host = client.server().host().to_string();
    let remembered = remembered_project(project_file.as_deref());
    let mut exec = Executor::new(client, tx, alerter, project_file);
    let (mut app, mut fx) = App::new(host, ops::new_key);
    app.zone = jiff::tz::TimeZone::system();
    fx.extend(app.restore_project(remembered));
    exec.run(fx);
    let color = ui::color_enabled(std::env::var_os("NO_COLOR").as_deref());
    let mut keys = EventStream::new();
    let mut refresh = refresh_clock();
    let mut cache = ui::Cache::default();
    while !app.quit {
        terminal.draw(|f| ui::draw(f, &app, color, &mut cache))?;
        let fx = tokio::select! {
            ev = keys.next() => match ev {
                Some(Ok(Event::Key(k))) if k.kind == KeyEventKind::Press => app.key(k),
                Some(Ok(_)) => vec![],
                Some(Err(e)) => return Err(e),
                None => return Ok(()),
            },
            Some(msg) = rx.recv() => app.update(msg),
            _ = refresh.tick() => app.update(Msg::Refresh),
        };
        exec.run(fx);
    }
    exec.stop_follow();
    exec.stop_builds();
    Ok(())
}

/// The refresh clock: its first tick one interval from now, and the ticks
/// missed while the process was stopped or the loop busy skipped, not
/// fired at once (each would start its own reads).
fn refresh_clock() -> tokio::time::Interval {
    let mut clock = tokio::time::interval_at(
        tokio::time::Instant::now() + REFRESH_INTERVAL,
        REFRESH_INTERVAL,
    );
    clock.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    clock
}

/// The project remembered in file (None: every project).
fn remembered_project(file: Option<&Path>) -> Result<Option<String>, String> {
    let Some(f) = file else { return Ok(None) };
    state::load_project(f).map_err(|e| format!("{}: {e}", f.display()))
}

/// Carries out effects, each in a task of its own that answers a Msg.
pub struct Executor {
    client: Client,
    tx: mpsc::Sender<Msg>,
    /// Where the board's project is remembered; None: it is not.
    project_file: Option<PathBuf>,
    /// The stream followed, aborted when another is followed.
    follow: Option<JoinHandle<()>>,
    /// The builds subscription followed, aborted when another is.
    builds: Option<JoinHandle<()>>,
    alerter: Alerter,
    /// The program a link is opened with (`browser::opener`).
    opener: &'static str,
    /// The number of the last save started.
    saves: u64,
    /// The number of the last save written: one finishing after a newer
    /// one is not written.
    saved: Arc<Mutex<u64>>,
}

impl Executor {
    pub fn new(
        client: Client,
        tx: mpsc::Sender<Msg>,
        alerter: Alerter,
        project_file: Option<PathBuf>,
    ) -> Self {
        Self {
            client,
            tx,
            project_file,
            follow: None,
            builds: None,
            alerter,
            opener: browser::opener(),
            saves: 0,
            saved: Arc::default(),
        }
    }

    /// Starts every effect of fx.
    pub fn run(&mut self, fx: Vec<Effect>) {
        for e in fx {
            self.start(e);
        }
    }

    fn start(&mut self, e: Effect) {
        let c = self.client.clone();
        match e {
            Effect::StopFollow => self.stop_follow(),
            Effect::Follow {
                id,
                cursor,
                generation,
            } => {
                self.stop_follow();
                self.follow = Some(tokio::spawn(follow(
                    c,
                    id,
                    cursor,
                    generation,
                    self.tx.clone(),
                )));
            }
            Effect::LoadInbox(n) => self.answer(async move { Msg::Inbox(n, ops::inbox(&c).await) }),
            Effect::LoadBoard(p, n) => {
                self.answer(async move { Msg::Board(n, ops::board(&c, p.as_deref()).await) });
            }
            Effect::LoadProjects(n) => {
                self.answer(async move { Msg::Projects(n, ops::project_list(&c).await) });
            }
            Effect::MarkProject { project, mark, on } => self.answer(async move {
                Msg::Marked(mark, ops::mark_project(&c, &project, mark, on).await)
            }),
            Effect::SaveProject(project) => self.save_project(project),
            Effect::LoadChatProjects => {
                self.answer(async move { Msg::ChatProjects(ops::chat_projects(&c).await) });
            }
            Effect::OpenChat(chat, n) => {
                self.answer(async move { Msg::ChatOpened(n, open_chat(&c, &chat).await) });
            }
            Effect::LoadTask { id, generation } => {
                self.answer(async move { Msg::Task(generation, ops::task(&c, &id).await) });
            }
            Effect::LoadRuns {
                id,
                generation,
                request,
            } => self.answer(runs(c, id, generation, request)),
            Effect::LoadRunEvents {
                generation,
                uid,
                after,
                request,
            } => self.answer(run_events(c, generation, uid, after, request)),
            Effect::Send {
                generation,
                id,
                key,
                mode,
                text,
            } => self.answer(send(c, generation, id, key, mode, text)),
            Effect::LoadNotifications(n) => self.load_notifications(c, n),
            Effect::MarkRead { up_to, task } => self.mark_read(c, up_to, task),
            Effect::Alert(text) => self.alerter.alert(&text),
            Effect::OpenUrl(url) => self.open_url(url),
            Effect::LoadCommandTask { id, request } => self.answer(async move {
                Msg::CommandTask(request, commands::command_task(&c, &id).await)
            }),
            Effect::Command { id, key, command } => self.answer(send_command(c, id, key, command)),
            Effect::PollOutcome { id, key, after } => self.answer(outcome(c, id, key, after)),
            Effect::NoticeTimer { id, after } => self.answer(async move {
                tokio::time::sleep(after).await;
                Msg::NoticeTimer(id)
            }),
            Effect::SearchTimer { edit, after } => self.answer(async move {
                tokio::time::sleep(after).await;
                Msg::SearchTimer(edit)
            }),
            Effect::Search { query, edit } => {
                self.answer(async move { Msg::Search(edit, ops::search_tasks(&c, &query).await) });
            }
            Effect::LoadPodsStatus => {
                self.answer(async move { Msg::PodsStatus(infra::pods_status(&c).await) });
            }
            Effect::LoadPods(n) => self.answer(async move { Msg::Pods(n, infra::pods(&c).await) }),
            Effect::LoadLimits(n) => self.answer(limits(c, n)),
            Effect::PollTimer { poll, after } => self.answer(async move {
                tokio::time::sleep(after).await;
                Msg::PollTimer(poll)
            }),
            Effect::FollowBuilds(g) => {
                self.stop_builds();
                self.builds = Some(tokio::spawn(follow_builds(c, g, self.tx.clone())));
            }
            Effect::StopBuilds => self.stop_builds(),
            Effect::LoadBuildOutput { name, held, read } => {
                self.answer(build_output(c, name, held, read));
            }
            Effect::CancelBuild { id, key } => self.answer(async move {
                let r = infra::cancel_build(&c, &id, &key).await;
                Msg::CancelBuildSent(key, r)
            }),
            Effect::PollCancelBuild { key, after } => self.answer(poll_cancel_build(c, key, after)),
        }
    }

    /// Ends the builds subscription, if any.
    pub fn stop_builds(&mut self) {
        if let Some(h) = self.builds.take() {
            h.abort();
        }
    }

    /// Opens url with the opener, answering what it did.
    fn open_url(&self, url: String) {
        let opener = self.opener;
        self.answer(async move { Msg::Opened(browser::open(opener, &url).await) });
    }

    /// Reads the notifications, answering with read n's number.
    fn load_notifications(&self, c: Client, n: u64) {
        self.answer(async move { Msg::Notifications(n, ops::notifications(&c).await) });
    }

    /// Marks read the notifications up to that id, only task's when given.
    fn mark_read(&self, c: Client, up_to: String, task: Option<String>) {
        self.answer(async move {
            let r = ops::mark_notifications_read(&c, &up_to, task.as_deref()).await;
            Msg::NotificationsMarked(task, r)
        });
    }

    /// Writes project to the project file off the event loop, answering
    /// whether it was written.
    fn save_project(&mut self, project: Option<String>) {
        let Some(f) = self.project_file.clone() else {
            return;
        };
        self.saves += 1;
        let (n, saved) = (self.saves, Arc::clone(&self.saved));
        self.answer(async move {
            let r = tokio::task::spawn_blocking(move || {
                save_newest(&saved, n, &f, project.as_deref())
                    .map_err(|e| format!("{}: {e}", f.display()))
            })
            .await
            .unwrap_or_else(|e| Err(e.to_string()));
            Msg::ProjectSaved(r)
        });
    }

    /// Ends the stream followed, if any.
    pub fn stop_follow(&mut self) {
        if let Some(h) = self.follow.take() {
            h.abort();
        }
    }

    fn answer(&self, f: impl Future<Output = Msg> + Send + 'static) {
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let _ = tx.send(f.await).await;
        });
    }
}

/// Writes save n of project to f unless a newer save was attempted:
/// saves finishing out of order leave the newest project, and a newer
/// save that failed is not undone by an older one.
fn save_newest(saved: &Mutex<u64>, n: u64, f: &Path, project: Option<&str>) -> io::Result<()> {
    let mut last = saved.lock().unwrap_or_else(PoisonError::into_inner);
    if n < *last {
        return Ok(());
    }
    *last = n;
    state::save_project(f, project)
}

/// The chat's task id.
async fn open_chat(c: &Client, chat: &Chat) -> Result<String, crate::api::ApiError> {
    match chat {
        Chat::Global => ops::global_chat(c).await.map(|g| g.id),
        Chat::Project(p) => ops::open_project_chat(c, p).await.map(|p| p.id),
    }
}

/// The accounts' and GitHub's limits, read together, tagged with n.
async fn limits(c: Client, n: u64) -> Msg {
    let (accounts, github) = tokio::join!(infra::account_limits(&c), infra::github_rate_limits(&c));
    Msg::Limits(n, accounts, github)
}

/// Task id's runs, tagged with generation and request.
async fn runs(c: Client, id: String, generation: u64, request: u64) -> Msg {
    Msg::Runs(generation, request, ops::task_runs(&c, &id).await)
}

/// Run uid's stored events after the position after, tagged with
/// generation and request.
async fn run_events(c: Client, generation: u64, uid: String, after: u64, request: u64) -> Msg {
    let result = ops::run_events(&c, &uid, after).await;
    Msg::RunEvents {
        generation,
        uid,
        request,
        result,
    }
}

/// Sends text to task id in mode under key, tagged with generation.
async fn send(
    c: Client,
    generation: u64,
    id: String,
    key: String,
    mode: String,
    text: String,
) -> Msg {
    Msg::Sent(
        generation,
        ops::send_message(&c, &id, &key, &mode, &text).await,
    )
}

/// Sends command on task id under key.
async fn send_command(c: Client, id: String, key: String, command: Command) -> Msg {
    let r = commands::send(&c, &id, &key, &command).await;
    Msg::CommandSent(key, r)
}

/// What became of the command sent on task id under key, read once
/// after has passed.
async fn outcome(c: Client, id: String, key: String, after: Duration) -> Msg {
    tokio::time::sleep(after).await;
    let r = commands::outcome(&c, &id, &key).await;
    Msg::Outcome(key, r)
}

/// Build Task name's output after held, tagged with read.
async fn build_output(c: Client, name: String, held: Option<(String, String)>, read: u64) -> Msg {
    let held = held.as_ref().map(|(u, p)| (u.as_str(), p.as_str()));
    Msg::BuildOutput(read, infra::build_output(&c, &name, held).await)
}

/// What became of the build cancel sent under key, read once after has
/// passed.
async fn poll_cancel_build(c: Client, key: String, after: Duration) -> Msg {
    tokio::time::sleep(after).await;
    let r = infra::cancel_build_outcome(&c, &key).await;
    Msg::CancelBuildOutcome(key, r)
}

/// Follows the builds subscription, each update tagged with g.
async fn follow_builds(c: Client, g: u64, tx: mpsc::Sender<Msg>) {
    let (utx, mut urx) = mpsc::channel(UPDATE_QUEUE);
    let forward = async move {
        while let Some(u) = urx.recv().await {
            if tx.send(Msg::Builds(g, u)).await.is_err() {
                return;
            }
        }
    };
    tokio::join!(stream::builds::follow(c, utx), forward);
}

/// Follows task id's stream, each update tagged with the page's generation.
async fn follow(
    c: Client,
    id: String,
    cursor: Option<String>,
    generation: u64,
    tx: mpsc::Sender<Msg>,
) {
    let (utx, mut urx) = mpsc::channel(UPDATE_QUEUE);
    let forward = async move {
        while let Some(u) = urx.recv().await {
            if tx.send(Msg::Stream(generation, u)).await.is_err() {
                return;
            }
        }
    };
    tokio::join!(stream::follow(c, id, cursor, utx), forward);
}

#[cfg(test)]
#[path = "runtime_test.rs"]
mod tests;
