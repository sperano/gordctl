//! What each setting may become: its picker of the choices Gordon gave,
//! and the answers of the settings written at once.

use crate::api::ApiError;
use crate::api::commands::Command;
use crate::api::settings::{self, EditedTask, Settings, Snooze, TaskEdit};

use super::{MODE_DO, MODE_OPS, Setting, mode_label};
use crate::app::notice::Level;
use crate::app::outbox::Target;
use crate::app::picker::{Pick, Picker};
use crate::app::{App, Effect, Modal};

/// The item of a choice that names none: the default is taken.
pub const DEFAULT: &str = "default";
/// The note of the choice Gordon takes without one.
const DEFAULT_NOTE: &str = "the default";
/// The note of the value the task has now.
const CURRENT_NOTE: &str = "now";
/// The priorities, lowest first (`TaskPriority`).
pub const PRIORITIES: [&str; 4] = ["LOW", "NORMAL", "HIGH", "URGENT"];
/// The snoozes offered by days.
pub const SNOOZE_DAYS: [u32; 5] = [1, 3, 7, 14, 30];
/// The tag picker's first item: setTags with none.
pub const NO_TAGS: &str = "no tags";
/// The snooze picker's item opening the date prompt.
pub const SNOOZE_DATE: &str = "until a date…";
/// What an item of a setting's picker does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    /// Queues the command.
    Send(Command),
    /// Writes the edit at once.
    Edit(TaskEdit),
    /// The cores chosen: the memory picker follows.
    Memory {
        cores: String,
        choices: Vec<settings::Choice>,
        current: Option<String>,
    },
    /// Opens the snooze's date prompt.
    AskDate,
}

/// One item of a setting's picker: its text, its note and what it does.
type Item = (String, String, Choice);

/// The picker of items, the one at highlighted.
fn picker(title: String, task: Target, items: Vec<Item>, at: usize) -> Picker {
    let mut texts = Vec::new();
    let mut notes = Vec::new();
    let mut choices = Vec::new();
    for (text, note, choice) in items {
        texts.push(text);
        notes.push(note);
        choices.push(choice);
    }
    Picker::new(title, texts, false, at, Pick::Choice { task, choices }).with_notes(notes)
}

/// The note of an item: now when it is the current value, the default
/// when it is Gordon's.
fn note_of(current: bool, default: bool) -> String {
    let notes: Vec<&str> = [(current, CURRENT_NOTE), (default, DEFAULT_NOTE)]
        .into_iter()
        .filter_map(|(on, n)| on.then_some(n))
        .collect();
    notes.join(", ")
}

/// The items of a choice among choices, "default" (none) first: what
/// each sends is made by then from the name ("" for none). The index
/// of the current one comes along.
fn named_items(
    choices: &[settings::Choice],
    current: Option<&str>,
    then: impl Fn(String) -> Choice,
) -> (Vec<Item>, usize) {
    let mut items = vec![(
        DEFAULT.to_owned(),
        note_of(current.is_none(), false),
        then(String::new()),
    )];
    items.extend(choices.iter().map(|c| {
        let now = current == Some(c.name.as_str());
        (
            c.name.clone(),
            note_of(now, c.default),
            then(c.name.clone()),
        )
    }));
    let at = current
        .and_then(|n| choices.iter().position(|c| c.name == n))
        .map_or(0, |i| i + 1);
    (items, at)
}

/// The agent picker: every agent setAgent takes.
fn agent_items(s: &Settings) -> (Vec<Item>, usize) {
    let t = &s.task;
    let items = t
        .agents
        .iter()
        .map(|a| {
            let now = t.agent.as_deref() == Some(a);
            (
                a.clone(),
                note_of(now, false),
                Choice::Send(Command::SetAgent(a.clone())),
            )
        })
        .collect();
    let at = t
        .agent
        .as_ref()
        .and_then(|a| t.agents.iter().position(|x| x == a));
    (items, at.unwrap_or(0))
}

/// The mode picker: do, then ops with each target the task takes.
fn mode_items(s: &Settings) -> (Vec<Item>, usize) {
    let t = &s.task;
    let targets = std::iter::once(None).chain(t.ops_targets.iter().map(Some));
    let mut at = 0;
    let items = targets
        .enumerate()
        .map(|(i, target)| {
            let mode = if target.is_some() { MODE_OPS } else { MODE_DO };
            let now = t.mode == mode && t.ops_target.as_ref() == target;
            if now {
                at = i;
            }
            let command = Command::SetMode {
                mode: mode.into(),
                ops_target: target.cloned(),
            };
            let label = mode_label(mode, target.map(String::as_str));
            (label, note_of(now, false), Choice::Send(command))
        })
        .collect();
    (items, at)
}

/// The priority picker: none, then each priority.
fn priority_items(s: &Settings) -> (Vec<Item>, usize) {
    let current = s.task.priority.as_deref();
    let all = std::iter::once(None).chain(PRIORITIES.iter().map(|p| Some(*p)));
    let mut at = 0;
    let items = all
        .enumerate()
        .map(|(i, p)| {
            let now = p == current;
            if now {
                at = i;
            }
            let text = p.unwrap_or(super::UNSET).to_ascii_lowercase();
            let edit = TaskEdit::Priority(p.map(str::to_owned));
            (text, note_of(now, false), Choice::Edit(edit))
        })
        .collect();
    (items, at)
}

/// The snooze picker: by days, until unblocked when an open task blocks
/// it, or until a date typed.
fn snooze_items(s: &Settings) -> Vec<Item> {
    let mut items: Vec<Item> = SNOOZE_DAYS
        .iter()
        .map(|&d| {
            let text = if d == 1 {
                "1 day".into()
            } else {
                format!("{d} days")
            };
            (
                text,
                String::new(),
                Choice::Edit(TaskEdit::Snooze(Snooze::Days(d))),
            )
        })
        .collect();
    if s.task.open_blockers > 0 {
        let edit = TaskEdit::Snooze(Snooze::UntilUnblocked);
        let note = format!("{} open", s.task.open_blockers);
        items.push(("until unblocked".into(), note, Choice::Edit(edit)));
    }
    items.push((SNOOZE_DATE.into(), String::new(), Choice::AskDate));
    items
}

/// The memory picker, once cores were chosen.
fn memory_picker(
    task: Target,
    cores: &str,
    choices: &[settings::Choice],
    current: Option<&str>,
) -> Picker {
    let cores = cores.to_owned();
    let (items, at) = named_items(choices, current, |memory| {
        Choice::Send(Command::SetResources {
            cores: cores.clone(),
            memory,
        })
    });
    picker(format!("Memory · {}", task.label), task, items, at)
}

/// The tag picker: no tags, then every tag (the task's first marked).
fn tags_picker(task: Target, s: &Settings) -> Picker {
    let mut names: Vec<String> = s.tags.clone();
    for t in &s.task.tags {
        if !names.contains(&t.name) {
            names.push(t.name.clone());
        }
    }
    let mut items = vec![NO_TAGS.to_owned()];
    items.extend(names.iter().cloned());
    let title = format!("Tags · {}", task.label);
    let mut p = Picker::new(title, items, true, 1, Pick::Tags { task });
    for (i, n) in names.iter().enumerate() {
        if s.task.tags.iter().any(|t| &t.name == n) {
            p.marked.insert(i + 1);
        }
    }
    p
}

/// What the notices call edit.
pub fn edit_name(edit: &TaskEdit) -> &'static str {
    match edit {
        TaskEdit::Priority(_) => "priority",
        TaskEdit::Tags(_) => "tags",
        TaskEdit::Snooze(_) => "snooze",
        TaskEdit::Unsnooze => "end of the snooze",
    }
}

impl App {
    /// setting chosen in task's settings menu, from its read s.
    pub(crate) fn setting_chosen(
        &mut self,
        task: Target,
        setting: Setting,
        s: &Settings,
    ) -> Vec<Effect> {
        let title = format!("{} · {}", setting.label(), task.label);
        let t = &s.task;
        let p = match setting {
            Setting::Agent => {
                let (items, at) = agent_items(s);
                picker(title, task, items, at)
            }
            Setting::Mode => {
                let (items, at) = mode_items(s);
                picker(title, task, items, at)
            }
            Setting::Account => {
                let (items, at) = named_items(&t.account_choices, t.account.as_deref(), |a| {
                    Choice::Send(Command::SetAccount(a))
                });
                picker(title, task, items, at)
            }
            Setting::Resources if t.core_choices.is_empty() => {
                let cores = t.cores.clone().unwrap_or_default();
                memory_picker(task, &cores, &t.memory_choices, t.memory.as_deref())
            }
            Setting::Resources => {
                let (items, at) = named_items(&t.core_choices, t.cores.as_deref(), |cores| {
                    Choice::Memory {
                        cores,
                        choices: t.memory_choices.clone(),
                        current: t.memory.clone(),
                    }
                });
                picker(format!("Cores · {}", task.label), task, items, at)
            }
            Setting::Priority => {
                let (items, at) = priority_items(s);
                picker(title, task, items, at)
            }
            Setting::Tags => tags_picker(task, s),
            Setting::Snooze => picker(title, task, snooze_items(s), 0),
            Setting::Unsnooze => return self.edit_task(task, TaskEdit::Unsnooze),
            Setting::Description => {
                self.open_description(task, t.description());
                return vec![];
            }
            Setting::AddRelation => {
                self.pick_kind(task, t.relations.clone());
                return vec![];
            }
            Setting::RemoveRelation => {
                self.pick_unrelated(task, &t.relations);
                return vec![];
            }
        };
        self.modal = Some(Modal::Picker(p));
        vec![]
    }

    /// choice made in a setting's picker of task.
    pub(crate) fn setting_choice(&mut self, task: Target, choice: Choice) -> Vec<Effect> {
        match choice {
            Choice::Send(command) => self.send_command(task, command),
            Choice::Edit(edit) => self.edit_task(task, edit),
            Choice::Memory {
                cores,
                choices,
                current,
            } if choices.is_empty() => {
                let memory = current.unwrap_or_default();
                self.send_command(task, Command::SetResources { cores, memory })
            }
            Choice::Memory {
                cores,
                choices,
                current,
            } => {
                let p = memory_picker(task, &cores, &choices, current.as_deref());
                self.modal = Some(Modal::Picker(p));
                vec![]
            }
            Choice::AskDate => {
                self.open_prompt(task);
                vec![]
            }
        }
    }

    /// The tags chosen (by item) in task's tag picker: item 0 is none,
    /// which clears them whatever else is marked.
    pub(crate) fn tags_chosen(
        &mut self,
        task: Target,
        items: &[String],
        chosen: &[usize],
    ) -> Vec<Effect> {
        let names: Vec<String> = if chosen.contains(&0) {
            Vec::new()
        } else {
            chosen.iter().map(|&i| items[i].clone()).collect()
        };
        self.edit_task(task, TaskEdit::Tags(names))
    }

    /// Writes edit on task.
    pub(crate) fn edit_task(&mut self, task: Target, edit: TaskEdit) -> Vec<Effect> {
        self.tell(Level::Info, format!("sending {}…", edit_name(&edit)));
        let request = self.next_request();
        vec![Effect::EditTask {
            task,
            edit,
            request,
        }]
    }

    /// The answer to edit n on task: the page shows the task it returns,
    /// unless it already shows a newer edit's answer.
    pub(crate) fn task_edited(
        &mut self,
        n: u64,
        task: &Target,
        edit: &TaskEdit,
        r: Result<EditedTask, ApiError>,
    ) {
        let what = format!("{} on {}", edit_name(edit), task.label);
        let edited = match r {
            Ok(t) => t,
            Err(e) if e.is_transient() => {
                let text = format!("{what}: no answer from Gordon ({e}): choose it again");
                self.tell(Level::Error, text);
                return;
            }
            Err(e) => {
                self.tell(Level::Error, format!("{what} refused: {e}"));
                return;
            }
        };
        if let Some(t) = self
            .task
            .as_mut()
            .and_then(|v| v.task.as_mut())
            .filter(|t| t.id == edited.id && self.edit_shown.get(&t.id).is_none_or(|&s| n > s))
        {
            self.edit_shown.insert(t.id.clone(), n);
            t.priority = edited.priority;
            t.tags = edited.tags;
            t.snoozed_until = edited.snoozed_until;
            t.snoozed_until_unblocked = edited.snoozed_until_unblocked;
        }
        self.tell(Level::Success, format!("{what} done"));
    }
}

#[cfg(test)]
#[path = "choose_test.rs"]
mod tests;
