//! What the tests of the description and relation edits drive the app
//! with.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::api::edits::RelatedTask;
use crate::api::settings::Settings;
use crate::app::{App, Effect, Msg};
use crate::fixtures::{on_task, work};

pub(super) fn press(a: &mut App, code: KeyCode) -> Vec<Effect> {
    work(a.key(KeyEvent::new(code, KeyModifiers::NONE)))
}

pub(super) fn ctrl(a: &mut App, c: char) -> Vec<Effect> {
    work(a.key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL)))
}

pub(super) fn typed(a: &mut App, s: &str) -> Vec<Effect> {
    s.chars().flat_map(|c| press(a, KeyCode::Char(c))).collect()
}

/// Applies msg after clearing the notices, so the one it tells is shown.
pub(super) fn update(a: &mut App, msg: Msg) -> Vec<Effect> {
    a.notices = crate::app::notice::Notices::default();
    work(a.update(msg))
}

/// Task 151's page with its settings menu open, read as s.
pub(super) fn menu_of(s: Settings) -> App {
    let mut a = on_task(&["DO"]);
    let fx = press(&mut a, KeyCode::Char('s'));
    let [Effect::LoadSettings { request, .. }] = fx[..] else {
        panic!("{fx:?}")
    };
    update(&mut a, Msg::Settings(request, Ok(Some(Box::new(s)))));
    a
}

/// Chooses the item labelled label in the picker shown.
pub(super) fn choose(a: &mut App, label: &str) -> Vec<Effect> {
    typed(a, label);
    press(a, KeyCode::Enter)
}

/// Task id of gordon, in the backlog.
pub(super) fn related(id: &str) -> RelatedTask {
    RelatedTask {
        id: id.into(),
        title: format!("task {id}"),
        project: "gordon".into(),
        status: "BACKLOG".into(),
    }
}
