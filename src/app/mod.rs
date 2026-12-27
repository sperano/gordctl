//! The client's state and how it changes: every key and every answer is
//! a message to `App`, which answers the effects to run (reads, the
//! stream, sends). No I/O happens here, so all of it is tested directly.

pub mod board;
pub mod buildoutput;
pub mod builds;
pub mod commands;
mod compose;
pub mod details;
pub mod dialog;
pub mod edits;
pub mod filter;
pub mod graph;
pub mod input;
pub mod keymap;
pub mod keys;
pub mod links;
pub mod newtask;
pub mod notice;
pub mod notifications;
pub mod ops;
pub mod outbox;
pub mod output;
pub mod picker;
pub mod proposals;
pub mod rows;
pub mod runpane;
pub mod runs;
pub mod search;
pub mod settings;
pub mod thread;

use std::collections::HashMap;
use std::time::Duration;

use crate::api::ApiError;
use crate::api::commands::Command;
use crate::api::infra::OutputRead;
use crate::api::infra::model::{AccountLimit, CancelBuildReceipt, GitHubRateLimit, Pods};
use crate::api::model::{
    Board, CommandOutcome, CommandReceipt, CommandTask, Inbox, Notifications, ProjectEntry,
    ProjectMark, RunEventPage, Task, TaskRuns, TaskSummary,
};
use crate::api::newtask::{CreateReceipt, NewTaskProject, QuickAdd};
use crate::api::settings::{EditedTask, Settings, TaskEdit};
use crate::config::WebUrl;
use crate::stream::builds::BuildsUpdate;
use crate::stream::{Event, Update};
pub use board::BoardView;

/// The kind of the transcript entry of a run's start or end.
pub const RUN_EVENT_ENTRY: &str = "run_event";
pub use dialog::{Confirm, Confirmed, Help, Modal};
use filter::ListFilter;
use notice::{Level, Notice, Notices};
use notifications::NotificationsView;
use ops::Ops;
use outbox::Sent;
use rows::Rows;
use search::SearchView;
use thread::{Compose, TaskView};

/// The notice on a task page whose task has a draft kept.
pub const DRAFT_KEPT: &str = "a draft is kept: a opens it";

/// The screens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Inbox,
    Board,
    Chats,
    Notifications,
    Task,
    Search,
    Builds,
    Pods,
    Limits,
}

/// The chats screen: the global chat, then each project with an ask Session.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Chats {
    pub projects: Vec<String>,
    /// 0 is the global chat, i+1 the project projects[i].
    pub selected: usize,
}

/// A chat to open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Chat {
    Global,
    Project(String),
}

/// An answer or a tick.
#[derive(Debug)]
pub enum Msg {
    /// The answer to the inbox read of that number.
    Inbox(u64, Result<Inbox, ApiError>),
    /// The answer to the board read of that number.
    Board(u64, Result<Board, ApiError>),
    /// The answer to the projects read of that number.
    Projects(u64, Result<Vec<ProjectEntry>, ApiError>),
    /// The answer to a mark set on a project.
    Marked(ProjectMark, Result<ProjectEntry, ApiError>),
    /// The board's project written for the next run, or why it was not.
    ProjectSaved(Result<(), String>),
    ChatProjects(Result<Vec<String>, ApiError>),
    /// A chat's task id, to open, for the chat request of that number.
    ChatOpened(u64, Result<String, ApiError>),
    /// The task read for the page of that generation, boxed: it is far
    /// larger than the other answers.
    Task(u64, Result<Option<(Box<Task>, bool)>, ApiError>),
    Stream(u64, Update),
    Sent(u64, Result<CommandReceipt, ApiError>),
    /// The answer to the notifications read of that number.
    Notifications(u64, Result<Notifications, ApiError>),
    /// The answer to a read mark of task's notifications (None: all),
    /// how many it marked.
    NotificationsMarked(Option<String>, Result<i64, ApiError>),
    /// The runs of page generation's task, read again, for the read
    /// request of that number.
    Runs(u64, u64, Result<Option<TaskRuns>, ApiError>),
    /// A page of stream uid's output, for page generation's read request.
    RunEvents {
        generation: u64,
        uid: String,
        request: u64,
        result: Result<RunEventPage, ApiError>,
    },
    /// The answer to the command menu's read of that number.
    CommandTask(u64, Result<Option<CommandTask>, ApiError>),
    /// The answer to the command sent under that key.
    CommandSent(String, Result<CommandReceipt, ApiError>),
    /// What became of the command sent under that key.
    Outcome(String, Result<CommandOutcome, ApiError>),
    /// The answer to the settings menu's read of that number, boxed: it
    /// is far larger than the other answers.
    Settings(u64, Result<Option<Box<Settings>>, ApiError>),
    /// The answer to the edit of that number written on the task.
    TaskEdited(u64, outbox::Target, TaskEdit, Result<EditedTask, ApiError>),
    /// The refresh clock: the inbox and the board have no stream.
    Refresh,
    /// The text the external editor left for page g's reply box, or why
    /// it failed.
    Edited(u64, Result<String, String>),
    /// The timer of the notice of that id fired.
    NoticeTimer(u64),
    /// The browser opening that URL answered.
    Opened(String, Result<(), String>),
    /// The clipboard write failed.
    CopyFailed(String),
    /// The typing of the search's edit of that number paused.
    SearchTimer(u64),
    /// The tasks found for the search's edit of that number, and whether
    /// Gordon found more.
    Search(u64, Result<(Vec<TaskSummary>, bool), ApiError>),
    /// The pods' status, read once at the start.
    PodsStatus(Result<String, ApiError>),
    /// The answer to the pods read of that number.
    Pods(u64, Result<Pods, ApiError>),
    /// The answer to the limits read of that number: the accounts' and
    /// GitHub's, read apart.
    Limits(
        u64,
        Result<Vec<AccountLimit>, ApiError>,
        Result<Vec<GitHubRateLimit>, ApiError>,
    ),
    /// The poll timer of that number fired.
    PollTimer(u64),
    /// An update of the builds subscription of that number.
    Builds(u64, BuildsUpdate),
    /// The answer to the build output read of that number.
    BuildOutput(u64, Result<Option<OutputRead>, ApiError>),
    /// The answer to the build cancel sent under that key.
    CancelBuildSent(String, Result<CancelBuildReceipt, ApiError>),
    /// What became of the build cancel sent under that key.
    CancelBuildOutcome(String, Result<CommandOutcome, ApiError>),
    /// The answer to the new task form's read of that number.
    NewTaskOptions(u64, Result<Vec<NewTaskProject>, ApiError>),
    /// The typing of the quick-add line's edit of that number paused.
    QuickAddTimer(u64),
    /// Gordon's reading of the quick-add line of that edit.
    QuickAdd(u64, Result<QuickAdd, ApiError>),
    /// The answer to the task saved under that key.
    CreateSent(String, Result<CreateReceipt, ApiError>),
    /// What became of the task saved under that key.
    CreateOutcome(String, Result<CommandOutcome, ApiError>),
    /// The id of the task created under that key, found by its title.
    CreatedFound(String, Result<Option<String>, ApiError>),
    /// An answer of the edit menu's work.
    Edits(edits::EditsMsg),
    /// An answer about an agent's subtasks.
    Subtasks(proposals::SubtasksMsg),
}

/// Work for the runtime.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Read the inbox, answering with the read's number.
    LoadInbox(u64),
    /// Read a project's board (None: every project's), answering with the
    /// read's number.
    LoadBoard(Option<String>, u64),
    /// Read the projects with their marks, answering with the read's
    /// number.
    LoadProjects(u64),
    /// Set a project's mark to on.
    MarkProject {
        project: String,
        mark: ProjectMark,
        on: bool,
    },
    /// Remember the board's project (None: every project) for the next run.
    SaveProject(Option<String>),
    LoadChatProjects,
    /// Open a chat, answering with the request's number.
    OpenChat(Chat, u64),
    LoadTask {
        id: String,
        generation: u64,
    },
    /// Follow task id's stream after cursor, ending any stream followed.
    Follow {
        id: String,
        cursor: Option<String>,
        generation: u64,
    },
    /// End the stream followed.
    StopFollow,
    /// Read task id's runs again, for page generation, answering with
    /// the request's number.
    LoadRuns {
        id: String,
        generation: u64,
        request: u64,
    },
    /// Read run stream uid's events after position after, answering
    /// with the request's number.
    LoadRunEvents {
        generation: u64,
        uid: String,
        after: u64,
        request: u64,
    },
    Send {
        generation: u64,
        id: String,
        key: String,
        mode: String,
        text: String,
    },
    /// Open page g's reply box text in `$VISUAL` or `$EDITOR`, answering
    /// `Msg::Edited`. The event loop runs it, as it holds the terminal.
    Edit {
        generation: u64,
        text: String,
    },
    /// Read the notifications, answering with the read's number.
    LoadNotifications(u64),
    /// Mark read the notifications up to that id, only task's when given.
    MarkRead {
        up_to: String,
        task: Option<String>,
    },
    /// Alert the terminal of a new notification, as the config file says.
    Alert(String),
    /// Open an `http` or `https` URL in the browser, answering
    /// `Msg::Opened`.
    OpenUrl(String),
    /// Read what the command menu needs of task id, answering with the
    /// request's number.
    LoadCommandTask {
        id: String,
        request: u64,
    },
    /// Send command on task id under key.
    Command {
        id: String,
        key: String,
        command: Command,
    },
    /// Read what the settings menu needs of task id, answering with the
    /// request's number.
    LoadSettings {
        id: String,
        request: u64,
    },
    /// Write edit on task, answering `Msg::TaskEdited` with the
    /// request's number.
    EditTask {
        task: outbox::Target,
        edit: TaskEdit,
        request: u64,
    },
    /// Read what became of the command sent on task id under key, once
    /// after has passed.
    PollOutcome {
        id: String,
        key: String,
        after: Duration,
    },
    /// Answer `Msg::NoticeTimer(id)` once after has passed.
    NoticeTimer {
        id: u64,
        after: Duration,
    },
    /// Put the text on the terminal's clipboard.
    Copy(String),
    /// Answer `Msg::SearchTimer(edit)` once after has passed.
    SearchTimer {
        edit: u64,
        after: Duration,
    },
    /// Search every project for query, answering with edit.
    Search {
        query: String,
        edit: u64,
    },
    /// Read the pods' status, which hides the pods screen when OFF.
    LoadPodsStatus,
    /// Read the pods, answering with the read's number.
    LoadPods(u64),
    /// Read the accounts' and GitHub's limits, answering with the read's
    /// number.
    LoadLimits(u64),
    /// Answer `Msg::PollTimer(poll)` once after has passed.
    PollTimer {
        poll: u64,
        after: Duration,
    },
    /// Follow the builds subscription, tagging its updates with that
    /// number, ending any followed before.
    FollowBuilds(u64),
    /// End the builds subscription.
    StopBuilds,
    /// Read build Task name's output after held (a Task UID and the
    /// position of its last event held), answering with read.
    LoadBuildOutput {
        name: String,
        held: Option<(String, String)>,
        read: u64,
    },
    /// Send the cancel of build id under key.
    CancelBuild {
        id: String,
        key: String,
    },
    /// Read what became of the build cancel sent under key, once after
    /// has passed.
    PollCancelBuild {
        key: String,
        after: Duration,
    },
    /// An effect of task creation.
    NewTask(newtask::NewTaskEffect),
    /// An effect of the edit menu.
    Edits(edits::EditsEffect),
    /// A read of an agent's subtasks.
    Subtasks(proposals::SubtasksEffect),
}

/// The client's state.
#[derive(Debug)]
pub struct App {
    pub host: String,
    pub screen: Screen,
    /// The screen the task page goes back to.
    pub back: Screen,
    pub inbox: Rows,
    pub inbox_filter: ListFilter,
    pub board: BoardView,
    pub chats: Chats,
    pub notifications: NotificationsView,
    pub task: Option<TaskView>,
    /// The tasks visited before the one shown, oldest first: Esc goes
    /// back through them, then to the back screen.
    pub visited: Vec<String>,
    /// The web app's URL, for the task pages opened and copied.
    pub web: Option<WebUrl>,
    pub search: SearchView,
    /// The builds, pods and limits screens.
    pub ops: Ops,
    /// The time zone times are shown in (the runtime sets the system's).
    pub zone: jiff::tz::TimeZone,
    /// The status line's notices: info, success and error text.
    pub notices: Notices,
    /// The dialog over the screen, which takes the keys.
    pub modal: Option<Modal>,
    /// The help overlay, over the screen and any dialog.
    pub help: Option<Help>,
    pub quit: bool,
    generation: u64,
    /// The number of the last inbox, board or chat request: only the
    /// answer to the newest of each is applied, a slower older one is
    /// dropped.
    requests: u64,
    inbox_read: u64,
    board_read: u64,
    notifications_read: u64,
    /// The number of the newest projects read, also moved on by each mark
    /// sent: a read sent before a mark answers with the marks it had.
    project_list_read: u64,
    /// The chat request the chats screen waits for, None once it is left.
    chat_open: Option<u64>,
    /// The reply boxes closed unsent, by Gordon task id, while the app
    /// runs: opening a task's box again brings its draft back.
    drafts: HashMap<String, Compose>,
    /// The command menu's (or a row's proposal) read the screen waits
    /// for, None once it is left.
    menu_read: Option<u64>,
    /// The newest edit whose answer a task's page shows, by Gordon task
    /// id: an older edit of that task answering later does not take its
    /// place.
    edit_shown: HashMap<String, u64>,
    /// The commands sent and not decided yet.
    pub outbox: Vec<Sent>,
    /// The new task form or quick-add line, over the screen.
    pub new_task: Option<newtask::NewTask>,
    /// The form's read of the options it waits for.
    new_task_read: Option<u64>,
    /// The description editor, over the task page.
    pub description: Option<Box<edits::DescriptionEditor>>,
    new_key: fn() -> String,
}

impl App {
    /// The app on the inbox, and the reads it starts with. new_key makes
    /// the reply box's idempotency keys.
    pub fn new(host: String, new_key: fn() -> String) -> (Self, Vec<Effect>) {
        let mut app = Self {
            host,
            screen: Screen::Inbox,
            back: Screen::Inbox,
            inbox: Rows::default(),
            inbox_filter: ListFilter::default(),
            board: BoardView::default(),
            chats: Chats::default(),
            notifications: NotificationsView::default(),
            task: None,
            visited: Vec::new(),
            web: None,
            search: SearchView::default(),
            ops: Ops::default(),
            zone: jiff::tz::TimeZone::UTC,
            notices: Notices::default(),
            modal: None,
            help: None,
            quit: false,
            generation: 0,
            requests: 0,
            inbox_read: 0,
            board_read: 0,
            notifications_read: 0,
            project_list_read: 0,
            chat_open: None,
            drafts: HashMap::new(),
            menu_read: None,
            edit_shown: HashMap::new(),
            outbox: Vec::new(),
            new_task: None,
            new_task_read: None,
            description: None,
            new_key,
        };
        let fx = vec![
            app.load_inbox(),
            Effect::LoadPodsStatus,
            app.load_notifications(),
        ];
        (app, fx)
    }

    pub(crate) fn next_request(&mut self) -> u64 {
        self.requests += 1;
        self.requests
    }

    /// The inbox read, the newest from now on.
    fn load_inbox(&mut self) -> Effect {
        self.inbox_read = self.next_request();
        Effect::LoadInbox(self.inbox_read)
    }

    /// The read of the board shown, the newest from now on.
    pub(crate) fn load_board(&mut self) -> Effect {
        self.board_read = self.next_request();
        Effect::LoadBoard(self.board.project.clone(), self.board_read)
    }

    /// The projects read, the newest from now on.
    fn load_projects(&mut self) -> Effect {
        self.project_list_read += 1;
        Effect::LoadProjects(self.project_list_read)
    }

    /// Drops the answer of every projects read sent so far: a mark is on
    /// its way, which they do not carry.
    pub(crate) fn supersede_projects_reads(&mut self) {
        self.project_list_read += 1;
    }

    /// The request opening chat, the one the chats screen now waits for.
    pub(crate) fn open_chat(&mut self, chat: Chat) -> Effect {
        let n = self.next_request();
        self.chat_open = Some(n);
        Effect::OpenChat(chat, n)
    }

    /// Applies an answer.
    pub fn update(&mut self, msg: Msg) -> Vec<Effect> {
        let mut fx = self.apply(msg);
        fx.extend(self.run_reads());
        fx.extend(self.notice_timers());
        fx
    }

    /// The notice shown on the status line.
    pub fn notice(&self) -> Option<&Notice> {
        self.notices.current()
    }

    /// Tells text at level on the status line.
    pub(crate) fn tell(&mut self, level: Level, text: impl Into<String>) {
        self.notices.tell(level, text.into());
    }

    /// The timers the notices told since the last call need.
    pub(crate) fn notice_timers(&mut self) -> Vec<Effect> {
        self.notices
            .take_timers()
            .into_iter()
            .map(|(id, after)| Effect::NoticeTimer { id, after })
            .collect()
    }

    /// Whether the reply box of the task page shown takes the keys.
    pub fn composing(&self) -> bool {
        self.screen == Screen::Task && self.task.as_ref().is_some_and(|t| t.compose.is_some())
    }

    fn apply(&mut self, msg: Msg) -> Vec<Effect> {
        match msg {
            Msg::Inbox(n, r) if n == self.inbox_read => {
                if let Some(i) = self.ok(r) {
                    self.inbox_filter
                        .load(rows::inbox_rows(&i), &mut self.inbox);
                }
                vec![]
            }
            Msg::Board(n, r) if n == self.board_read => {
                if let Some(b) = self.ok(r) {
                    self.board
                        .filter
                        .load(rows::board_rows(&b), &mut self.board.rows);
                }
                vec![]
            }
            // Superseded by a newer read, which answers in its turn.
            Msg::Inbox(..) | Msg::Board(..) => vec![],
            Msg::Projects(n, r) => {
                if n == self.project_list_read {
                    self.projects_read(r);
                }
                vec![]
            }
            Msg::Marked(mark, r) => self.marked(mark, r),
            Msg::ProjectSaved(r) => self.project_saved(r),
            Msg::ChatProjects(r) => self.chat_projects_read(r),
            Msg::ChatOpened(n, r) => self.chat_opened(n, r),
            Msg::Task(g, r) => self.task_read(g, r),
            Msg::Stream(g, u) => self.stream_update(g, u),
            Msg::Sent(g, r) => {
                self.sent(g, &r);
                vec![]
            }
            Msg::Notifications(n, r) => self.notifications_answered(n, r),
            Msg::NotificationsMarked(task, r) => self.notifications_marked(task.as_deref(), r),
            Msg::Runs(g, request, r) => self.runs_read(g, request, r),
            Msg::RunEvents {
                generation,
                uid,
                request,
                result,
            } => {
                self.run_events_read(generation, &uid, request, result);
                vec![]
            }
            Msg::CommandTask(n, r) => self.command_task_read(n, r),
            Msg::CommandSent(key, r) => self.command_sent(&key, r),
            Msg::Outcome(key, r) => self.outcome_read(&key, r),
            Msg::Settings(n, r) => self.settings_read(n, r.map(|s| s.map(|b| *b))),
            Msg::TaskEdited(n, task, edit, r) => {
                self.task_edited(n, &task, &edit, r);
                vec![]
            }
            Msg::Refresh => self.refresh(),
            Msg::Edited(g, r) => {
                self.editor_answered(g, r);
                vec![]
            }
            Msg::NoticeTimer(id) => {
                self.notices.timer(id);
                vec![]
            }
            Msg::Opened(url, r) => {
                self.opened(&url, r);
                vec![]
            }
            Msg::CopyFailed(e) => {
                self.tell(Level::Error, format!("cannot copy the link: {e}"));
                vec![]
            }
            Msg::SearchTimer(edit) => self.search_timer(edit),
            Msg::Search(edit, r) => self.found(edit, r),
            Msg::PodsStatus(r) => {
                self.pods_status_read(r);
                vec![]
            }
            Msg::Pods(n, r) => self.pods_read(n, r),
            Msg::Limits(n, accounts, github) => self.limits_read(n, accounts, github),
            Msg::PollTimer(p) => self.poll_fired(p),
            Msg::Builds(g, u) => self.builds_update(g, u),
            Msg::BuildOutput(n, r) => self.output_answer(n, r),
            Msg::CancelBuildSent(key, r) => self.cancel_sent(&key, r),
            Msg::CancelBuildOutcome(key, r) => self.cancel_outcome(&key, r),
            Msg::NewTaskOptions(n, r) => self.new_task_options(n, r),
            Msg::QuickAddTimer(edit) => self.quick_add_timer(edit),
            Msg::QuickAdd(edit, r) => {
                self.quick_add_read(edit, r);
                vec![]
            }
            Msg::CreateSent(key, r) => self.create_sent(&key, r),
            Msg::CreateOutcome(key, r) => self.create_outcome_read(&key, r),
            Msg::CreatedFound(key, r) => self.created_found(&key, r),
            Msg::Edits(m) => self.edits_update(m),
            Msg::Subtasks(m) => self.subtasks_answered(m),
        }
    }

    /// Tells when the project shown could not be remembered.
    fn project_saved(&mut self, r: Result<(), String>) -> Vec<Effect> {
        if let Err(e) = r {
            self.tell(Level::Error, format!("cannot remember the project: {e}"));
        }
        vec![]
    }

    /// Lists the chats' projects read, the selection kept within them.
    fn chat_projects_read(&mut self, r: Result<Vec<String>, ApiError>) -> Vec<Effect> {
        if let Some(p) = self.ok(r) {
            self.chats.projects = p;
            self.chats.selected = self.chats.selected.min(self.chats.projects.len());
        }
        vec![]
    }

    /// Opens the chat of request n's answer, unless the chats screen no
    /// longer waits for it (left, or a newer chat asked for).
    fn chat_opened(&mut self, n: u64, r: Result<String, ApiError>) -> Vec<Effect> {
        if self.chat_open != Some(n) {
            return vec![];
        }
        self.chat_open = None;
        self.ok(r).map_or(vec![], |id| self.open_task(id))
    }

    /// r's value, or None with its error told.
    fn ok<T>(&mut self, r: Result<T, ApiError>) -> Option<T> {
        r.map_err(|e| self.tell(Level::Error, e.to_string())).ok()
    }

    /// Goes to screen, with the reads it needs.
    pub fn show(&mut self, screen: Screen) -> Vec<Effect> {
        let mut fx = Vec::new();
        if self.screen == Screen::Task && screen != Screen::Task {
            self.stash_draft();
            self.task = None;
            self.visited.clear();
            fx.push(Effect::StopFollow);
        }
        if self.screen == Screen::Builds && screen != Screen::Builds {
            fx.push(self.stop_builds());
        }
        if screen != Screen::Chats {
            self.chat_open = None;
        }
        self.menu_read = None;
        self.screen = screen;
        fx.extend(self.reads(screen));
        fx
    }

    /// The reads screen shows.
    pub(crate) fn reads(&mut self, screen: Screen) -> Vec<Effect> {
        match screen {
            Screen::Inbox => vec![self.load_inbox()],
            Screen::Board => vec![self.load_projects(), self.load_board()],
            Screen::Chats => vec![Effect::LoadChatProjects],
            Screen::Notifications => vec![self.load_notifications()],
            Screen::Task => {
                let Some(t) = self.task.as_ref() else {
                    return vec![];
                };
                let page = Effect::LoadTask {
                    id: t.id.clone(),
                    generation: t.generation,
                };
                let mut fx = vec![page];
                fx.extend(self.load_graph());
                fx
            }
            Screen::Search => self.search_read(),
            Screen::Builds => {
                let mut fx = vec![self.follow_builds()];
                fx.extend(self.output_read());
                fx
            }
            Screen::Pods => vec![self.load_pods()],
            Screen::Limits => vec![self.load_limits()],
        }
    }

    /// The reads of the refresh clock: the list shown, and the
    /// notifications on every screen (the tab bar counts them).
    fn refresh(&mut self) -> Vec<Effect> {
        let mut fx = match self.screen {
            Screen::Inbox | Screen::Board => self.reads(self.screen),
            // The operations screens poll on their own clock.
            Screen::Chats
            | Screen::Notifications
            | Screen::Task
            | Screen::Search
            | Screen::Builds
            | Screen::Pods
            | Screen::Limits => vec![],
        };
        fx.push(self.load_notifications());
        fx
    }

    /// Opens task id's page from a screen, which is where Esc goes back
    /// to.
    pub fn open_task(&mut self, id: String) -> Vec<Effect> {
        if self.screen != Screen::Task {
            self.back = self.screen;
            self.visited.clear();
        }
        self.open_page(id)
    }

    /// Shows task id's page, read afresh, in place of the page shown.
    pub(crate) fn open_page(&mut self, id: String) -> Vec<Effect> {
        self.stash_draft();
        self.generation += 1;
        self.menu_read = None;
        self.task = Some(TaskView::new(id.clone(), self.generation));
        self.screen = Screen::Task;
        let mut fx = vec![
            Effect::StopFollow,
            Effect::LoadTask {
                id,
                generation: self.generation,
            },
        ];
        fx.extend(self.mark_open_task());
        fx
    }

    /// The open page of generation g.
    fn page(&mut self, g: u64) -> Option<&mut TaskView> {
        self.task.as_mut().filter(|t| t.generation == g)
    }

    fn task_read(&mut self, g: u64, r: Result<Option<(Box<Task>, bool)>, ApiError>) -> Vec<Effect> {
        let r = match r {
            Ok(r) => r,
            Err(e) => {
                if self.page(g).is_some() {
                    self.tell(Level::Error, e.to_string());
                }
                return vec![];
            }
        };
        let kept = r
            .as_ref()
            .is_some_and(|(task, _)| self.drafts.contains_key(&task.id));
        let Some(page) = self.page(g) else {
            return vec![];
        };
        let Some((task, truncated)) = r else {
            page.gone = true;
            page.task = None;
            page.compose = None;
            let text = format!("no task {}", page.id);
            self.tell(Level::Error, text);
            return vec![];
        };
        let id = task.id.clone();
        page.loaded(*task, truncated);
        page.follow_started();
        let follow = Effect::Follow {
            id,
            cursor: page.cursor(),
            generation: g,
        };
        if kept && page.compose.is_none() {
            self.tell(Level::Info, DRAFT_KEPT);
        }
        vec![follow]
    }

    /// A stream update for page g; a run event entry reads the runs
    /// again (their states and ends changed).
    fn stream_update(&mut self, g: u64, u: Update) -> Vec<Effect> {
        match u {
            Update::Event(Event::Entry(e)) if e.kind == RUN_EVENT_ENTRY => {
                return self.run_event_entry(g, e);
            }
            Update::Event(e) => {
                if let Some(page) = self.page(g) {
                    page.apply(e);
                }
            }
            Update::Status(s) => {
                if let Some(page) = self.page(g) {
                    page.stream = Some(s);
                }
            }
        }
        vec![]
    }

    /// The answer to a send on page g. A reload that found no task may
    /// have closed the box while the send was in flight: its answer is
    /// still told, without the retry hint, since no box is left to retry.
    fn sent(&mut self, g: u64, r: &Result<CommandReceipt, ApiError>) {
        let new_key = self.new_key;
        let Some(page) = self.page(g) else { return };
        let Some(c) = page.compose.as_mut() else {
            let (level, text) = sent_status(r, false);
            self.tell(level, text);
            return;
        };
        c.sending = false;
        match r {
            Err(e) if e.is_transient() => {}
            Err(_) => c.refused(new_key),
            // An open box holds its task's draft: none is kept beside it.
            Ok(_) => page.compose = None,
        }
        let (level, text) = sent_status(r, true);
        self.tell(level, text);
    }
}

/// The notice telling a send's answer; can_retry says whether a box is
/// left for Enter to resend.
fn sent_status(r: &Result<CommandReceipt, ApiError>, can_retry: bool) -> (Level, String) {
    let text = match r {
        Err(e) if e.is_transient() && can_retry => format!("not sent ({e}): Enter retries"),
        Err(e) if e.is_transient() => format!("not sent ({e})"),
        Err(e) => format!("refused: {e}"),
        Ok(receipt) => {
            let verb = if receipt.duplicate {
                "already sent"
            } else {
                "sent"
            };
            return (Level::Success, format!("{} {verb}", receipt.command));
        }
    };
    (Level::Error, text)
}

#[cfg(test)]
#[path = "mod_test.rs"]
mod tests;
