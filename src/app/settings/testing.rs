//! What the tests of the settings menu drive the app with.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::api::commands::Command;
use crate::api::settings::{Settings, TaskEdit};
use crate::app::outbox::Target;
use crate::app::picker::Picker;
use crate::app::{App, Effect, Modal, Msg};
use crate::fixtures::{on_task, work};

pub(super) fn press(a: &mut App, code: KeyCode) -> Vec<Effect> {
    work(a.key(KeyEvent::new(code, KeyModifiers::NONE)))
}

pub(super) fn typed(a: &mut App, s: &str) {
    for c in s.chars() {
        press(a, KeyCode::Char(c));
    }
}

pub(super) fn target() -> Target {
    Target {
        id: "151".into(),
        label: "#151 Rust TUI".into(),
    }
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
    let [Effect::LoadSettings { ref id, request }] = fx[..] else {
        panic!("{fx:?}")
    };
    assert_eq!(id, "151");
    update(&mut a, Msg::Settings(request, Ok(Some(Box::new(s)))));
    a
}

pub(super) fn shown(a: &App) -> &Picker {
    match &a.modal {
        Some(Modal::Picker(p)) => p,
        other => panic!("{other:?}"),
    }
}

pub(super) fn items(a: &App) -> Vec<String> {
    shown(a).items.clone()
}

pub(super) fn notes(a: &App) -> Vec<String> {
    shown(a).notes.clone()
}

/// The item highlighted in the picker shown.
pub(super) fn highlighted(a: &App) -> String {
    let p = shown(a);
    p.items[p.highlighted().unwrap()].clone()
}

/// Chooses the item labelled label in the picker shown.
pub(super) fn choose(a: &mut App, label: &str) -> Vec<Effect> {
    typed(a, label);
    press(a, KeyCode::Enter)
}

/// Opens setting's picker again on a, whose picker was closed: the menu
/// is read anew, as the first read had it.
pub(super) fn reopen(mut a: App, label: &str) -> App {
    let fx = press(&mut a, KeyCode::Char('s'));
    let [Effect::LoadSettings { request, .. }] = fx[..] else {
        panic!("{fx:?}")
    };
    let s = crate::fixtures::settings_read("BACKLOG");
    update(&mut a, Msg::Settings(request, Ok(Some(Box::new(s)))));
    assert_eq!(choose(&mut a, label), []);
    a
}

/// Opens setting's picker from the menu of s.
pub(super) fn setting(s: Settings, label: &str) -> App {
    let mut a = menu_of(s);
    assert_eq!(choose(&mut a, label), []);
    a
}

pub(super) fn sent(command: Command) -> Vec<Effect> {
    vec![Effect::Command {
        id: "151".into(),
        key: "key-1".into(),
        command,
    }]
}

/// The write of edit, a's latest request.
pub(super) fn edited(a: &App, edit: TaskEdit) -> Vec<Effect> {
    vec![Effect::EditTask {
        task: target(),
        edit,
        request: a.requests,
    }]
}
