//! Runs the app in the terminal: draws it, feeds it keys, answers and
//! the refresh clock, and carries out its effects.

use std::io;
use std::time::Duration;

use crossterm::event::{Event, EventStream, KeyEventKind};
use futures_util::StreamExt;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use crate::alert::Alerter;
use crate::api::{Client, ops};
use crate::app::{App, Chat, Effect, Msg};
use crate::settings::Settings;
use crate::stream;
use crate::ui;

/// How often the inbox and the board are read again while shown, and
/// the notifications on every screen: they have no stream (the web
/// app's 30 s).
pub const REFRESH_INTERVAL: Duration = Duration::from_secs(30);
/// The answers and stream events waiting for the app at most: a stream
/// waits while the app catches up.
pub const MSG_QUEUE: usize = 1024;
/// The stream events waiting for the forwarder at most.
const UPDATE_QUEUE: usize = 256;

/// Runs the client until the user quits, as settings say.
pub async fn run(client: Client, settings: &Settings) -> io::Result<()> {
    let alerter = Alerter::new(settings.notifications.alert, Box::new(io::stdout()));
    let mut terminal = ratatui::init();
    let result = event_loop(&mut terminal, client, alerter).await;
    ratatui::restore();
    result
}

async fn event_loop(
    terminal: &mut ratatui::DefaultTerminal,
    client: Client,
    alerter: Alerter,
) -> io::Result<()> {
    let (tx, mut rx) = mpsc::channel(MSG_QUEUE);
    let host = client.server().host().to_string();
    let mut exec = Executor::new(client, tx, alerter);
    let (mut app, fx) = App::new(host, ops::new_key);
    exec.run(fx);
    let color = ui::color_enabled(std::env::var_os("NO_COLOR").as_deref());
    let mut keys = EventStream::new();
    let mut refresh = refresh_clock();
    while !app.quit {
        terminal.draw(|f| ui::draw(f, &app, color))?;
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

/// Carries out effects, each in a task of its own that answers a Msg.
pub struct Executor {
    client: Client,
    tx: mpsc::Sender<Msg>,
    /// The stream followed, aborted when another is followed.
    follow: Option<JoinHandle<()>>,
    alerter: Alerter,
}

impl Executor {
    pub fn new(client: Client, tx: mpsc::Sender<Msg>, alerter: Alerter) -> Self {
        Self {
            client,
            tx,
            follow: None,
            alerter,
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
            Effect::LoadProjects => {
                self.answer(async move { Msg::Projects(ops::projects(&c).await) });
            }
            Effect::LoadChatProjects => {
                self.answer(async move { Msg::ChatProjects(ops::chat_projects(&c).await) });
            }
            Effect::OpenChat(chat, n) => {
                self.answer(async move { Msg::ChatOpened(n, open_chat(&c, &chat).await) });
            }
            Effect::LoadTask { id, generation } => {
                self.answer(async move { Msg::Task(generation, ops::task(&c, &id).await) });
            }
            Effect::Send {
                generation,
                id,
                key,
                mode,
                text,
            } => self.answer(async move {
                Msg::Sent(
                    generation,
                    ops::send_message(&c, &id, &key, &mode, &text).await,
                )
            }),
            Effect::LoadNotifications(n) => {
                self.answer(async move { Msg::Notifications(n, ops::notifications(&c).await) });
            }
            Effect::MarkRead { up_to, task } => self.answer(async move {
                let r = ops::mark_notifications_read(&c, &up_to, task.as_deref()).await;
                Msg::Marked(task, r)
            }),
            Effect::Alert(text) => self.alerter.alert(&text),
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
        }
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

/// The chat's task id.
async fn open_chat(c: &Client, chat: &Chat) -> Result<String, crate::api::ApiError> {
    match chat {
        Chat::Global => ops::global_chat(c).await.map(|g| g.id),
        Chat::Project(p) => ops::open_project_chat(c, p).await.map(|p| p.id),
    }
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
