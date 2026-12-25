use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::*;
use crate::api::newtask::{Chip, QuickAddRelation};
use crate::fixtures::quick_reading as reading;

fn chip(kind: &str, text: &str, value: Option<&str>, error: Option<&str>) -> Chip {
    Chip {
        kind: kind.into(),
        text: text.into(),
        value: value.map(str::to_owned),
        detail: None,
        error: error.map(str::to_owned),
    }
}

/// The line with text typed in and read as edit 1.
fn read(text: &str, r: QuickAdd) -> Quick {
    let mut q = Quick::new(Some("gordctl".into()));
    q.line.set_text(text);
    q.edited(1);
    q.answered(1, Ok(r));
    q
}

fn key(q: &mut Quick, code: KeyCode, mods: KeyModifiers) -> (Done, bool) {
    let k = KeyEvent::new(code, mods);
    let action = crate::app::keymap::lookup(&[&crate::app::keymap::QUICK_ADD], &k);
    q.key(action, k)
}

#[test]
fn only_the_last_edit_of_a_line_to_read_is_due() {
    let mut q = Quick::new(Some("gordctl".into()));
    q.line.set_text("fix it");
    assert_eq!(q.edited(3), (3, PARSE_DEBOUNCE));
    assert_eq!(q.due(2), None, "an older edit");
    assert_eq!(q.due(3), Some(("fix it".into(), Some("gordctl".into()))));
    q.line.set_text("  ");
    assert_eq!(q.due(3), None, "a blank line");
    let longest = "x".repeat(MAX_LINE_BYTES);
    q.line.set_text(&longest);
    assert_eq!(
        q.due(3),
        Some((longest, Some("gordctl".into()))),
        "the limit"
    );
    q.line.set_text(&"x".repeat(MAX_LINE_BYTES + 1));
    assert_eq!(q.due(3), None, "a line too long");
}

#[test]
fn an_answer_counts_for_its_edit_and_the_line_it_read() {
    let mut q = read("fix it", reading("fix it", "fix it"));
    assert_eq!(q.reading().map(|p| p.title.as_str()), Some("fix it"));
    q.answered(0, Ok(reading("old", "old")));
    assert_eq!(q.parsed.as_ref().unwrap().line, "fix it", "an older edit's");
    q.line.set_text("fix it!");
    assert_eq!(q.reading(), None, "the line changed since");
    q.edited(2);
    q.answered(2, Err(ApiError::Transport("down".into())));
    assert_eq!(q.error.as_deref(), Some("cannot reach Gordon: down"));
    q.edited(3);
    assert_eq!(q.error, None, "an edit clears it");
}

#[test]
fn a_line_that_cannot_be_sent_says_why() {
    let mut q = Quick::new(None);
    assert_eq!(
        q.problem().as_deref(),
        Some("Type the task's title and its tokens.")
    );
    q.line.set_text(&"x".repeat(MAX_LINE_BYTES + 1));
    assert_eq!(
        q.problem().as_deref(),
        Some("The line is longer than 2048 bytes.")
    );
    q.line.set_text("fix");
    assert_eq!(
        q.problem().as_deref(),
        Some("Wait for Gordon's reading of the line.")
    );
    let mut bad = reading("fix @nope", "fix");
    bad.ok = false;
    bad.problems = vec!["no project".into()];
    bad.chips = vec![chip("AGENT", "@nope", None, Some("unknown agent"))];
    let q = read("fix @nope", bad.clone());
    assert_eq!(
        q.problem().as_deref(),
        Some("no project; @nope: unknown agent")
    );
    assert_eq!(
        q.request(false),
        Err("no project; @nope: unknown agent".into())
    );
    bad.problems.clear();
    bad.chips.clear();
    let q = read("fix @nope", bad);
    assert_eq!(
        q.problem().as_deref(),
        Some("Gordon cannot save this line.")
    );
}

#[test]
fn a_request_takes_the_tokens_set_and_leaves_the_defaults_out() {
    let mut p = reading("fix it @codex !low #parent:12 cores:big *local", "fix it");
    p.agent = Some("codex".into());
    p.effort = Some("low".into());
    p.cores = Some("big".into());
    p.local = true;
    p.chips = vec![
        chip("AGENT", "@codex", Some("codex"), None),
        chip("EFFORT", "!low", Some("low"), None),
    ];
    p.relations = vec![QuickAddRelation {
        kind: "PARENT".into(),
        task: "12".into(),
        title: "Parent".into(),
    }];
    let t = read(&p.line.clone(), p).request(true).unwrap();
    assert_eq!(
        (t.project.as_str(), t.title.as_str(), t.description.as_str()),
        ("gordctl", "fix it", "")
    );
    assert_eq!(
        t.fields,
        Fields {
            agent: Some("codex".into()),
            mode: Some("DO".into()),
            effort: Some("low".into()),
            cores: Some("big".into()),
            local: true,
            auto_merge: true,
            relations: vec![Relation {
                kind: "PARENT".into(),
                other: "12".into()
            }],
            send: true,
            ..Fields::default()
        }
    );
    let plain = read("fix", reading("fix", "fix")).request(false).unwrap();
    assert_eq!(
        (plain.fields.agent, plain.fields.effort),
        (None, None),
        "the project's defaults the reading filled in are left to the worker"
    );
    assert!(!plain.fields.send, "a plain save sends no first message");
}

#[test]
fn a_failed_reading_is_the_problem_until_the_next_edit() {
    let mut q = Quick::new(Some("gordctl".into()));
    q.line.set_text("fix it");
    q.edited(1);
    assert_eq!(
        q.problem().as_deref(),
        Some("Wait for Gordon's reading of the line.")
    );
    q.answered(1, Err(ApiError::Transport("down".into())));
    assert_eq!(
        q.problem().as_deref(),
        Some("Gordon could not read the line: cannot reach Gordon: down")
    );
    q.edited(2);
    assert_eq!(
        q.problem().as_deref(),
        Some("Wait for Gordon's reading of the line.")
    );
}

#[test]
fn a_reading_without_a_project_is_not_sent() {
    let mut p = reading("fix", "fix");
    p.project = None;
    assert_eq!(
        read("fix", p).request(false),
        Err("No project yet: add +project to the line.".into())
    );
}

#[test]
fn keys_save_close_or_edit_the_line_which_takes_no_new_line() {
    let mut q = Quick::new(None);
    assert_eq!(
        key(&mut q, KeyCode::Enter, KeyModifiers::NONE),
        (Done::Save { send: false }, false)
    );
    assert_eq!(
        key(&mut q, KeyCode::Char('s'), KeyModifiers::CONTROL),
        (Done::Save { send: true }, false)
    );
    assert_eq!(
        key(&mut q, KeyCode::Esc, KeyModifiers::NONE),
        (Done::Close, false)
    );
    assert_eq!(
        key(&mut q, KeyCode::Char('a'), KeyModifiers::NONE),
        (Done::Nothing, true)
    );
    assert_eq!(
        key(&mut q, KeyCode::Left, KeyModifiers::NONE),
        (Done::Nothing, false),
        "a move is no edit"
    );
    assert_eq!(
        key(&mut q, KeyCode::Enter, KeyModifiers::ALT),
        (Done::Nothing, false)
    );
    assert_eq!(
        key(&mut q, KeyCode::Char('j'), KeyModifiers::CONTROL),
        (Done::Nothing, false)
    );
    assert_eq!(q.line.text(), "a");
}
