//! The command menu and the commands sent from it: a fresh read of the
//! task picks what fits, a confirm guards the ones hard to undo, and each
//! sent command is followed through `commandOutcome` until the worker
//! decided it. A receipt only says the command is stored.

use std::time::Duration;

use crate::api::ApiError;
use crate::api::commands::Command;
use crate::api::model::{CommandOutcome, CommandReceipt, CommandTask};

use super::commands::{self, confirm, name};
use super::notice::Level;
use super::picker::{Pick, Picker};
use super::{App, Confirmed, Effect, Modal, Screen};

/// How long after its receipt, then after each WAITING answer or lost
/// read, a command's outcome is read again.
pub const OUTCOME_POLL_INTERVAL: Duration = Duration::from_secs(3);
/// The most outcome reads of one command, ten minutes at the interval:
/// past them the notice says to look at the task.
pub const MAX_OUTCOME_POLLS: u32 = 200;
/// The agent picker's first item: no agent named.
pub const DEFAULT_AGENT: &str = "the project's default agent";

/// The task a command acts on: its Gordon id and how it is named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub id: String,
    /// "#151 Rust TUI".
    pub label: String,
}

impl Target {
    fn of(t: &CommandTask) -> Self {
        Self {
            id: t.id.clone(),
            label: format!("#{} {}", t.id, t.title),
        }
    }
}

/// A command sent and not decided yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sent {
    pub task: Target,
    pub command: Command,
    /// Its idempotency key: a retry after a lost answer sends it again.
    pub key: String,
    pub state: SentState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SentState {
    /// The mutation is under way.
    Sending,
    /// Its answer was lost: choosing the command again resends its key.
    Lost,
    /// Gordon holds it; the outcome was read polls times.
    Stored { polls: u32 },
}

impl App {
    /// Opens the command menu of the task shown or selected: its state is
    /// read first, so the menu offers what fits it now.
    pub(crate) fn open_commands(&mut self) -> Vec<Effect> {
        let id = match self.screen {
            Screen::Task => self
                .task
                .as_ref()
                .map(|t| t.gordon_id().unwrap_or(&t.id).to_owned()),
            Screen::Inbox => self.inbox.task().map(|t| t.id.clone()),
            Screen::Board => self.board.rows.task().map(|t| t.id.clone()),
            Screen::Chats
            | Screen::Notifications
            | Screen::Search
            | Screen::Builds
            | Screen::Pods
            | Screen::Limits => None,
        };
        let Some(id) = id else { return vec![] };
        let request = self.next_request();
        self.menu_read = Some(request);
        vec![Effect::LoadCommandTask { id, request }]
    }

    /// The answer to the menu's read n: the menu of what fits, unless the
    /// screen was left or another dialog opened since.
    pub(crate) fn command_task_read(
        &mut self,
        n: u64,
        r: Result<Option<CommandTask>, ApiError>,
    ) -> Vec<Effect> {
        if self.menu_read != Some(n) {
            return vec![];
        }
        self.menu_read = None;
        let Some(read) = self.ok(r) else {
            return vec![];
        };
        let Some(t) = read else {
            self.tell(Level::Error, "no such task");
            return vec![];
        };
        if self.modal.is_some() {
            return vec![];
        }
        let task = Target::of(&t);
        let offered = commands::offered(&t);
        if offered.is_empty() {
            self.tell(Level::Info, format!("no command fits {} now", task.label));
            return vec![];
        }
        let items = offered.iter().map(|c| commands::label(c).into()).collect();
        let agents = t.agent.is_none().then_some(t.agents);
        let title = format!("Commands · {}", task.label);
        let pick = Pick::Command {
            task,
            commands: offered,
            agents,
            projects: t.move_projects,
        };
        self.modal = Some(Modal::Picker(Picker::new(title, items, false, 0, pick)));
        vec![]
    }

    /// command chosen in task's menu; agents are the agents a start may
    /// assign when the task has none (None: it has one), projects where
    /// a move may take it, chosen next.
    pub(crate) fn command_chosen(
        &mut self,
        task: Target,
        command: Command,
        agents: Option<Vec<String>>,
        projects: Vec<String>,
    ) -> Vec<Effect> {
        if let Command::Move(_) = command {
            let title = format!("Move to · {}", task.label);
            let p = Picker::new(title, projects, false, 0, Pick::Move { task });
            self.modal = Some(Modal::Picker(p));
            return vec![];
        }
        match (&command, agents) {
            (Command::Start { .. }, Some(agents)) if !agents.is_empty() => {
                let mut items = vec![DEFAULT_AGENT.to_string()];
                items.extend(agents);
                let title = format!("Agent · {}", task.label);
                let p = Picker::new(title, items, false, 0, Pick::Agent { task });
                self.modal = Some(Modal::Picker(p));
                vec![]
            }
            _ => self.ask_or_send(task, command),
        }
    }

    /// Asks first for a command hard to undo, else sends it.
    pub(crate) fn ask_or_send(&mut self, task: Target, command: Command) -> Vec<Effect> {
        match confirm(&command) {
            Some(q) => {
                let label = task.label.clone();
                self.confirm_on(q, label, Confirmed::Command(task, command));
                vec![]
            }
            None => self.send_command(task, command),
        }
    }

    /// Sends command on task: a command whose answer was lost goes again
    /// under its key, so it is decided once; one still on its way is not
    /// sent twice.
    pub(crate) fn send_command(&mut self, task: Target, command: Command) -> Vec<Effect> {
        let same = |s: &Sent| s.task.id == task.id && s.command == command;
        let key = match self.outbox.iter_mut().find(|s| same(s)) {
            Some(s) if s.state == SentState::Lost => {
                s.state = SentState::Sending;
                s.key.clone()
            }
            Some(s) => {
                let text = format!(
                    "{} on {} already sent: waiting for Gordon",
                    name(&s.command),
                    s.task.label
                );
                self.tell(Level::Info, text);
                return vec![];
            }
            None => {
                let key = (self.new_key)();
                self.outbox.push(Sent {
                    task: task.clone(),
                    command: command.clone(),
                    key: key.clone(),
                    state: SentState::Sending,
                });
                key
            }
        };
        self.tell(Level::Info, format!("sending {}…", name(&command)));
        vec![Effect::Command {
            id: task.id,
            key,
            command,
        }]
    }

    /// The answer to the send under key: stored, then followed; lost,
    /// kept for a retry under the same key; refused, dropped.
    pub(crate) fn command_sent(
        &mut self,
        key: &str,
        r: Result<CommandReceipt, ApiError>,
    ) -> Vec<Effect> {
        let Some(i) = self.outbox.iter().position(|s| s.key == key) else {
            return vec![];
        };
        let what = describe(&self.outbox[i]);
        match r {
            Ok(receipt) => {
                self.outbox[i].state = SentState::Stored { polls: 0 };
                let verb = if receipt.duplicate {
                    "already stored"
                } else {
                    "stored"
                };
                self.tell(
                    Level::Info,
                    format!("{what} {verb}: waiting for Gordon's decision"),
                );
                vec![self.poll(i)]
            }
            Err(e) if e.is_transient() => {
                self.outbox[i].state = SentState::Lost;
                self.tell(
                    Level::Error,
                    format!(
                        "{what}: no answer from Gordon ({e}), it may or may not have arrived: choose it again to resend under the same key"
                    ),
                );
                vec![]
            }
            Err(e) => {
                self.outbox.remove(i);
                self.tell(Level::Error, format!("{what} refused: {e}"));
                vec![]
            }
        }
    }

    /// The outcome read of the command sent under key: decided, it is
    /// told and dropped; waiting (or the read lost), read again until
    /// `MAX_OUTCOME_POLLS`.
    pub(crate) fn outcome_read(
        &mut self,
        key: &str,
        r: Result<CommandOutcome, ApiError>,
    ) -> Vec<Effect> {
        let Some(i) = self.outbox.iter().position(|s| s.key == key) else {
            return vec![];
        };
        let SentState::Stored { polls } = self.outbox[i].state else {
            return vec![];
        };
        let what = describe(&self.outbox[i]);
        let decided = match r {
            Ok(o) => decision(&o),
            Err(e) if e.is_transient() => None,
            Err(e) => Some((Level::Error, format!("cannot read what became of it: {e}"))),
        };
        if let Some((level, text)) = decided {
            let sent = self.outbox.remove(i);
            self.tell(level, format!("{what} {text}"));
            if level == Level::Success && reshapes_page(&sent.command) {
                return self.reload_page_of(&sent.task.id, &sent.command);
            }
            return self.reload_after(&sent.command);
        }
        let polls = polls + 1;
        if polls >= MAX_OUTCOME_POLLS {
            self.outbox.remove(i);
            let text = format!(
                "{what}: sent, but Gordon has not said what became of it: look at the task"
            );
            self.tell(Level::Error, text);
            return vec![];
        }
        self.outbox[i].state = SentState::Stored { polls };
        vec![self.poll(i)]
    }

    fn poll(&self, i: usize) -> Effect {
        let s = &self.outbox[i];
        Effect::PollOutcome {
            id: s.task.id.clone(),
            key: s.key.clone(),
            after: OUTCOME_POLL_INTERVAL,
        }
    }

    /// The page of task id read again, when it is the one shown; else
    /// as `reload_after` reads after command.
    fn reload_page_of(&mut self, id: &str, command: &Command) -> Vec<Effect> {
        let shown = self.screen == Screen::Task
            && self.task.as_ref().and_then(|t| t.gordon_id()) == Some(id);
        if shown {
            self.reads(Screen::Task)
        } else {
            self.reload_after(command)
        }
    }

    /// The inbox or the board read again once command changed a task;
    /// a task page follows its stream, but a decision on proposals,
    /// which the stream does not carry, reads the page again.
    fn reload_after(&mut self, command: &Command) -> Vec<Effect> {
        let decision = matches!(
            command,
            Command::ApproveSubtasks(_) | Command::RejectSubtasks(_)
        );
        match self.screen {
            Screen::Inbox | Screen::Board => self.reads(self.screen),
            Screen::Task if decision => self.reads(Screen::Task),
            Screen::Chats
            | Screen::Notifications
            | Screen::Task
            | Screen::Search
            | Screen::Builds
            | Screen::Pods
            | Screen::Limits => vec![],
        }
    }
}

/// Whether a command done changes what the task's page shows beyond
/// what its stream follows (its project, relations, deletion): the page
/// is read again.
fn reshapes_page(command: &Command) -> bool {
    matches!(
        command,
        Command::Move(_) | Command::Delete | Command::SetRelation { .. }
    )
}

/// "start on #151 Rust TUI".
fn describe(s: &Sent) -> String {
    format!("{} on {}", name(&s.command), s.task.label)
}

/// A decided outcome's notice; None while it waits (or for a state this
/// client does not know, which a later read may turn into one it does).
fn decision(o: &CommandOutcome) -> Option<(Level, String)> {
    let reason = o.reason.clone().unwrap_or_default();
    match o.state.as_str() {
        "RECORDED" => Some((Level::Success, "done".into())),
        "REFUSED" if o.unchanged => Some((Level::Info, format!("changed nothing: {reason}"))),
        "REFUSED" => Some((Level::Error, format!("refused: {reason}"))),
        "FAILED" => Some((Level::Error, format!("failed: {reason}"))),
        _ => None,
    }
}

#[cfg(test)]
#[path = "outbox_test.rs"]
mod tests;
