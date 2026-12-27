//! The task page's settings menu (`s`): a fresh read of the task says
//! which settings it takes and what each may become; only the choices
//! Gordon gives for the task are offered, and a setting with none is
//! left out. Agent, mode, account and resources are queued commands,
//! followed through `commandOutcome` as the command menu's are; priority,
//! tags and snooze are written at once and answer the task, which the
//! page then shows. The description and the relations are edited from
//! here too (`edits`).

mod choose;
mod prompt;
#[cfg(test)]
mod testing;

use crate::api::ApiError;
use crate::api::settings::{Settings, SettingsTask};

pub use choose::Choice;
pub use prompt::{DATE_HINT, Prompt};

use super::commands::{OPEN, live};
use super::edits::{converts, relation_count};
use super::notice::Level;
use super::outbox::Target;
use super::picker::{Pick, Picker};
use super::{App, Effect, Modal, Screen};

/// What a missing value is shown as.
pub const UNSET: &str = "none";
/// The mode a task leaves ops for, and the ops mode.
pub const MODE_DO: &str = "DO";
pub const MODE_OPS: &str = "OPS";
/// The mode setMode refuses a task of.
const MODE_ASK: &str = "ASK";

/// A setting the menu lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    Agent,
    Mode,
    Account,
    Resources,
    Priority,
    Tags,
    Snooze,
    Unsnooze,
    Description,
    AddRelation,
    RemoveRelation,
}

impl Setting {
    /// What the menu lists.
    pub fn label(self) -> &'static str {
        match self {
            Self::Agent => "Agent",
            Self::Mode => "Mode",
            Self::Account => "Account",
            Self::Resources => "Cores and memory",
            Self::Priority => "Priority",
            Self::Tags => "Tags",
            Self::Snooze => "Snooze",
            Self::Unsnooze => "End the snooze",
            Self::Description => "Description",
            Self::AddRelation => "Add a relation",
            Self::RemoveRelation => "Remove a relation",
        }
    }
}

/// Whether t is snoozed, timed or until unblocked.
pub fn snoozed(t: &SettingsTask) -> bool {
    t.snoozed_until.is_some() || t.snoozed_until_unblocked
}

/// The settings s's task takes now, in the menu's order. An archived
/// task takes none but the end of its snooze, a deleted one that and its
/// description; a closed one (done, won't do) only its priority, its
/// tags, the end of its snooze and its description; a live agent run
/// keeps its agent and mode, which Gordon refuses to change under it.
/// Relations are added and removed on an open task.
pub fn offered(s: &Settings) -> Vec<Setting> {
    let t = &s.task;
    let writable = !t.archived && !t.deleted;
    let open = writable && OPEN.contains(&t.status.as_str());
    let idle = open && !live(&t.runs);
    let mut out = Vec::new();
    if idle && !t.agents.is_empty() {
        out.push(Setting::Agent);
    }
    if idle && t.mode != MODE_ASK && !t.ops_targets.is_empty() {
        out.push(Setting::Mode);
    }
    if open && !t.account_choices.is_empty() {
        out.push(Setting::Account);
    }
    if open && !(t.core_choices.is_empty() && t.memory_choices.is_empty()) {
        out.push(Setting::Resources);
    }
    if writable {
        out.push(Setting::Priority);
    }
    if writable && !(s.tags.is_empty() && t.tags.is_empty()) {
        out.push(Setting::Tags);
    }
    if open {
        out.push(Setting::Snooze);
    }
    if snoozed(t) {
        out.push(Setting::Unsnooze);
    }
    if !t.archived {
        out.push(Setting::Description);
    }
    if open {
        out.push(Setting::AddRelation);
        if relation_count(&t.relations) > 0 {
            out.push(Setting::RemoveRelation);
        }
    }
    out
}

/// What the menu shows after setting: its value now.
pub fn note(t: &SettingsTask, setting: Setting) -> String {
    let or_unset = |v: Option<&str>| v.unwrap_or(UNSET).to_owned();
    match setting {
        Setting::Agent => or_unset(t.agent.as_deref()),
        Setting::Mode => mode_label(&t.mode, t.ops_target.as_deref()),
        Setting::Account => t.account.clone().unwrap_or_else(|| choose::DEFAULT.into()),
        Setting::Resources => format!(
            "cores {} · memory {}",
            t.cores.as_deref().unwrap_or(choose::DEFAULT),
            t.memory.as_deref().unwrap_or(choose::DEFAULT)
        ),
        Setting::Priority => or_unset(t.priority.as_deref()).to_ascii_lowercase(),
        Setting::Tags if t.tags.is_empty() => UNSET.into(),
        Setting::Tags => t
            .tags
            .iter()
            .map(|g| g.name.as_str())
            .collect::<Vec<_>>()
            .join(", "),
        Setting::Snooze | Setting::Unsnooze => snooze_note(t),
        Setting::Description => description_note(t),
        Setting::AddRelation => String::new(),
        Setting::RemoveRelation => relation_count(&t.relations).to_string(),
    }
}

/// "do", "ops · cluster".
pub fn mode_label(mode: &str, target: Option<&str>) -> String {
    match target {
        Some(target) => format!("{mode} · {target}").to_ascii_lowercase(),
        None => mode.to_ascii_lowercase(),
    }
}

/// The description in words: none, imported HTML (which the editor
/// opens as Markdown), or nothing to say.
fn description_note(t: &SettingsTask) -> String {
    let d = t.description();
    if d.description.as_deref().is_none_or(|d| d.trim().is_empty()) {
        UNSET.into()
    } else if converts(&d) {
        "imported HTML, opened as Markdown".into()
    } else {
        String::new()
    }
}

/// The task's snooze in words, empty without one.
fn snooze_note(t: &SettingsTask) -> String {
    let until = t.snoozed_until.as_deref().map(crate::text::short_time);
    match (until, t.snoozed_until_unblocked) {
        (Some(u), true) => format!("until {u} or unblocked"),
        (Some(u), false) => format!("until {u}"),
        (None, true) => "until unblocked".into(),
        (None, false) => String::new(),
    }
}

impl App {
    /// Opens the settings menu of the task shown: its settings are read
    /// first, so the menu offers what Gordon takes now.
    pub(crate) fn open_settings(&mut self) -> Vec<Effect> {
        if self.screen != Screen::Task {
            return vec![];
        }
        let Some(id) = self
            .task
            .as_ref()
            .map(|t| t.gordon_id().unwrap_or(&t.id).to_owned())
        else {
            return vec![];
        };
        let request = self.next_request();
        self.menu_read = Some(request);
        vec![Effect::LoadSettings { id, request }]
    }

    /// The answer to the settings read n: the menu, unless the page was
    /// left or another dialog opened since.
    pub(crate) fn settings_read(
        &mut self,
        n: u64,
        r: Result<Option<Settings>, ApiError>,
    ) -> Vec<Effect> {
        if self.menu_read != Some(n) {
            return vec![];
        }
        self.menu_read = None;
        let Some(read) = self.ok(r) else {
            return vec![];
        };
        let Some(s) = read else {
            self.tell(Level::Error, "no such task");
            return vec![];
        };
        if self.modal.is_some() {
            return vec![];
        }
        let task = Target {
            id: s.task.id.clone(),
            label: format!("#{} {}", s.task.id, s.task.title),
        };
        let settings = offered(&s);
        if settings.is_empty() {
            self.tell(Level::Info, format!("no setting fits {} now", task.label));
            return vec![];
        }
        let items = settings.iter().map(|g| g.label().to_owned()).collect();
        let notes = settings.iter().map(|&g| note(&s.task, g)).collect();
        let title = format!("Settings · {}", task.label);
        let pick = Pick::Settings {
            task,
            settings,
            read: Box::new(s),
        };
        let p = Picker::new(title, items, false, 0, pick).with_notes(notes);
        self.modal = Some(Modal::Picker(p));
        vec![]
    }
}

#[cfg(test)]
#[path = "mod_test.rs"]
mod tests;
