use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::*;
use crate::app::Effect;
use crate::app::Help;
use crate::app::picker::{Pick, Picker};
use crate::fixtures::{app, on_task};

fn press(k: &Key) -> KeyEvent {
    KeyEvent::new(k.code, k.mods)
}

/// The app in every layer the key map has.
fn layers() -> Vec<(&'static str, App)> {
    let mut board = app();
    board.screen = Screen::Board;
    let mut columns = app();
    columns.screen = Screen::Board;
    columns.board.columns.set(true);
    let mut chats = app();
    chats.screen = Screen::Chats;
    let mut notifications = app();
    notifications.screen = Screen::Notifications;
    let mut compose = on_task(&["ASK"]);
    compose
        .task
        .as_mut()
        .unwrap()
        .open_compose("k".into(), None);
    let mut confirm = on_task(&["ASK"]);
    crate::fixtures::confirming(&mut confirm);
    let mut multi = app();
    let p = Picker::new("P".into(), vec!["a".into()], true, 0, Pick::Project);
    multi.modal = Some(Modal::Picker(p));
    let mut help = app();
    help.help = Some(Help::default());
    let mut search = app();
    search.open_search();
    let mut filter = app();
    filter.edit_filter();
    let on = |screen| {
        let mut a = app();
        a.screen = screen;
        a
    };
    let mut output = on(Screen::Builds);
    output.ops.builds.output = Some(crate::app::buildoutput::OutputView::default());
    let mut no_pods = app();
    no_pods.ops.pods_on = Some(false);
    let mut form = crate::fixtures::on_form(&["gordon"]);
    if let Some(crate::app::newtask::Entry::Form(f)) =
        form.new_task.as_mut().map(|nt| &mut nt.entry)
    {
        // A choice: Space and → both change it.
        f.focus = crate::app::newtask::Field::Mode;
    }
    let mut quick = app();
    quick.open_quick_add();
    let mut description = on_task(&["ASK"]);
    let target = crate::app::outbox::Target {
        id: "151".into(),
        label: "#151".into(),
    };
    description.open_description(
        target.clone(),
        crate::api::edits::TaskDescription {
            id: "151".into(),
            description: None,
            description_format: "MARKDOWN".into(),
        },
    );
    let mut finder = on_task(&["ASK"]);
    finder.kind_chosen(
        target,
        crate::app::edits::Kind::Related,
        crate::api::edits::EditRelations::default(),
    );
    let mut parent = on_task(&["ASK"]);
    let t = parent.task.as_mut().unwrap().task.as_mut().unwrap();
    t.relations.subtasks = vec![crate::fixtures::summary("152", "Sub")];
    let mut tree = on_task(&["ASK"]);
    tree.task.as_mut().unwrap().graph = Some(Box::default());
    vec![
        ("inbox", app()),
        ("board", board),
        ("board columns", columns),
        ("chats", chats),
        ("notifications", notifications),
        ("task", on_task(&["ASK"])),
        ("compose", compose),
        ("confirm", confirm),
        ("multi picker", multi),
        ("help", help),
        ("search", search),
        ("filter", filter),
        ("builds", on(Screen::Builds)),
        ("build output", output),
        ("pods", on(Screen::Pods)),
        ("limits", on(Screen::Limits)),
        ("no pods", no_pods),
        ("form", form),
        ("quick add", quick),
        ("description", description),
        ("finder", finder),
        ("parent task", parent),
        ("subtask tree", tree),
    ]
}

/// No binding is shadowed: every key the help names resolves to its
/// binding's action.
#[test]
fn every_key_named_resolves_to_its_bindings_action() {
    for (name, a) in layers() {
        let sections = active(&a);
        for b in sections.iter().flat_map(|s| s.bindings) {
            for k in b.keys {
                assert_eq!(
                    lookup(&sections, &press(k)),
                    Some(b.action),
                    "{name}: {}",
                    k.label()
                );
            }
        }
    }
}

#[test]
fn the_layers_take_their_own_keys() {
    let titles = |a: &App| active(a).iter().map(|s| s.title).collect::<Vec<_>>();
    let l = layers();
    let want: [&[&str]; 23] = [
        &["Everywhere", "List", "Inbox", "Screens"],
        &["Everywhere", "List", "Board", "Screens"],
        &["Everywhere", "List", "Columns", "Board", "Screens"],
        &["Everywhere", "Chats", "Screens"],
        &["Everywhere", "Notifications", "Screens"],
        &["Everywhere", "Task page", "Task links", "Screens"],
        &["Everywhere", "Reply box"],
        &["Everywhere", "Confirm"],
        &["Everywhere", "Picker", "Several choices", "Project"],
        &["Everywhere", "Help"],
        &["Everywhere", "Search"],
        &[
            "Everywhere",
            "Filter (words +project @agent #tag status:review)",
        ],
        &["Everywhere", "Builds", "Screens"],
        &["Everywhere", "Build output", "Screens"],
        &["Everywhere", "Pods", "Screens"],
        &["Everywhere", "Limits", "Screens"],
        &["Everywhere", "List", "Inbox", "Screens"],
        &["Everywhere", "New task"],
        &[
            "Everywhere",
            "Quick add (+project @agent *mode *flag !effort #12 cores: mem:)",
        ],
        &["Everywhere", "Description (Markdown)"],
        &["Everywhere", "Find the task"],
        &[
            "Everywhere",
            "Task page",
            "Task links",
            "Subtasks",
            "Screens",
        ],
        &["Everywhere", "Subtask tree", "Screens"],
    ];
    for ((name, a), want) in l.iter().zip(want) {
        assert_eq!(titles(a), want, "{name}");
    }
    let mut run = on_task(&["ASK"]);
    let page = run.task.as_mut().unwrap();
    page.task.as_mut().unwrap().relations.subtasks = vec![crate::fixtures::summary("152", "Sub")];
    page.focus = crate::app::thread::Focus::Run;
    assert_eq!(
        titles(&run),
        [
            "Everywhere",
            "Run pane",
            "Task page",
            "Task links",
            "Subtasks",
            "Screens"
        ]
    );
    let mut single = app();
    let p = Picker::new("P".into(), vec![], false, 0, Pick::Project);
    single.modal = Some(Modal::Picker(p));
    assert_eq!(titles(&single), ["Everywhere", "Picker", "Project"]);
}

#[test]
fn proposals_alone_or_being_one_shows_the_subtasks_keys() {
    use crate::api::subtasks::{OwnProposal, SubtaskProposal};
    let titles = |a: &App| active(a).iter().map(|s| s.title).collect::<Vec<_>>();
    let want = [
        "Everywhere",
        "Task page",
        "Task links",
        "Subtasks",
        "Screens",
    ];
    let mut parent = on_task(&["ASK"]);
    let t = parent.task.as_mut().unwrap().task.as_mut().unwrap();
    t.agent_subtasks.proposals = vec![SubtaskProposal {
        id: "p1".into(),
        title: "Sub".into(),
        mode: "DO".into(),
        state: "PROPOSED".into(),
        task: None,
        blocked_by: vec![],
        outcome: None,
        failure: None,
    }];
    assert_eq!(titles(&parent), want, "agent proposals");
    let mut sub = on_task(&["ASK"]);
    sub.task
        .as_mut()
        .unwrap()
        .task
        .as_mut()
        .unwrap()
        .own_proposal = Some(OwnProposal {
        id: "p9".into(),
        state: "PROPOSED".into(),
        parent: None,
    });
    assert_eq!(titles(&sub), want, "own proposal");
}

#[test]
fn shift_is_part_of_the_character_but_ctrl_and_alt_tell_keys_apart() {
    let g = ch('G');
    assert!(g.matches(&KeyEvent::new(KeyCode::Char('G'), KeyModifiers::SHIFT)));
    assert!(!g.matches(&KeyEvent::new(KeyCode::Char('G'), KeyModifiers::CONTROL)));
    let q = ch('q');
    assert!(!q.matches(&KeyEvent::new(KeyCode::Char('q'), KeyModifiers::ALT)));
    assert!(ctrl('c').matches(&KeyEvent::new(
        KeyCode::Char('c'),
        KeyModifiers::CONTROL | KeyModifiers::SHIFT
    )));
    assert!(!ctrl('c').matches(&KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE)));
}

#[test]
fn keys_are_named_as_on_the_keyboard() {
    let alt_enter = Key {
        code: KeyCode::Enter,
        mods: KeyModifiers::ALT,
    };
    let names: Vec<String> = [
        ctrl('c'),
        alt_enter,
        plain(KeyCode::Up),
        plain(KeyCode::Down),
        plain(KeyCode::PageUp),
        plain(KeyCode::PageDown),
        plain(KeyCode::Home),
        plain(KeyCode::End),
        plain(KeyCode::Backspace),
        ch(' '),
        plain(KeyCode::Left),
        plain(KeyCode::Right),
        Key {
            code: KeyCode::BackTab,
            mods: KeyModifiers::NONE,
        },
        plain(KeyCode::F(1)),
    ]
    .iter()
    .map(Key::label)
    .collect();
    assert_eq!(
        names,
        [
            "Ctrl+c",
            "Alt+Enter",
            "↑",
            "↓",
            "PgUp",
            "PgDn",
            "Home",
            "End",
            "Backspace",
            "Space",
            "←",
            "→",
            "Shift+Tab",
            "F(1)"
        ]
    );
    assert_eq!(TASK.bindings.last().unwrap().keys_label(), "Esc/Backspace");
}

#[test]
fn the_hints_name_the_first_key_of_each_hinted_binding() {
    assert_eq!(
        hints(&active(&app())),
        "Enter open · x commands · f filter · / search · ? help · q quit",
        "Ctrl+C is not hinted"
    );
    assert_eq!(hints(&[&CONFIRM]), "y yes · n no");
    assert_eq!(
        hints(&active(&crate::fixtures::on_form(&["gordon"]))),
        "Enter save · Ctrl+s save and start · Tab next field · Esc close"
    );
}

/// A key's outcome: the effects of pressing it on the app and the app
/// after.
fn outcome(mut a: App, k: &Key) -> (Vec<Effect>, String) {
    let fx = a.key(press(k));
    (fx, format!("{a:?}"))
}

/// Every key of a binding, pressed through `App::key`, does what its
/// first key does, in every layer.
#[test]
fn every_key_of_a_binding_presses_as_its_first_key() {
    for i in 0..layers().len() {
        let (name, a) = layers().swap_remove(i);
        for b in active(&a).iter().flat_map(|s| s.bindings) {
            let first = outcome(layers().swap_remove(i).1, &b.keys[0]);
            for k in &b.keys[1..] {
                let got = outcome(layers().swap_remove(i).1, k);
                assert_eq!(got, first, "{name}: {} as {}", k.label(), b.keys[0].label());
            }
        }
    }
}

#[test]
fn the_pods_key_is_taken_and_named_only_while_the_pods_are_offered() {
    let pods = KeyEvent::new(KeyCode::Char('6'), KeyModifiers::NONE);
    let a = app();
    assert_eq!(lookup(&active(&a), &pods), Some(Action::Pods));
    let mut off = app();
    off.ops.pods_on = Some(false);
    let sections = active(&off);
    assert_eq!(lookup(&sections, &pods), None);
    let named: Vec<Action> = SCREENS_NO_PODS.bindings.iter().map(|b| b.action).collect();
    let mut all: Vec<Action> = SCREENS.bindings.iter().map(|b| b.action).collect();
    all.retain(|x| *x != Action::Pods);
    assert_eq!(named, all, "every other screen key kept, in order");
}
