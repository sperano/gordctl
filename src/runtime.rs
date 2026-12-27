//! Runs the app in the terminal: draws it, feeds it keys, answers and
//! the refresh clock, and carries out its effects.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use crossterm::event::{
    DisableBracketedPaste, EnableBracketedPaste, Event, EventStream, KeyEventKind,
};
use crossterm::execute;
use crossterm::terminal::{EnterAlternateScreen, LeaveAlternateScreen};
use futures_util::StreamExt;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use crate::alert::Alerter;
use crate::api::commands::Command;
use crate::api::settings::TaskEdit;
use crate::api::{Client, commands, infra, newtask, ops, settings, subtasks};
use crate::app::newtask::NewTaskEffect;
use crate::app::outbox::Target;
use crate::app::proposals::{SubtasksEffect, SubtasksMsg};
use crate::app::{App, Chat, Effect, Msg};
use crate::browser;
use crate::config::WebUrl;
use crate::editor::{self, Suspend};
use crate::settings::Settings;
use crate::ui;
use crate::{desktop, state, stream};

mod edits;

use edits::editing;

/// How often the inbox and the board are read again while shown, and
/// the notifications on every screen: they have no stream (the web
/// app's 30 s).
pub const REFRESH_INTERVAL: Duration = Duration::from_secs(30);
/// The answers and stream events waiting for the app at most: a stream
/// waits while the app catches up.
pub const MSG_QUEUE: usize = 1024;
/// The stream events waiting for the forwarder at most.
const UPDATE_QUEUE: usize = 256;

/// Runs the client until the user quits, as settings say; web is the
/// web app's URL for the task pages opened and copied, project_file
/// remembers the board's project between runs (None: nothing is
/// remembered).
pub async fn run(
    client: Client,
    web: Option<WebUrl>,
    settings: &Settings,
    project_file: Option<PathBuf>,
) -> io::Result<()> {
    let alerter = Alerter::new(settings.notifications.alert, Box::new(io::stdout()));
    let mut terminal = ratatui::init();
    restore_paste_on_panic();
    let result = match execute!(io::stdout(), EnableBracketedPaste) {
        Ok(()) => event_loop(&mut terminal, client, web, alerter, project_file).await,
        Err(e) => Err(e),
    };
    let _ = execute!(io::stdout(), DisableBracketedPaste);
    ratatui::restore();
    result
}

/// Ends bracketed paste before the panic hook ratatui installed restores
/// the rest of the terminal.
fn restore_paste_on_panic() {
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = execute!(io::stdout(), DisableBracketedPaste);
        hook(info);
    }));
}

async fn event_loop(
    terminal: &mut ratatui::DefaultTerminal,
    client: Client,
    web: Option<WebUrl>,
    alerter: Alerter,
    project_file: Option<PathBuf>,
) -> io::Result<()> {
    let (tx, mut rx) = mpsc::channel(MSG_QUEUE);
    let host = client.server().host().to_string();
    let remembered = remembered_project(project_file.as_deref());
    let mut exec = Executor::new(client, tx, alerter, project_file);
    let (mut app, mut fx) = App::new(host, ops::new_key);
    app.zone = jiff::tz::TimeZone::system();
    app.web = web;
    fx.extend(app.restore_project(remembered));
    exec.run(fx);
    let color = ui::color_enabled(std::env::var_os("NO_COLOR").as_deref());
    let mut keys = EventStream::new();
    let mut refresh = refresh_clock();
    let mut cache = ui::Cache::default();
    while !app.quit {
        terminal.draw(|f| ui::draw(f, &app, color, &mut cache))?;
        let mut fx = tokio::select! {
            ev = keys.next() => match ev {
                Some(Ok(Event::Key(k))) if k.kind == KeyEventKind::Press => app.key(k),
                Some(Ok(Event::Paste(text))) => app.paste(&text),
                Some(Ok(_)) => vec![],
                Some(Err(e)) => return Err(e),
                None => return Ok(()),
            },
            Some(msg) = rx.recv() => app.update(msg),
            _ = refresh.tick() => app.update(Msg::Refresh),
        };
        while let Some(i) = fx.iter().position(|e| editing(e).is_some()) {
            let (text, answer) = editing(&fx.remove(i)).expect("found above");
            // The key reader would take the editor's keys: it ends while
            // the editor runs, and a new one starts after.
            drop(keys);
            let edited = editor::suspended(&mut Screen(terminal), || {
                editor::edit(&editor::from_env(), &text)
            });
            keys = EventStream::new();
            fx.extend(app.update(answer(edited?)));
        }
        exec.run(fx);
    }
    exec.stop_follow();
    exec.stop_builds();
    Ok(())
}

/// The app's terminal, handed to the editor and taken back.
struct Screen<'a>(&'a mut ratatui::DefaultTerminal);

impl Suspend for Screen<'_> {
    fn suspend(&mut self) -> io::Result<()> {
        execute!(io::stdout(), DisableBracketedPaste, LeaveAlternateScreen)?;
        crossterm::terminal::disable_raw_mode()?;
        self.0.show_cursor()
    }

    fn resume(&mut self) -> io::Result<()> {
        crossterm::terminal::enable_raw_mode()?;
        execute!(io::stdout(), EnterAlternateScreen, EnableBracketedPaste)?;
        self.0.clear()
    }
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
            // The event loop runs it: it holds the terminal.
            Effect::Edit { .. } => {}
            Effect::Follow {
                id,
                cursor,
                generation,
            } => self.start_follow(c, id, cursor, generation),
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
            Effect::LoadTask { id, generation } => self.load_task(c, id, generation),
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
            } => self.send_message(c, generation, id, key, mode, text),
            Effect::LoadNotifications(n) => self.load_notifications(c, n),
            Effect::MarkRead { up_to, task } => self.mark_read(c, up_to, task),
            Effect::Alert(text) => self.alerter.alert(&text),
            Effect::OpenUrl(url) => self.open_url(url),
            Effect::LoadCommandTask { id, request } => self.answer(async move {
                Msg::CommandTask(request, commands::command_task(&c, &id).await)
            }),
            Effect::Command { id, key, command } => self.answer(send_command(c, id, key, command)),
            Effect::LoadSettings { id, request } => self.answer(load_settings(c, id, request)),
            Effect::EditTask {
                task,
                edit,
                request,
            } => self.answer(edit_task(c, task, edit, request)),
            Effect::PollOutcome { id, key, after } => self.answer(outcome(c, id, key, after)),
            Effect::NoticeTimer { id, after } => self.answer(async move {
                tokio::time::sleep(after).await;
                Msg::NoticeTimer(id)
            }),
            Effect::Copy(text) => self.copy(&text),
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
            Effect::NewTask(e) => self.start_new_task(c, e),
            Effect::Edits(e) => self.start_edits(c, e),
            Effect::Subtasks(e) => self.start_subtasks(c, e),
        }
    }

    /// Ends the builds subscription, if any.
    pub fn stop_builds(&mut self) {
        if let Some(h) = self.builds.take() {
            h.abort();
        }
    }

    /// Starts an effect of task creation.
    fn start_new_task(&self, c: Client, e: NewTaskEffect) {
        match e {
            NewTaskEffect::LoadOptions(n) => {
                self.answer(async move { Msg::NewTaskOptions(n, newtask::options(&c).await) });
            }
            NewTaskEffect::QuickAddTimer { edit, after } => self.answer(async move {
                tokio::time::sleep(after).await;
                Msg::QuickAddTimer(edit)
            }),
            NewTaskEffect::Parse {
                line,
                project,
                edit,
            } => self.answer(async move {
                let r = newtask::parse_quick_add(&c, &line, project.as_deref()).await;
                Msg::QuickAdd(edit, r)
            }),
            NewTaskEffect::Create { key, task } => self.answer(async move {
                let r = newtask::create_task(&c, &task, &key).await;
                Msg::CreateSent(key, r)
            }),
            NewTaskEffect::PollOutcome {
                project,
                key,
                after,
            } => self.answer(async move {
                tokio::time::sleep(after).await;
                let r = newtask::create_outcome(&c, &project, &key).await;
                Msg::CreateOutcome(key, r)
            }),
            NewTaskEffect::Find {
                key,
                project,
                title,
            } => self.answer(async move {
                let r = newtask::find_created(&c, &project, &title).await;
                Msg::CreatedFound(key, r)
            }),
        }
    }

    /// Starts the proposal read or the subtask-tree read of a page.
    fn start_subtasks(&self, c: Client, e: SubtasksEffect) {
        match e {
            SubtasksEffect::LoadProposal { id, request } => self.answer(async move {
                let r = subtasks::own_proposal(&c, &id).await;
                Msg::Subtasks(SubtasksMsg::Proposal(request, r))
            }),
            SubtasksEffect::LoadGraph {
                id,
                generation,
                request,
            } => self.answer(async move {
                let result = subtasks::graph(&c, &id).await;
                Msg::Subtasks(SubtasksMsg::Graph {
                    generation,
                    request,
                    result,
                })
            }),
        }
    }

    /// Sends text in mode on task id under key, answering page
    /// generation's `Msg::Sent`.
    fn send_message(
        &self,
        c: Client,
        generation: u64,
        id: String,
        key: String,
        mode: String,
        text: String,
    ) {
        self.answer(async move {
            Msg::Sent(
                generation,
                ops::send_message(&c, &id, &key, &mode, &text).await,
            )
        });
    }

    /// Follows task id's stream after cursor, the one followed before
    /// stopped.
    fn start_follow(&mut self, c: Client, id: String, cursor: Option<String>, generation: u64) {
        self.stop_follow();
        self.follow = Some(tokio::spawn(follow(
            c,
            id,
            cursor,
            generation,
            self.tx.clone(),
        )));
    }

    /// Reads task id for the page of generation, its answer boxed.
    fn load_task(&mut self, c: Client, id: String, generation: u64) {
        self.answer(async move {
            let r = ops::task(&c, &id).await;
            Msg::Task(
                generation,
                r.map(|t| t.map(|(t, more)| (Box::new(t), more))),
            )
        });
    }

    /// Opens url in the browser off the event loop, answering how the
    /// opener did.
    fn open_url(&self, url: String) {
        let opener = self.opener;
        self.answer(async move {
            let r = browser::open(opener, &url).await;
            Msg::Opened(url, r)
        });
    }

    /// Puts text on the terminal's clipboard, answering only a failure.
    /// The terminal is ours: nothing else writes to it meanwhile.
    fn copy(&mut self, text: &str) {
        if let Err(e) = desktop::copy(&mut io::stdout(), text) {
            let e = e.to_string();
            self.answer(async move { Msg::CopyFailed(e) });
        }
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

/// Sends command on task id under key.
async fn send_command(c: Client, id: String, key: String, command: Command) -> Msg {
    let r = commands::send(&c, &id, &key, &command).await;
    Msg::CommandSent(key, r)
}

/// Task id's settings, answering request.
async fn load_settings(c: Client, id: String, request: u64) -> Msg {
    let r = settings::settings(&c, &id).await;
    Msg::Settings(request, r.map(|s| s.map(Box::new)))
}

/// Sends edit on task, answering request.
async fn edit_task(c: Client, task: Target, edit: TaskEdit, request: u64) -> Msg {
    let r = settings::edit(&c, &task.id, &edit).await;
    Msg::TaskEdited(request, task, edit, r)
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
