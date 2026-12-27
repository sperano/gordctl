//! A task's relations: their kinds as `setRelation` names them, the
//! pickers of a new relation's kind and of the relation to remove, and
//! what the client checks before it sends one (the web app's
//! `relationProblem`): the worker decides again from the fresh task.

use crate::api::commands::Command;
use crate::api::edits::{EditRelations, RelatedTask};
use crate::app::outbox::Target;
use crate::app::picker::{Pick, Picker};
use crate::app::{App, Modal};

/// How a task relates to another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Parent,
    Subtask,
    BlockedBy,
    Blocking,
    Related,
}

/// Every kind, in the pickers' order.
pub const KINDS: [Kind; 5] = [
    Kind::Parent,
    Kind::Subtask,
    Kind::BlockedBy,
    Kind::Blocking,
    Kind::Related,
];

impl Kind {
    /// The kind as `RelationKind` names it.
    pub fn api(self) -> &'static str {
        match self {
            Self::Parent => "PARENT",
            Self::Subtask => "SUBTASK",
            Self::BlockedBy => "BLOCKED_BY",
            Self::Blocking => "BLOCKING",
            Self::Related => "RELATED",
        }
    }

    /// The kind as the pickers list it.
    pub fn label(self) -> &'static str {
        match self {
            Self::Parent => "parent",
            Self::Subtask => "subtask",
            Self::BlockedBy => "blocked by",
            Self::Blocking => "blocking",
            Self::Related => "related",
        }
    }

    /// What the kind makes of the other task.
    pub fn hint(self) -> &'static str {
        match self {
            Self::Parent => "it becomes this task's parent",
            Self::Subtask => "it becomes this task's subtask",
            Self::BlockedBy => "this task waits for it",
            Self::Blocking => "it waits for this task",
            Self::Related => "the two are related, neither waits",
        }
    }

    /// The kind that says the opposite: a task cannot hold both to one
    /// task.
    fn opposite(self) -> Option<Self> {
        match self {
            Self::Parent => Some(Self::Subtask),
            Self::Subtask => Some(Self::Parent),
            Self::BlockedBy => Some(Self::Blocking),
            Self::Blocking => Some(Self::BlockedBy),
            Self::Related => None,
        }
    }

    /// The kind as a sentence's end: "#12 is already …".
    fn describe(self) -> &'static str {
        match self {
            Self::Parent => "this task's parent",
            Self::Subtask => "this task's subtask",
            Self::BlockedBy => "blocking this task",
            Self::Blocking => "blocked by this task",
            Self::Related => "related to this task",
        }
    }

    /// The tasks relations holds of this kind.
    pub fn of(self, r: &EditRelations) -> &[RelatedTask] {
        match self {
            Self::Parent => &r.parents,
            Self::Subtask => &r.subtasks,
            Self::BlockedBy => &r.blocked_by,
            Self::Blocking => &r.blocking,
            Self::Related => &r.related,
        }
    }

    /// The command adding (or, with remove, removing) this relation to
    /// other.
    pub fn command(self, other: &str, remove: bool) -> Command {
        Command::SetRelation {
            kind: self.api().into(),
            other: other.into(),
            remove,
        }
    }
}

/// How many relations r holds.
pub fn count(r: &EditRelations) -> usize {
    KINDS.iter().map(|k| k.of(r).len()).sum()
}

fn holds(r: &EditRelations, kind: Kind, other: &str) -> bool {
    kind.of(r).iter().any(|t| t.id == other)
}

/// Why the client does not send task's relation of kind to other, from
/// the relations read; None when it sends it.
pub fn problem(task: &str, r: &EditRelations, kind: Kind, other: &str) -> Option<String> {
    if other == task {
        return Some("a task cannot relate to itself".into());
    }
    if holds(r, kind, other) {
        return Some(format!("#{other} is already {}", kind.describe()));
    }
    let opposite = kind.opposite().filter(|&o| holds(r, o, other))?;
    Some(format!(
        "#{other} is {}: it cannot also be {}; remove that relation first",
        opposite.describe(),
        kind.describe()
    ))
}

/// "#12 Title · gordon".
pub fn task_label(t: &RelatedTask) -> String {
    format!("#{} {} · {}", t.id, t.title, t.project)
}

impl App {
    /// The picker of a new relation's kind on task.
    pub(crate) fn pick_kind(&mut self, task: Target, relations: EditRelations) {
        let items = KINDS.iter().map(|k| k.label().to_owned()).collect();
        let notes = KINDS.iter().map(|k| k.hint().to_owned()).collect();
        let title = format!("Relate as · {}", task.label);
        let pick = Pick::Kind {
            task,
            relations: Box::new(relations),
        };
        let p = Picker::new(title, items, false, 0, pick).with_notes(notes);
        self.modal = Some(Modal::Picker(p));
    }

    /// The picker of the relation of task to remove: every one, by kind.
    pub(crate) fn pick_unrelated(&mut self, task: Target, relations: &EditRelations) {
        let mut items = Vec::new();
        let mut commands = Vec::new();
        for kind in KINDS {
            for t in kind.of(relations) {
                items.push(format!("{} · {}", kind.label(), task_label(t)));
                commands.push(kind.command(&t.id, true));
            }
        }
        let title = format!("Remove a relation · {}", task.label);
        let pick = Pick::Unrelate { task, commands };
        self.modal = Some(Modal::Picker(Picker::new(title, items, false, 0, pick)));
    }
}

#[cfg(test)]
#[path = "relation_test.rs"]
mod tests;
