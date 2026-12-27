//! The new task form: a project (the board's by default), a title, a
//! description and the fields `newTaskOptions` offers, each at the
//! project's default until chosen. Tab moves between the fields, the
//! arrows (or Space) change a choice. The rules are the web app's
//! (`settle`, `draftProblem` in Gordon's web/src/lib/newtask.ts).

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::api::newtask::{
    Choice, Fields, MAX_DESCRIPTION_BYTES, MAX_TITLE_BYTES, NewTask, NewTaskProject,
};

use super::super::input::TextInput;
use super::super::keymap::Action;
use super::Done;

/// The mode whose task names an ops target.
const OPS: &str = "OPS";

/// A field of the form, in the order drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Project,
    Title,
    Description,
    Mode,
    OpsTarget,
    Agent,
    Effort,
    Cores,
    Memory,
    Account,
    Local,
    ManualSteps,
    AutoMerge,
}

/// Every field, in the order drawn; `Form::fields` shows the ops target
/// only for an OPS task, and the efforts, cores, memory and accounts only
/// when there are some to choose.
const ORDER: [Field; 13] = [
    Field::Project,
    Field::Title,
    Field::Description,
    Field::Mode,
    Field::OpsTarget,
    Field::Agent,
    Field::Effort,
    Field::Cores,
    Field::Memory,
    Field::Account,
    Field::Local,
    Field::ManualSteps,
    Field::AutoMerge,
];

impl Field {
    /// What the form calls it.
    pub fn label(self) -> &'static str {
        match self {
            Self::Project => "Project",
            Self::Title => "Title",
            Self::Description => "Description",
            Self::Mode => "Mode",
            Self::OpsTarget => "Ops target",
            Self::Agent => "Agent",
            Self::Effort => "Effort",
            Self::Cores => "Cores",
            Self::Memory => "Memory",
            Self::Account => "Account",
            Self::Local => "Local",
            Self::ManualSteps => "Manual steps",
            Self::AutoMerge => "Auto merge",
        }
    }

    /// Whether it is typed rather than chosen.
    pub fn is_text(self) -> bool {
        matches!(self, Self::Title | Self::Description)
    }
}

/// The form's state. A choice left "" takes the project's default.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)] // the schema's flags, as it names them
pub struct Form {
    /// Never empty: the form opens only with a project to choose.
    pub options: Vec<NewTaskProject>,
    /// The project chosen, by index in options.
    pub project: usize,
    pub title: TextInput,
    pub description: TextInput,
    pub mode: String,
    pub ops_target: String,
    pub agent: String,
    pub effort: String,
    pub cores: String,
    pub memory: String,
    pub account: String,
    pub local: bool,
    pub manual_steps: bool,
    pub auto_merge: bool,
    pub focus: Field,
}

impl Form {
    /// The form at project's defaults (the first project's when project
    /// is none of options), the title focused; None without options.
    pub fn new(options: Vec<NewTaskProject>, project: Option<&str>) -> Option<Self> {
        let at = project
            .and_then(|p| options.iter().position(|o| o.project == p))
            .unwrap_or(0);
        let o = options.get(at)?;
        let (mode, auto_merge) = (o.default_mode.clone(), o.default_auto_merge);
        let mut f = Self {
            options,
            project: at,
            title: TextInput::default(),
            description: TextInput::default(),
            mode,
            ops_target: String::new(),
            agent: String::new(),
            effort: String::new(),
            cores: String::new(),
            memory: String::new(),
            account: String::new(),
            local: false,
            manual_steps: false,
            auto_merge,
            focus: Field::Title,
        };
        f.settle();
        Some(f)
    }

    /// The options of the project chosen.
    pub fn project_options(&self) -> &NewTaskProject {
        &self.options[self.project]
    }

    /// The fields shown: an ops target for an OPS task, and the efforts,
    /// cores, memory and accounts only when there are some to choose.
    pub fn fields(&self) -> Vec<Field> {
        let o = self.project_options();
        ORDER
            .into_iter()
            .filter(|f| match f {
                Field::OpsTarget => self.mode == OPS,
                Field::Effort => !self.efforts().is_empty(),
                Field::Cores => !o.cores.is_empty(),
                Field::Memory => !o.memory.is_empty(),
                Field::Account => !self.accounts().is_empty(),
                _ => true,
            })
            .collect()
    }

    /// The agent the task takes: the one chosen, else the project's
    /// default.
    fn agent_name(&self) -> Option<&str> {
        match self.agent.as_str() {
            "" => self.project_options().default_agent.as_deref(),
            a => Some(a),
        }
    }

    fn agent_options(&self) -> Option<&crate::api::newtask::NewTaskAgent> {
        let name = self.agent_name()?;
        self.project_options()
            .agents
            .iter()
            .find(|a| a.name == name)
    }

    /// The efforts the task's agent takes.
    pub fn efforts(&self) -> &[String] {
        self.agent_options().map_or(&[], |a| &a.efforts)
    }

    /// The accounts the task's agent's runner lists.
    pub fn accounts(&self) -> &[Choice] {
        self.agent_options().map_or(&[], |a| &a.accounts)
    }

    /// The values field may take, "" (the default) first where it has
    /// one; empty for a typed or a yes/no field.
    pub fn choices(&self, field: Field) -> Vec<String> {
        let o = self.project_options();
        let with_default = |names: Vec<String>| {
            let mut out = vec![String::new()];
            out.extend(names);
            out
        };
        let names = |c: &[Choice]| c.iter().map(|c| c.name.clone()).collect::<Vec<_>>();
        match field {
            Field::Project => self.options.iter().map(|o| o.project.clone()).collect(),
            Field::Mode => o.modes.clone(),
            Field::OpsTarget => o.ops_targets.clone(),
            Field::Agent => with_default(o.agents.iter().map(|a| a.name.clone()).collect()),
            Field::Effort => with_default(self.efforts().to_vec()),
            Field::Cores => with_default(names(&o.cores)),
            Field::Memory => with_default(names(&o.memory)),
            Field::Account => with_default(names(self.accounts())),
            _ => vec![],
        }
    }

    /// The value of a choice field ("" for its default), or of a yes/no
    /// one as "yes" or "no"; a typed field's text.
    pub fn value(&self, field: Field) -> &str {
        let yes_no = |b: bool| if b { "yes" } else { "no" };
        match field {
            Field::Project => &self.project_options().project,
            Field::Title => self.title.text(),
            Field::Description => self.description.text(),
            Field::Mode => &self.mode,
            Field::OpsTarget => &self.ops_target,
            Field::Agent => &self.agent,
            Field::Effort => &self.effort,
            Field::Cores => &self.cores,
            Field::Memory => &self.memory,
            Field::Account => &self.account,
            Field::Local => yes_no(self.local),
            Field::ManualSteps => yes_no(self.manual_steps),
            Field::AutoMerge => yes_no(self.auto_merge),
        }
    }

    /// What the form shows for a choice field: its value, or what its
    /// default is ("default (claude-opus)").
    pub fn shown(&self, field: Field) -> String {
        let o = self.project_options();
        let default_of = |c: &[Choice]| {
            c.iter()
                .find(|c| c.default)
                .map_or("default".to_owned(), |c| format!("default ({})", c.name))
        };
        let v = self.value(field);
        if !v.is_empty() {
            return match field {
                Field::Mode | Field::OpsTarget => v.to_ascii_lowercase(),
                _ => v.to_owned(),
            };
        }
        match field {
            Field::Agent => o
                .default_agent
                .as_ref()
                .map_or("none: pick one".into(), |a| format!("default ({a})")),
            Field::Effort => match (&o.default_effort, self.agent.is_empty()) {
                (Some(e), true) => format!("default ({e})"),
                _ => "the agent's own".into(),
            },
            Field::Cores => default_of(&o.cores),
            Field::Memory => default_of(&o.memory),
            Field::Account => default_of(self.accounts()),
            Field::OpsTarget => "none".into(),
            _ => String::new(),
        }
    }

    /// Changes the focused choice by step (a yes/no field flips).
    pub fn cycle(&mut self, step: isize) {
        let field = self.focus;
        match field {
            Field::Local => self.local = !self.local,
            Field::ManualSteps => self.manual_steps = !self.manual_steps,
            Field::AutoMerge => self.auto_merge = !self.auto_merge,
            _ => {
                let choices = self.choices(field);
                if choices.is_empty() {
                    return;
                }
                let at = choices.iter().position(|c| c == self.value(field));
                let next = stepped(at.unwrap_or(0), step, choices.len());
                self.set(field, choices[next].clone(), next);
            }
        }
    }

    /// Sets a choice field to value (index at in its choices).
    fn set(&mut self, field: Field, value: String, at: usize) {
        match field {
            Field::Project => {
                if at != self.project {
                    self.project = at;
                    self.settle();
                    self.auto_merge = self.project_options().default_auto_merge;
                }
                return;
            }
            Field::Mode => self.mode = value,
            Field::OpsTarget => self.ops_target = value,
            Field::Agent => self.agent = value,
            Field::Effort => self.effort = value,
            Field::Cores => self.cores = value,
            Field::Memory => self.memory = value,
            Field::Account => self.account = value,
            _ => return,
        }
        self.settle();
    }

    /// Puts back to their defaults the choices the project or the agent
    /// no longer offers; an OPS task takes the project's first target
    /// when its own is none of them.
    fn settle(&mut self) {
        let o = self.project_options().clone();
        if !o.agents.iter().any(|a| a.name == self.agent) {
            self.agent.clear();
        }
        if !o.modes.contains(&self.mode) {
            self.mode.clone_from(&o.default_mode);
        }
        if self.mode != OPS {
            self.ops_target.clear();
        } else if !o.ops_targets.contains(&self.ops_target) {
            self.ops_target = o.ops_targets.first().cloned().unwrap_or_default();
        }
        let keep = |v: &mut String, names: &[String]| {
            if !names.contains(v) {
                v.clear();
            }
        };
        let names = |c: &[Choice]| c.iter().map(|c| c.name.clone()).collect::<Vec<_>>();
        let (efforts, accounts) = (self.efforts().to_vec(), names(self.accounts()));
        keep(&mut self.effort, &efforts);
        keep(&mut self.cores, &names(&o.cores));
        keep(&mut self.memory, &names(&o.memory));
        keep(&mut self.account, &accounts);
    }

    /// Moves the focus by step among the fields shown, round.
    fn step_focus(&mut self, step: isize) {
        let fields = self.fields();
        let at = fields.iter().position(|f| *f == self.focus).unwrap_or(0);
        self.focus = fields[stepped(at, step, fields.len())];
    }

    /// Whether anything was typed: Esc asks before discarding it.
    pub fn has_text(&self) -> bool {
        !self.title.text().trim().is_empty() || !self.description.text().trim().is_empty()
    }

    /// The focused text input, if a typed field has the focus.
    pub fn focused_input(&mut self) -> Option<&mut TextInput> {
        match self.focus {
            Field::Title => Some(&mut self.title),
            Field::Description => Some(&mut self.description),
            _ => None,
        }
    }

    /// Why the task cannot be saved yet; None when it can.
    pub fn problem(&self) -> Option<String> {
        let o = self.project_options();
        let title = self.title.text().trim();
        if title.is_empty() {
            return Some("Give the task a title.".into());
        }
        if title.len() > MAX_TITLE_BYTES {
            return Some(format!("The title is longer than {MAX_TITLE_BYTES} bytes."));
        }
        if self.description.text().len() > MAX_DESCRIPTION_BYTES {
            return Some(format!(
                "The description is longer than {MAX_DESCRIPTION_BYTES} bytes."
            ));
        }
        if self.agent_name().is_none() {
            return Some(format!("{} has no default agent: pick one.", o.project));
        }
        if self.mode == OPS && self.ops_target.is_empty() {
            return Some("Pick an ops target.".into());
        }
        None
    }

    /// The task to create, send its first message once created; the
    /// problem when it cannot be saved. The mode and auto merge are always
    /// sent; an empty choice (agent, ops target, effort, cores, memory,
    /// account) is left out, so the worker takes the project's own.
    pub fn request(&self, send: bool) -> Result<NewTask, String> {
        if let Some(p) = self.problem() {
            return Err(p);
        }
        let given = |v: &str| (!v.is_empty()).then(|| v.to_owned());
        Ok(NewTask {
            project: self.project_options().project.clone(),
            title: self.title.text().trim().to_owned(),
            description: self.description.text().to_owned(),
            fields: Fields {
                agent: given(&self.agent),
                mode: Some(self.mode.clone()),
                ops_target: given(&self.ops_target),
                effort: given(&self.effort),
                cores: given(&self.cores),
                memory: given(&self.memory),
                account: given(&self.account),
                local: self.local,
                manual_steps: self.manual_steps,
                auto_merge: self.auto_merge,
                relations: vec![],
                send,
            },
        })
    }

    /// A key on the form: the actions of the form's key map, else an edit
    /// of the focused text (a title takes no new line).
    pub fn key(&mut self, action: Option<Action>, k: KeyEvent) -> Done {
        let shift = k.modifiers.contains(KeyModifiers::SHIFT);
        match action {
            Some(Action::Save) if !(shift && self.focus == Field::Description) => {
                return Done::Save { send: false };
            }
            Some(Action::SaveSend) => return Done::Save { send: true },
            Some(Action::Close) => return Done::Close,
            Some(Action::NextField) => self.step_focus(1),
            Some(Action::PrevField) => self.step_focus(-1),
            _ if self.focus == Field::Title && new_line(&k) => {}
            _ if self.focus.is_text() => {
                if let Some(input) = self.focused_input() {
                    input.key(k);
                }
            }
            Some(Action::NextChoice) => self.cycle(1),
            Some(Action::PrevChoice) => self.cycle(-1),
            _ => {}
        }
        Done::Nothing
    }
}

/// Whether k types a new line (Shift, Alt or Ctrl with Enter, Ctrl+J).
pub(super) fn new_line(k: &KeyEvent) -> bool {
    match k.code {
        KeyCode::Enter => !k.modifiers.is_empty(),
        KeyCode::Char('j') => k.modifiers.contains(KeyModifiers::CONTROL),
        _ => false,
    }
}

/// at moved by step among len places, round.
fn stepped(at: usize, step: isize, len: usize) -> usize {
    let len = len.cast_signed();
    (at.cast_signed() + step).rem_euclid(len).cast_unsigned()
}

#[cfg(test)]
#[path = "form_test.rs"]
mod tests;
