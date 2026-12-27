//! Editing a task's description and relations, from its settings menu
//! (`s`). The description is written at once (`editDescription`) from
//! its editor; a relation is added (its kind, then the other task, by id
//! or search) or removed through `setRelation`, a queued command
//! followed as the command menu's are.

mod description;
mod finder;
mod relation;
#[cfg(test)]
mod testing;

use std::time::Duration;

use crate::api::ApiError;
use crate::api::edits::TaskDescription;
use crate::api::model::TaskSummary;

pub use description::{DescriptionEditor, Stage, converts};
pub use finder::{FIND_HINT, Finder};
pub use relation::{KINDS, Kind, count as relation_count};

use super::outbox::Target;
use super::{App, Effect, Modal};
use crate::api::edits::EditRelations;

/// The work the edits ask of the runtime.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditsEffect {
    /// Read task id's description again before it is overwritten.
    ReadDescription { id: String, request: u64 },
    /// Write text as task id's description.
    SaveDescription {
        id: String,
        text: String,
        request: u64,
    },
    /// Open the description editor's text in `$VISUAL` or `$EDITOR`,
    /// answering `EditsMsg::External`. The event loop runs it, as it
    /// holds the terminal.
    External { text: String },
    /// Answer `EditsMsg::FindTimer(edit)` once after has passed.
    FindTimer { edit: u64, after: Duration },
    /// Search every project for query, answering with edit.
    Find { query: String, edit: u64 },
}

/// The answers of the edits' work.
#[derive(Debug)]
pub enum EditsMsg {
    DescriptionRead(u64, Result<Option<TaskDescription>, ApiError>),
    DescriptionSaved(u64, Result<TaskDescription, ApiError>),
    /// The text the external editor left, or why it failed.
    External(Result<String, String>),
    FindTimer(u64),
    /// The tasks found for the finder's edit of that number.
    Found(u64, Result<(Vec<TaskSummary>, bool), ApiError>),
}

impl App {
    /// Applies an answer of the edits' work.
    pub(crate) fn edits_update(&mut self, msg: EditsMsg) -> Vec<Effect> {
        match msg {
            EditsMsg::DescriptionRead(n, r) => self.description_read(n, r),
            EditsMsg::DescriptionSaved(n, r) => {
                self.description_saved(n, r);
                vec![]
            }
            EditsMsg::External(r) => {
                self.external_answered(r);
                vec![]
            }
            EditsMsg::FindTimer(edit) => self.find_timer(edit),
            EditsMsg::Found(edit, r) => {
                self.tasks_found(edit, r);
                vec![]
            }
        }
    }

    /// The kind of a new relation of task chosen: the task it relates to
    /// is found next.
    pub(crate) fn kind_chosen(
        &mut self,
        task: Target,
        kind: Kind,
        relations: EditRelations,
    ) -> Vec<Effect> {
        let edit = self.next_request();
        self.modal = Some(Modal::Finder(Finder::new(task, kind, relations, edit)));
        vec![]
    }
}
