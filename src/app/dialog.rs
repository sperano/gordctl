//! The dialogs over a screen (the confirm dialog, the picker) and the
//! help overlay: their state and their keys.

use std::cell::Cell;

use crossterm::event::{KeyCode, KeyEvent};

use super::keymap::Action;
use super::keys::types_text;
use super::outbox::Target;
use super::picker::{Pick, Picker};
use super::{App, Effect};
use crate::api::commands::Command;

/// A dialog over the screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Modal {
    Confirm(Confirm),
    Picker(Picker),
}

/// What a confirmed dialog does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Confirmed {
    /// Closes the reply box of the task page of that generation, its
    /// text dropped.
    DiscardReply(u64),
    /// Sends the command on the task.
    Command(Target, Command),
    /// Sends the cancel of the build of that id.
    CancelBuild(String),
}

/// A question before an action: it names the action and the task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Confirm {
    /// The action, as a question's verb phrase ("Discard the reply").
    pub action: String,
    /// The task it acts on ("#151 Rust TUI").
    pub task: String,
    pub then: Confirmed,
}

/// The help overlay: lines scrolled, and the most it scrolls as last
/// drawn (written by the view).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Help {
    pub scroll: usize,
    pub max: Cell<usize>,
}

impl App {
    /// Opens the help of the screen shown.
    pub(crate) fn open_help(&mut self) {
        self.help = Some(Help::default());
    }

    /// A key on the help overlay.
    pub(crate) fn help_key(&mut self, action: Option<Action>) {
        let Some(h) = self.help.as_mut() else { return };
        match action {
            Some(Action::Down) => h.scroll = (h.scroll + 1).min(h.max.get()),
            Some(Action::Up) => h.scroll = h.scroll.saturating_sub(1),
            Some(Action::Close) => self.help = None,
            _ => {}
        }
    }

    /// Asks before action on the task the page shows.
    pub(crate) fn confirm(&mut self, action: &str, then: Confirmed) {
        let task = self.task.as_ref().map_or_else(String::new, |t| {
            let id = t.gordon_id().unwrap_or(&t.id);
            match t.header() {
                Some((title, ..)) => format!("#{id} {title}"),
                None => format!("#{id}"),
            }
        });
        self.confirm_on(action, task, then);
    }

    /// Asks before action on the task named task.
    pub(crate) fn confirm_on(&mut self, action: &str, task: String, then: Confirmed) {
        self.modal = Some(Modal::Confirm(Confirm {
            action: action.to_owned(),
            task,
            then,
        }));
    }

    /// Closes a dialog asking to discard page g's reply: its box is gone.
    pub(crate) fn drop_discard(&mut self, g: u64) {
        if let Some(Modal::Confirm(c)) = &self.modal
            && c.then == Confirmed::DiscardReply(g)
        {
            self.modal = None;
        }
    }

    /// A key on the dialog shown.
    pub(crate) fn modal_key(&mut self, action: Option<Action>, k: KeyEvent) -> Vec<Effect> {
        match self.modal.as_mut() {
            Some(Modal::Confirm(c)) => {
                let then = c.then.clone();
                match action {
                    Some(Action::Yes) => {
                        self.modal = None;
                        return self.confirmed(then);
                    }
                    Some(Action::No) => self.modal = None,
                    _ => {}
                }
            }
            Some(Modal::Picker(p)) => match action {
                Some(Action::Down) => p.step(1),
                Some(Action::Up) => p.step(-1),
                Some(Action::Delete) => p.pop(),
                Some(Action::Toggle) => p.toggle(),
                Some(Action::Close) => self.modal = None,
                Some(Action::Choose) => return self.choose(),
                None => {
                    if let KeyCode::Char(c) = k.code
                        && types_text(k.modifiers)
                    {
                        p.push(c);
                    }
                }
                _ => {}
            },
            None => {}
        }
        vec![]
    }

    fn confirmed(&mut self, then: Confirmed) -> Vec<Effect> {
        match then {
            Confirmed::DiscardReply(g) => {
                if let Some(t) = self.task.as_mut().filter(|t| t.generation == g) {
                    t.compose = None;
                }
                vec![]
            }
            Confirmed::Command(task, command) => self.send_command(task, command),
            Confirmed::CancelBuild(id) => self.send_cancel(id),
        }
    }

    /// Opens the picker of the board's project, on the project shown.
    pub(crate) fn pick_project(&mut self) {
        let b = &self.board;
        let mut items = vec!["every project".to_string()];
        items.extend(b.projects.iter().cloned());
        let at = b
            .project
            .as_ref()
            .and_then(|p| b.projects.iter().position(|x| x == p))
            .map_or(0, |i| i + 1);
        let p = Picker::new("Board project".into(), items, false, at, Pick::Project);
        self.modal = Some(Modal::Picker(p));
    }

    /// Closes the picker with its choice, unless it has none.
    fn choose(&mut self) -> Vec<Effect> {
        let Some(Modal::Picker(p)) = &self.modal else {
            return vec![];
        };
        let chosen = p.chosen();
        let Some(&first) = chosen.first() else {
            return vec![];
        };
        let item = p.items[first].clone();
        let pick = p.pick.clone();
        self.modal = None;
        match pick {
            Pick::Project => self.show_project((first > 0).then_some(item)),
            Pick::Command {
                task,
                mut commands,
                agents,
            } => {
                let command = commands.swap_remove(first);
                self.command_chosen(task, command, agents)
            }
            Pick::Agent { task } => {
                let agent = (first > 0).then_some(item);
                self.ask_or_send(task, Command::Start { agent })
            }
        }
    }
}

#[cfg(test)]
#[path = "dialog_test.rs"]
mod tests;
