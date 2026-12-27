//! What the tests of task creation drive the app with.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::{CREATE_POLL_INTERVAL, Entry, Form, NewTask, NewTaskEffect};
use crate::api::ApiError;
use crate::api::model::CommandOutcome;
use crate::api::newtask::{CreateReceipt, NewTask as NewTaskRequest};
use crate::app::{App, Effect, Msg};
use crate::fixtures::{on_form, work};

pub(super) fn press(a: &mut App, code: KeyCode) -> Vec<Effect> {
    work(a.key(KeyEvent::new(code, KeyModifiers::NONE)))
}

pub(super) fn ctrl(a: &mut App, c: char) -> Vec<Effect> {
    work(a.key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL)))
}

pub(super) fn typed(a: &mut App, s: &str) -> Vec<Effect> {
    s.chars().flat_map(|c| press(a, KeyCode::Char(c))).collect()
}

pub(super) fn update(a: &mut App, msg: Msg) -> Vec<Effect> {
    a.notices = crate::app::notice::Notices::default();
    work(a.update(msg))
}

pub(super) fn nt(a: &App) -> &NewTask {
    a.new_task.as_ref().expect("an entry is open")
}

pub(super) fn form(a: &mut App) -> &mut Form {
    match a.new_task.as_mut().map(|nt| &mut nt.entry) {
        Some(Entry::Form(f)) => f,
        other => panic!("{other:?}"),
    }
}

/// The key and the task of the save fx holds.
pub(super) fn created(fx: &[Effect]) -> (String, NewTaskRequest) {
    match fx {
        [Effect::NewTask(NewTaskEffect::Create { key, task })] => (key.clone(), (**task).clone()),
        other => panic!("{other:?}"),
    }
}

#[allow(clippy::unnecessary_wraps)] // the answer a Msg carries
pub(super) fn receipt(duplicate: bool) -> Result<CreateReceipt, ApiError> {
    Ok(CreateReceipt {
        project: "gordon".into(),
        command: "create-task".into(),
        duplicate,
    })
}

#[allow(clippy::unnecessary_wraps)] // the answer a Msg carries
pub(super) fn outcome(state: &str, reason: Option<&str>) -> Result<CommandOutcome, ApiError> {
    Ok(CommandOutcome {
        state: state.into(),
        unchanged: false,
        reason: reason.map(str::to_owned),
    })
}

pub(super) fn poll_of(key: &str) -> Effect {
    Effect::NewTask(NewTaskEffect::PollOutcome {
        project: "gordon".into(),
        key: key.into(),
        after: CREATE_POLL_INTERVAL,
    })
}

pub(super) fn lost() -> ApiError {
    ApiError::Transport("reset".into())
}

/// The form on gordon titled title, saved: the key it went under.
pub(super) fn saved(title: &str) -> (App, String) {
    let mut a = on_form(&["gordon"]);
    typed(&mut a, title);
    let (key, _) = created(&press(&mut a, KeyCode::Enter));
    (a, key)
}

/// saved, stored and created: the find it asks.
pub(super) fn recorded(title: &str) -> (App, String, Vec<Effect>) {
    let (mut a, key) = saved(title);
    update(&mut a, Msg::CreateSent(key.clone(), receipt(false)));
    let fx = update(
        &mut a,
        Msg::CreateOutcome(key.clone(), outcome("RECORDED", None)),
    );
    (a, key, fx)
}

/// Presses n: the number of the options read it asks.
pub(super) fn options_read(a: &mut App) -> u64 {
    match &press(a, KeyCode::Char('n'))[..] {
        [Effect::NewTask(NewTaskEffect::LoadOptions(n))] => *n,
        other => panic!("{other:?}"),
    }
}
