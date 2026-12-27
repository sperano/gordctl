use crossterm::event::KeyCode;

use super::super::testing::{choose, menu_of, press, related};
use super::*;
use crate::app::Effect;
use crate::app::outbox::{SentState, Target};
use crate::fixtures::{settings_read, told};

fn target() -> Target {
    Target {
        id: "151".into(),
        label: "#151 Rust TUI".into(),
    }
}

fn shown(a: &App) -> &Picker {
    match &a.modal {
        Some(Modal::Picker(p)) => p,
        other => panic!("{other:?}"),
    }
}

#[test]
fn each_kind_is_named_as_set_relation_takes_it() {
    let names: Vec<&str> = KINDS.iter().map(|k| k.api()).collect();
    assert_eq!(
        names,
        ["PARENT", "SUBTASK", "BLOCKED_BY", "BLOCKING", "RELATED"]
    );
    assert_eq!(
        Kind::BlockedBy.command("12", true),
        Command::SetRelation {
            kind: "BLOCKED_BY".into(),
            other: "12".into(),
            remove: true,
        }
    );
}

#[test]
fn a_relation_to_itself_held_already_or_held_the_other_way_is_not_sent() {
    let mut r = EditRelations::default();
    assert_eq!(
        problem("151", &r, Kind::Related, "151").as_deref(),
        Some("a task cannot relate to itself")
    );
    r.blocked_by = vec![related("12")];
    assert_eq!(
        problem("151", &r, Kind::BlockedBy, "12").as_deref(),
        Some("#12 is already blocking this task")
    );
    assert_eq!(
        problem("151", &r, Kind::Blocking, "12").as_deref(),
        Some(
            "#12 is blocking this task: it cannot also be blocked by this task; remove that relation first"
        )
    );
    r.parents = vec![related("3")];
    assert_eq!(
        problem("151", &r, Kind::Subtask, "3").as_deref(),
        Some(
            "#3 is this task's parent: it cannot also be this task's subtask; remove that relation first"
        )
    );
    assert_eq!(
        problem("151", &r, Kind::Related, "12"),
        None,
        "related has no opposite"
    );
    assert_eq!(problem("151", &r, Kind::Parent, "13"), None);
}

#[test]
fn adding_a_relation_asks_its_kind_first_then_finds_the_task() {
    let mut a = menu_of(settings_read("BACKLOG"));
    assert_eq!(choose(&mut a, "Add a relation"), []);
    let p = shown(&a);
    assert_eq!(p.title, "Relate as · #151 Rust TUI");
    assert_eq!(
        p.items,
        ["parent", "subtask", "blocked by", "blocking", "related"]
    );
    assert_eq!(p.notes[2], "this task waits for it");
    assert_eq!(choose(&mut a, "blocked"), []);
    let Some(Modal::Finder(f)) = &a.modal else {
        panic!("{:?}", a.modal)
    };
    assert_eq!((f.kind, &f.task), (Kind::BlockedBy, &target()));
}

#[test]
fn removing_lists_every_relation_by_kind_and_queues_the_one_chosen() {
    let mut s = settings_read("BACKLOG");
    s.task.relations.related = vec![related("5")];
    s.task.relations.blocked_by = vec![related("12"), related("13")];
    let mut a = menu_of(s);
    assert_eq!(choose(&mut a, "Remove a relation"), []);
    let p = shown(&a);
    assert_eq!(p.title, "Remove a relation · #151 Rust TUI");
    assert_eq!(
        p.items,
        [
            "blocked by · #12 task 12 · gordon",
            "blocked by · #13 task 13 · gordon",
            "related · #5 task 5 · gordon"
        ]
    );
    press(&mut a, KeyCode::Down);
    let fx = press(&mut a, KeyCode::Enter);
    let command = Kind::BlockedBy.command("13", true);
    assert_eq!(
        fx,
        [Effect::Command {
            id: "151".into(),
            key: "key-1".into(),
            command: command.clone(),
        }]
    );
    assert_eq!(a.modal, None);
    assert_eq!(a.outbox[0].command, command);
    assert_eq!(a.outbox[0].state, SentState::Sending);
    assert_eq!(
        told(&a),
        Some((
            crate::app::notice::Level::Info,
            "sending relation removal…".into()
        ))
    );
}

#[test]
fn count_adds_every_kind() {
    let mut r = EditRelations::default();
    assert_eq!(count(&r), 0);
    r.parents = vec![related("1")];
    r.subtasks = vec![related("2"), related("3")];
    r.blocking = vec![related("4")];
    assert_eq!(count(&r), 4);
}
