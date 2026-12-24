//! What each key does, by layer: the help overlay, a dialog, the reply
//! box, then the screen. Keys resolve through `keymap`, which the help
//! and the hints are drawn from.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::keymap::{self, Action};
use super::notice::Level;
use super::thread::Focus;
use super::{App, Chat, Confirmed, Effect, Screen};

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
            Screen::Task => self.task_key(action),
            Screen::Search => vec![],
        }
    }

    /// The keys of every screen.
    fn global_key(&mut self, action: Action) -> Option<Vec<Effect>> {
        let fx = match action {
            Action::Inbox => self.show(Screen::Inbox),
            Action::Board => self.show(Screen::Board),
            Action::Chats => self.show(Screen::Chats),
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
            Action::NextProject => return self.switch_project(1),
            Action::PrevProject => return self.switch_project(-1),
            Action::PickProject => self.pick_project(),
            Action::Commands => return self.open_commands(),
            Action::Filter => self.edit_filter(),
            Action::ClearFilter => self.set_filter(String::new()),
            _ => {}
        }
        vec![]
    }

    /// Shows the next (or previous) project's board; "every project"
    /// comes before the first.
    fn switch_project(&mut self, delta: isize) -> Vec<Effect> {
        let b = &self.board;
        let n = b.projects.len() + 1;
        let at = b
            .project
            .as_ref()
            .and_then(|p| b.projects.iter().position(|x| x == p))
            .map_or(0, |i| i + 1);
        let to = (at.cast_signed() + delta)
            .rem_euclid(n.cast_signed())
            .cast_unsigned();
        let project = to.checked_sub(1).map(|i| b.projects[i].clone());
        self.show_project(project)
    }

    /// Shows project's board (None: every project's).
    pub(crate) fn show_project(&mut self, project: Option<String>) -> Vec<Effect> {
        self.board.project = project;
        self.board.rows = super::rows::Rows::default();
        self.board.filter.clear_loaded();
        vec![self.load_board()]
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
        match action {
            Action::Back => {
                if let Some(t) = self.task.as_mut().filter(|t| t.expanded) {
                    t.expanded = false;
                    return vec![];
                }
                return self.show(self.back);
            }
            Action::Commands => return self.open_commands(),
            _ => {}
        }
        if let Some(fx) = self.run_key(action) {
            return fx;
        }
        let new_key = self.new_key;
        let Some(t) = self.task.as_mut() else {
            return vec![];
        };
        let has_runs = t.has_runs() && !t.expanded;
        match action {
            Action::Up => t.scroll_by(1),
            Action::Down => t.scroll_by(-1),
            Action::PageUp => t.scroll_by(page()),
            Action::PageDown => t.scroll_by(-page()),
            Action::Last => t.scroll_to_tail(),
            Action::Pane if has_runs => {
                t.focus = if t.focus == Focus::Thread {
                    Focus::Run
                } else {
                    Focus::Thread
                };
            }
            Action::Reply if !t.open_compose(new_key()) => {
                self.tell(Level::Info, "this task takes no message");
            }
            _ => {}
        }
        vec![]
    }

    fn compose_key(&mut self, action: Option<Action>, k: KeyEvent) -> Vec<Effect> {
        let Some(t) = self.task.as_mut() else {
            return vec![];
        };
        let Some(c) = t.compose.as_mut() else {
            return vec![];
        };
        if c.sending {
            return vec![];
        }
        match action {
            Some(Action::Close) if c.text.trim().is_empty() => t.compose = None,
            Some(Action::Close) => {
                let g = t.generation;
                self.confirm("Discard the reply", Confirmed::DiscardReply(g));
            }
            Some(Action::NextMode) => t.cycle_mode(),
            Some(Action::NewLine) => c.text.push('\n'),
            Some(Action::Send) => return self.send(),
            Some(Action::Delete) => {
                c.text.pop();
            }
            None => {
                if let KeyCode::Char(ch) = k.code
                    && types_text(k.modifiers)
                {
                    c.text.push(ch);
                }
            }
            _ => {}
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
        let text = c.text.trim().to_string();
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
