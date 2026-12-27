//! What each key does, by layer: the help overlay, a dialog, the
//! description editor, the reply box, then the screen. Keys resolve
//! through `keymap`, which the help and the hints are drawn from.

use crossterm::event::{KeyEvent, KeyModifiers};

use super::keymap::{self, Action};
use super::notice::Level;
use super::{App, Chat, Effect, Screen};

/// Lines a page key scrolls.
pub const PAGE_LINES: usize = 10;

impl App {
    /// Applies a key press.
    pub fn key(&mut self, k: KeyEvent) -> Vec<Effect> {
        let mut fx = self.dispatch(k);
        fx.extend(self.run_reads());
        fx.extend(self.notice_timers());
        fx
    }

    fn dispatch(&mut self, k: KeyEvent) -> Vec<Effect> {
        let action = keymap::lookup(&keymap::active(self), &k);
        if action == Some(Action::Quit) {
            self.quit = true;
            return vec![];
        }
        if self.help.is_some() {
            self.help_key(action);
            return vec![];
        }
        if self.modal.is_some() {
            return self.modal_key(action, k);
        }
        if self.description.is_some() {
            return self.description_key(action, k);
        }
        if self.new_task.is_some() {
            return self.new_task_key(action, k);
        }
        if self.composing() {
            return self.compose_key(action, k);
        }
        if self.searching() {
            return self.run_search_key(action, k);
        }
        if self.screen == Screen::Search {
            return self.search_key(action, k);
        }
        if self.filtering() {
            self.filter_key(action, k);
            return vec![];
        }
        let Some(action) = action else {
            return vec![];
        };
        if let Some(fx) = self.global_key(action) {
            return fx;
        }
        match self.screen {
            Screen::Inbox => self.list_key(action, false),
            Screen::Board => self.list_key(action, true),
            Screen::Chats => self.chats_key(action),
            Screen::Notifications => self.notifications_key(action),
            Screen::Task => self.task_key(action),
            Screen::Search => vec![],
            Screen::Builds => self.builds_key(action),
            Screen::Pods => self.pods_key(action),
            Screen::Limits => {
                self.limits_key(action);
                vec![]
            }
        }
    }

    /// The keys of every screen.
    fn global_key(&mut self, action: Action) -> Option<Vec<Effect>> {
        let fx = match action {
            Action::Inbox => self.show(Screen::Inbox),
            Action::Board => self.show(Screen::Board),
            Action::Chats => self.show(Screen::Chats),
            Action::Notifications => self.show(Screen::Notifications),
            Action::Builds => self.show(Screen::Builds),
            Action::Pods => self.show(Screen::Pods),
            Action::Limits => self.show(Screen::Limits),
            Action::Reload => {
                if let Some(o) = self.task.as_mut().and_then(|t| t.output.as_mut()) {
                    o.retry();
                }
                self.reads(self.screen)
            }
            Action::Search => self.open_search(),
            Action::Help => {
                self.open_help();
                vec![]
            }
            _ => return None,
        };
        Some(fx)
    }

    fn list_key(&mut self, action: Action, board: bool) -> Vec<Effect> {
        if board && let Some(fx) = self.board_key(action) {
            return fx;
        }
        let rows = if board {
            &mut self.board.rows
        } else {
            &mut self.inbox
        };
        match action {
            Action::Down => rows.step(1),
            Action::Up => rows.step(-1),
            Action::PageDown => rows.step(page()),
            Action::PageUp => rows.step(-page()),
            Action::First => rows.jump(false),
            Action::Last => rows.jump(true),
            Action::Open => {
                if let Some(id) = rows.task().map(|t| t.id.clone()) {
                    return self.open_task(id);
                }
            }
            Action::Commands => return self.open_commands(),
            Action::Filter => self.edit_filter(),
            Action::ClearFilter => self.set_filter(String::new()),
            Action::NewTask => return self.open_form(),
            Action::QuickAdd => self.open_quick_add(),
            Action::Decide => return self.decide_proposals(),
            _ => {}
        }
        vec![]
    }

    fn chats_key(&mut self, action: Action) -> Vec<Effect> {
        let c = &mut self.chats;
        match action {
            Action::Down => c.selected = (c.selected + 1).min(c.projects.len()),
            Action::Up => c.selected = c.selected.saturating_sub(1),
            Action::Open => {
                let chat = match c.selected.checked_sub(1) {
                    None => Chat::Global,
                    Some(i) => Chat::Project(c.projects[i].clone()),
                };
                return vec![self.open_chat(chat)];
            }
            _ => {}
        }
        vec![]
    }

    fn task_key(&mut self, action: Action) -> Vec<Effect> {
        if self.task.as_ref().is_some_and(|t| t.graph.is_some()) {
            return self.graph_key(action);
        }
        match action {
            Action::Back => {
                if let Some(t) = self.task.as_mut().filter(|t| t.expanded) {
                    t.expanded = false;
                    return vec![];
                }
                return self.back_from_task();
            }
            Action::Open => return self.open_selected(),
            Action::OpenPr => return self.open_pull_request(),
            Action::OpenWeb => return self.open_web_page(),
            Action::CopyLink => return self.copy_link(),
            Action::Commands => return self.open_commands(),
            Action::Settings => return self.open_settings(),
            Action::Decide => return self.decide_proposals(),
            Action::Graph => return self.toggle_graph(),
            _ => {}
        }
        if let Some(fx) = self.run_key(action) {
            return fx;
        }
        let new_key = self.new_key;
        let Some(t) = self.task.as_mut() else {
            return vec![];
        };
        match action {
            Action::Up => t.scroll_by(1),
            Action::Down => t.scroll_by(-1),
            Action::PageUp => t.scroll_by(page()),
            Action::PageDown => t.scroll_by(-page()),
            Action::Last => t.scroll_to_tail(),
            Action::Pane if !t.expanded => t.next_focus(),
            Action::Details if !t.expanded => t.toggle_details(),
            Action::Reply => self.open_compose(new_key()),
            Action::Links => self.pick_link(),
            _ => {}
        }
        vec![]
    }

    fn compose_key(&mut self, action: Option<Action>, k: KeyEvent) -> Vec<Effect> {
        let Some(t) = self.task.as_mut() else {
            return vec![];
        };
        let generation = t.generation;
        let Some(c) = t.compose.as_mut() else {
            return vec![];
        };
        if c.sending {
            return vec![];
        }
        match action {
            Some(Action::Close) => self.stash_draft(),
            Some(Action::NextMode) => t.cycle_mode(),
            Some(Action::Edit) => {
                return vec![Effect::Edit {
                    generation,
                    text: c.input.text().to_owned(),
                }];
            }
            Some(Action::Send) if !k.modifiers.contains(KeyModifiers::SHIFT) => {
                return self.send();
            }
            _ => {
                c.input.key(k);
            }
        }
        vec![]
    }

    /// Sends the reply box's text in its mode, under the key
    /// `Compose::key_for` picks.
    fn send(&mut self) -> Vec<Effect> {
        let new_key = self.new_key;
        let Some(t) = self.task.as_mut() else {
            return vec![];
        };
        let (Some(id), Some(mode)) = (
            t.gordon_id().map(str::to_owned),
            t.compose_mode().map(str::to_owned),
        ) else {
            return vec![];
        };
        let generation = t.generation;
        let Some(c) = t.compose.as_mut() else {
            return vec![];
        };
        let text = c.input.text().trim().to_string();
        if text.is_empty() {
            return vec![];
        }
        let key = c.key_for(&text, c.mode, new_key);
        c.sending = true;
        self.tell(
            Level::Info,
            format!("sending {}…", mode.to_ascii_lowercase()),
        );
        vec![Effect::Send {
            generation,
            id,
            key,
            mode,
            text,
        }]
    }
}

/// Whether a character typed with modifiers is text: a Ctrl or an Alt
/// chord is not, but both together are AltGr, which types characters
/// ('@' on many layouts).
pub(crate) fn types_text(m: KeyModifiers) -> bool {
    let chord = m & (KeyModifiers::CONTROL | KeyModifiers::ALT);
    chord.is_empty() || chord == KeyModifiers::CONTROL | KeyModifiers::ALT
}

pub(crate) fn page() -> isize {
    PAGE_LINES.cast_signed()
}

#[cfg(test)]
#[path = "keys_test.rs"]
mod tests;
