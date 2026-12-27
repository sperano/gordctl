use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::*;
use crate::api::subtasks::{ChainSchedule, GraphEdge, SubtaskProposal};
use crate::app::proposals::{SubtasksEffect, SubtasksMsg};
use crate::app::{Modal, Msg, Screen};
use crate::fixtures::{on_task, summary, told, work};

fn press(a: &mut App, code: KeyCode) -> Vec<Effect> {
    work(a.key(KeyEvent::new(code, KeyModifiers::NONE)))
}

fn edge(task: &str, blocked_by: &str) -> GraphEdge {
    GraphEdge {
        task: task.into(),
        blocked_by: blocked_by.into(),
    }
}

/// Task 100's graph of subtasks ids, with edges.
fn graph(ids: &[&str], edges: &[(&str, &str)]) -> TaskGraph {
    TaskGraph {
        task: summary("100", "Parent"),
        subtasks: ids
            .iter()
            .map(|id| summary(id, &format!("T{id}")))
            .collect(),
        edges: edges.iter().map(|(t, b)| edge(t, b)).collect(),
        last_messages: vec![],
        schedule: ChainSchedule::default(),
    }
}

/// The tree as (id, depth, blockers).
fn shape(g: &TaskGraph) -> Vec<(String, usize, Vec<String>)> {
    tree(g)
        .into_iter()
        .map(|n| (g.subtasks[n.index].id.clone(), n.depth, n.blockers))
        .collect()
}

fn row(id: &str, depth: usize, blockers: &[&str]) -> (String, usize, Vec<String>) {
    (
        id.into(),
        depth,
        blockers.iter().map(|&b| b.to_owned()).collect(),
    )
}

#[test]
fn subtasks_without_blockers_are_roots_and_each_waits_under_its_first_blocker() {
    // 2 and 3 wait for 1; 4 waits for 3 and 2, so it is drawn under 2,
    // the first of them in subtask order.
    let g = graph(
        &["1", "2", "3", "4", "5"],
        &[("2", "1"), ("3", "1"), ("4", "3"), ("4", "2")],
    );
    assert_eq!(
        shape(&g),
        [
            row("1", 0, &[]),
            row("2", 1, &["1"]),
            row("4", 2, &["3", "2"]),
            row("3", 1, &["1"]),
            row("5", 0, &[]),
        ]
    );
}

#[test]
fn a_cycle_no_root_reaches_comes_last_from_its_first_member() {
    let g = graph(&["1", "2", "3"], &[("2", "3"), ("3", "2")]);
    assert_eq!(
        shape(&g),
        [row("1", 0, &[]), row("2", 0, &["3"]), row("3", 1, &["2"])]
    );
}

#[test]
fn a_subtask_waiting_on_a_cycle_is_drawn_under_it() {
    // 1 waits for 2, which is in a cycle with 3: 1 is no cycle member.
    let g = graph(&["1", "2", "3"], &[("1", "2"), ("2", "3"), ("3", "2")]);
    assert_eq!(
        shape(&g),
        [
            row("2", 0, &["3"]),
            row("1", 1, &["2"]),
            row("3", 1, &["2"])
        ]
    );
}

#[test]
fn an_edge_to_a_task_that_is_no_subtask_is_left_out() {
    let g = graph(&["1", "2"], &[("2", "99"), ("1", "2")]);
    assert_eq!(shape(&g), [row("2", 0, &[]), row("1", 1, &["2"])]);
}

#[test]
fn no_subtask_is_an_empty_tree() {
    assert_eq!(tree(&graph(&[], &[])), []);
}

/// Task 151's page with its subtask tree open: the request it read.
fn on_graph() -> (App, u64) {
    let mut a = on_task(&["ASK"]);
    let t = a.task.as_mut().unwrap().task.as_mut().unwrap();
    t.relations.subtasks = vec![summary("1", "T1")];
    let fx = press(&mut a, KeyCode::Char('t'));
    let g = a.task.as_ref().unwrap().generation;
    let [
        Effect::Subtasks(SubtasksEffect::LoadGraph {
            ref id,
            generation,
            request,
        }),
    ] = fx[..]
    else {
        panic!("{fx:?}")
    };
    assert_eq!((id.as_str(), generation), ("151", g));
    (a, request)
}

fn answer(a: &mut App, request: u64, result: Result<Option<TaskGraph>, ApiError>) {
    let generation = a.task.as_ref().unwrap().generation;
    a.notices = crate::app::notice::Notices::default();
    a.update(Msg::Subtasks(SubtasksMsg::Graph {
        generation,
        request,
        result,
    }));
}

fn view(a: &App) -> &GraphView {
    a.task.as_ref().unwrap().graph.as_ref().unwrap()
}

#[test]
fn the_subtask_keys_do_nothing_on_a_task_without_subtasks_or_proposals() {
    let mut a = on_task(&["ASK"]);
    assert_eq!(press(&mut a, KeyCode::Char('t')), vec![]);
    assert_eq!(press(&mut a, KeyCode::Char('v')), vec![]);
    assert_eq!(a.task.as_ref().unwrap().graph, None);
    assert_eq!(a.modal, None);
}

#[test]
fn t_opens_the_tree_and_its_answer_draws_it() {
    let (mut a, n) = on_graph();
    assert_eq!(view(&a).graph, None);
    answer(&mut a, n, Ok(Some(graph(&["1", "2"], &[("2", "1")]))));
    let v = view(&a);
    assert_eq!(v.nodes.len(), 2);
    assert_eq!(v.selected_id(), Some("1"));
    assert_eq!(v.error, None);
}

#[test]
fn an_older_reads_answer_or_another_pages_is_dropped() {
    let (mut a, first) = on_graph();
    let fx = press(&mut a, KeyCode::Char('r'));
    let second = fx
        .iter()
        .find_map(|e| match e {
            Effect::Subtasks(SubtasksEffect::LoadGraph { request, .. }) => Some(*request),
            _ => None,
        })
        .expect("r reads the tree again");
    assert!(fx.iter().any(|e| matches!(e, Effect::LoadTask { .. })));
    answer(&mut a, first, Ok(Some(graph(&["1"], &[]))));
    assert_eq!(view(&a).graph, None, "superseded");
    let generation = a.task.as_ref().unwrap().generation;
    a.update(Msg::Subtasks(SubtasksMsg::Graph {
        generation: generation + 1,
        request: second,
        result: Ok(Some(graph(&["1"], &[]))),
    }));
    assert_eq!(view(&a).graph, None, "another page's");
    answer(&mut a, second, Ok(Some(graph(&["1"], &[]))));
    assert!(view(&a).graph.is_some());
}

#[test]
fn a_failed_read_is_told_and_kept_on_the_view_and_no_task_too() {
    let (mut a, n) = on_graph();
    answer(&mut a, n, Err(ApiError::Transport("reset".into())));
    let e = view(&a).error.clone().unwrap();
    assert_eq!(told(&a), Some((Level::Error, e)));
    let fx = press(&mut a, KeyCode::Char('r'));
    let Some(Effect::Subtasks(SubtasksEffect::LoadGraph { request, .. })) = fx.last() else {
        panic!("{fx:?}")
    };
    answer(&mut a, *request, Ok(None));
    assert_eq!(view(&a).error.as_deref(), Some("no such task"));
}

#[test]
fn the_keys_move_the_selection_and_a_reread_keeps_it_on_its_subtask() {
    let (mut a, n) = on_graph();
    answer(&mut a, n, Ok(Some(graph(&["1", "2", "3"], &[]))));
    press(&mut a, KeyCode::Char('j'));
    assert_eq!(view(&a).selected_id(), Some("2"));
    press(&mut a, KeyCode::Char('G'));
    assert_eq!(view(&a).selected_id(), Some("3"));
    press(&mut a, KeyCode::Char('j'));
    assert_eq!(view(&a).selected_id(), Some("3"), "stops at the end");
    press(&mut a, KeyCode::Char('g'));
    assert_eq!(view(&a).selected_id(), Some("1"));
    press(&mut a, KeyCode::Char('k'));
    assert_eq!(view(&a).selected_id(), Some("1"), "stops at the start");
    press(&mut a, KeyCode::PageDown);
    assert_eq!(view(&a).selected_id(), Some("3"));
    press(&mut a, KeyCode::PageUp);
    press(&mut a, KeyCode::Char('j'));
    // 0 now waits for 2, so the tree's order changes.
    let fx = press(&mut a, KeyCode::Char('r'));
    let Some(Effect::Subtasks(SubtasksEffect::LoadGraph { request, .. })) = fx.last() else {
        panic!("{fx:?}")
    };
    answer(
        &mut a,
        *request,
        Ok(Some(graph(&["1", "2", "3"], &[("1", "2")]))),
    );
    assert_eq!(view(&a).selected_id(), Some("2"));
    assert_eq!(view(&a).selected, 0);
}

#[test]
fn enter_opens_the_selected_subtask_and_esc_comes_back_to_the_parent() {
    let (mut a, n) = on_graph();
    answer(&mut a, n, Ok(Some(graph(&["1", "2"], &[]))));
    press(&mut a, KeyCode::Char('j'));
    let fx = press(&mut a, KeyCode::Enter);
    assert!(
        fx.contains(&Effect::LoadTask {
            id: "2".into(),
            generation: a.task.as_ref().unwrap().generation,
        }),
        "{fx:?}"
    );
    assert_eq!(a.visited, ["151"]);
    assert_eq!(a.task.as_ref().unwrap().graph, None);
    press(&mut a, KeyCode::Esc);
    assert_eq!(a.task.as_ref().unwrap().id, "151");
    assert_eq!(a.screen, Screen::Task);
}

#[test]
fn esc_or_t_closes_the_tree_and_leaves_the_page_shown() {
    let (mut a, _) = on_graph();
    assert_eq!(press(&mut a, KeyCode::Esc), vec![]);
    assert_eq!(a.task.as_ref().unwrap().graph, None);
    assert_eq!(a.screen, Screen::Task);
    on_graph_again(&mut a);
    assert_eq!(press(&mut a, KeyCode::Char('t')), vec![]);
    assert_eq!(a.task.as_ref().unwrap().graph, None);
    assert_eq!(
        press(&mut a, KeyCode::Char('r'))
            .iter()
            .filter(|e| matches!(e, Effect::Subtasks(_)))
            .count(),
        0,
        "a closed tree is not read"
    );
}

fn on_graph_again(a: &mut App) {
    let fx = press(a, KeyCode::Char('t'));
    assert!(matches!(
        fx[..],
        [Effect::Subtasks(SubtasksEffect::LoadGraph { .. })]
    ));
}

#[test]
fn enter_on_an_empty_tree_opens_nothing() {
    let (mut a, n) = on_graph();
    answer(&mut a, n, Ok(Some(graph(&[], &[]))));
    assert_eq!(press(&mut a, KeyCode::Enter), vec![]);
    assert!(a.visited.is_empty());
}

#[test]
fn v_in_the_tree_decides_the_pages_proposals() {
    let (mut a, _) = on_graph();
    let t = a.task.as_mut().unwrap().task.as_mut().unwrap();
    t.agent_subtasks.proposals = vec![SubtaskProposal {
        id: "p1".into(),
        title: "First".into(),
        mode: "DO".into(),
        state: "PROPOSED".into(),
        task: None,
        blocked_by: vec![],
        outcome: None,
        failure: None,
    }];
    press(&mut a, KeyCode::Char('v'));
    let Some(Modal::Picker(p)) = &a.modal else {
        panic!("{:?}", a.modal)
    };
    assert_eq!(p.title, "Decide · First");
}
