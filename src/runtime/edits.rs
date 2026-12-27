//! The edits' effects (description and relations), and which effects
//! the event loop hands to the external editor, as it holds the
//! terminal.

use crate::api::{Client, edits, ops};
use crate::app::edits::{EditsEffect, EditsMsg};
use crate::app::{Effect, Msg};

use super::Executor;

/// What makes the message of the external editor's answer.
pub(super) type EditorAnswer = Box<dyn FnOnce(Result<String, String>) -> Msg>;

/// The text an effect hands to the external editor, and the message its
/// answer makes; None for an effect the executor runs.
pub(super) fn editing(e: &Effect) -> Option<(String, EditorAnswer)> {
    match e {
        Effect::Edit { generation, text } => {
            let g = *generation;
            Some((text.clone(), Box::new(move |r| Msg::Edited(g, r))))
        }
        Effect::Edits(EditsEffect::External { text }) => Some((
            text.clone(),
            Box::new(|r| Msg::Edits(EditsMsg::External(r))),
        )),
        _ => None,
    }
}

impl Executor {
    /// Starts an effect of the edits.
    pub(super) fn start_edits(&self, c: Client, e: EditsEffect) {
        match e {
            // The event loop runs it: it holds the terminal.
            EditsEffect::External { .. } => {}
            EditsEffect::ReadDescription { id, request } => self.answer(async move {
                let r = edits::description(&c, &id).await;
                Msg::Edits(EditsMsg::DescriptionRead(request, r))
            }),
            EditsEffect::SaveDescription { id, text, request } => self.answer(async move {
                let r = edits::edit_description(&c, &id, &text).await;
                Msg::Edits(EditsMsg::DescriptionSaved(request, r))
            }),
            EditsEffect::FindTimer { edit, after } => self.answer(async move {
                tokio::time::sleep(after).await;
                Msg::Edits(EditsMsg::FindTimer(edit))
            }),
            EditsEffect::Find { query, edit } => self.answer(async move {
                Msg::Edits(EditsMsg::Found(edit, ops::search_tasks(&c, &query).await))
            }),
        }
    }
}

#[cfg(test)]
#[path = "edits_test.rs"]
mod tests;
