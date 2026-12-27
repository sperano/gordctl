//! The dialogs over a screen (the confirm dialog, the picker) and the
//! help overlay: their state and their keys.

use std::cell::Cell;

use crossterm::event::{KeyCode, KeyEvent};

use super::edits::{Finder, KINDS};
use super::keymap::Action;
use super::keys::types_text;
use super::outbox::Target;
use super::picker::{Pick, Picker};
use super::proposals::{Batch, Decision};
use super::settings::Prompt;
use super::{App, Effect};
use crate::api::commands::Command;
use crate::api::model::ProjectMark;

/// A dialog over the screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Modal {
    Confirm(Confirm),
    Picker(Picker),
    /// The snooze's date prompt.
    Prompt(Prompt),
    /// The task a new relation goes to.
    Finder(Finder),
}

/// What a confirmed dialog does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Confirmed {
    /// Sends the command on the task.
    Command(Target, Command),
    /// Sends the cancel of the build of that id.
    CancelBuild(String),
    /// Drops the new task form or quick-add line, and what it holds.
    Discard,
    /// Saves the new task in its project although an earlier attempt may
    /// be stored in another; send as the save asked.
    CreateElsewhere { send: bool },
    /// Closes the description editor, its changes dropped.
    DiscardDescription,
    /// Writes the description editor's text over Gordon's changed one.
    OverwriteDescription,
    /// Sends the decision on each batch of proposals, on its parent.
    Decide(Decision, Vec<Batch>),
}

/// A question before an action: it names the action and the task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Confirm {
    /// The action, as a question's verb phrase ("Cancel the task's run").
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

    /// Asks before action on the task named task.
    pub(crate) fn confirm_on(&mut self, action: &str, task: String, then: Confirmed) {
        self.modal = Some(Modal::Confirm(Confirm {
            action: action.to_owned(),
            task,
            then,
        }));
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
                Some(Action::Favorite) => return self.mark_highlighted(ProjectMark::Favorite),
                Some(Action::Archive) => return self.mark_highlighted(ProjectMark::Archived),
                None => {
                    if let KeyCode::Char(c) = k.code
                        && types_text(k.modifiers)
                    {
                        p.push(c);
                    }
                }
                _ => {}
            },
            Some(Modal::Prompt(p)) => match action {
                Some(Action::Choose) => return self.prompt_entered(),
                Some(Action::Close) => self.modal = None,
                _ => {
                    if p.input.key(k) {
                        p.error = None;
                    }
                }
            },
            Some(Modal::Finder(_)) => return self.finder_key(action, k),
            None => {}
        }
        vec![]
    }

    fn confirmed(&mut self, then: Confirmed) -> Vec<Effect> {
        match then {
            Confirmed::Command(task, command) => self.send_command(task, command),
            Confirmed::Discard => {
                self.new_task = None;
                vec![]
            }
            Confirmed::CancelBuild(id) => self.send_cancel(id),
            Confirmed::CreateElsewhere { send } => self.save_new_task(send, true),
            Confirmed::DiscardDescription => {
                self.description = None;
                vec![]
            }
            Confirmed::OverwriteDescription => self.save_description(),
            Confirmed::Decide(decision, batches) => self.send_decision(decision, batches),
        }
    }

    /// Closes the picker with its choice, unless it has none.
    fn choose(&mut self) -> Vec<Effect> {
        let Some(Modal::Picker(p)) = &self.modal else {
            return vec![];
        };
        let chosen = p.chosen();
        if let Pick::Tags { task } = &p.pick
            && (p.toggled || !chosen.is_empty())
        {
            let (task, items) = (task.clone(), p.items.clone());
            self.modal = None;
            return self.tags_chosen(task, &items, &chosen);
        }
        if let Pick::Proposals(candidates) = &p.pick {
            let candidates = candidates.clone();
            self.modal = None;
            self.proposals_chosen(candidates, &chosen);
            return vec![];
        }
        let Some(&first) = chosen.first() else {
            return vec![];
        };
        let item = p.items[first].clone();
        let pick = p.pick.clone();
        self.modal = None;
        match pick {
            Pick::Project => self.show_project((first > 0).then_some(item)),
            Pick::Run(uids) => self.choose_run(uids.get(first).cloned().flatten()),
            Pick::Link(urls) => self.open_link(&urls[first]),
            Pick::Command {
                task,
                mut commands,
                agents,
                projects,
            } => {
                let command = commands.swap_remove(first);
                self.command_chosen(task, command, agents, projects)
            }
            Pick::Move { task } => self.ask_or_send(task, Command::Move(item)),
            Pick::Agent { task } => {
                let agent = (first > 0).then_some(item);
                self.ask_or_send(task, Command::Start { agent })
            }
            Pick::Settings {
                task,
                settings,
                read,
            } => self.setting_chosen(task, settings[first], &read),
            Pick::Choice { task, mut choices } => {
                let choice = choices.swap_remove(first);
                self.setting_choice(task, choice)
            }
            Pick::Kind { task, relations } => self.kind_chosen(task, KINDS[first], *relations),
            Pick::Unrelate { task, mut commands } => {
                self.send_command(task, commands.swap_remove(first))
            }
            Pick::Decision(batches) => {
                self.decision_chosen(batches, first);
                vec![]
            }
            // Taken above: they read every item chosen.
            Pick::Tags { .. } | Pick::Proposals(_) => vec![],
        }
    }
}

#[cfg(test)]
#[path = "dialog_test.rs"]
mod tests;
