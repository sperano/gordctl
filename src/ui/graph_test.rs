use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::style::Modifier;

use super::*;
use crate::api::subtasks::{ChainSchedule, GraphEdge, ScheduleNode, TaskMessage};
use crate::app::graph::tree;
use crate::fixtures::{entry, summary};

const WIDTH: usize = 60;

fn graph() -> TaskGraph {
    let mut b = summary("102", "Second");
    b.status = "BACKLOG".into();
    let mut c = summary("103", "Third, waiting for both");
    c.status = "BACKLOG".into();
    let edge = |task: &str, blocked_by: &str| GraphEdge {
        task: task.into(),
        blocked_by: blocked_by.into(),
    };
    let mut said = entry("9", "reply", "\n  Opened the PR.\nmore", None);
    said.author = "claude".into();
    TaskGraph {
        task: summary("100", "Parent"),
        subtasks: vec![summary("101", "First"), b, c],
        edges: vec![edge("102", "101"), edge("103", "102"), edge("103", "101")],
        last_messages: vec![TaskMessage {
            task: "101".into(),
            entry: said,
        }],
        schedule: ChainSchedule {
            parallel: false,
            nodes: vec![ScheduleNode {
                task: "102".into(),
                state: "BLOCKED".into(),
            }],
        },
    }
}

fn texts(lines: &[Line]) -> Vec<String> {
    lines.iter().map(ToString::to_string).collect()
}

#[test]
fn each_subtask_shows_its_place_status_schedule_blockers_and_last_message() {
    let g = graph();
    let (lines, selected) = super::lines(&g, &tree(&g), 1, WIDTH);
    assert_eq!(
        texts(&lines),
        [
            "  #101 First · waiting on you",
            "      claude: Opened the PR.",
            "▸ └ #102 Second · backlog · blocked",
            "  └ #103 Third, waiting for both · backlog",
            "      waits for #102, #101",
        ]
    );
    assert_eq!(selected, Some(2));
    assert!(
        lines[2].style.add_modifier.contains(Modifier::REVERSED),
        "the selected row is marked"
    );
}

#[test]
fn a_cycle_root_names_what_it_waits_for() {
    let mut g = graph();
    g.edges = vec![
        GraphEdge {
            task: "101".into(),
            blocked_by: "102".into(),
        },
        GraphEdge {
            task: "102".into(),
            blocked_by: "101".into(),
        },
    ];
    g.last_messages.clear();
    g.schedule.nodes.clear();
    let (lines, _) = super::lines(&g, &tree(&g), 1, WIDTH);
    assert_eq!(
        texts(&lines),
        [
            "  #103 Third, waiting for both · backlog",
            "▸ #101 First · waiting on you",
            "      waits for #102",
            "  └ #102 Second · backlog",
        ]
    );
}

#[test]
fn a_long_title_is_clipped_to_keep_its_status() {
    let g = graph();
    let (lines, _) = super::lines(&g, &tree(&g), 0, 26);
    assert_eq!(lines[0].to_string(), "▸ #101 F… · waiting on you");
    assert!(lines.iter().all(|l| l.width() <= 26), "{lines:?}");
}

#[test]
fn no_subtask_says_so() {
    let mut g = graph();
    g.subtasks.clear();
    let (lines, selected) = super::lines(&g, &[], 0, WIDTH);
    assert_eq!(texts(&lines), ["No subtasks."]);
    assert_eq!(selected, None);
}

/// The rows view draws, width by height.
fn drawn(v: &GraphView, width: u16, height: u16) -> Vec<String> {
    let mut term = Terminal::new(TestBackend::new(width, height)).unwrap();
    term.draw(|f| draw(f, f.area(), v)).unwrap();
    let buf = term.backend().buffer().clone();
    (0..buf.area.height)
        .map(|y| {
            (0..buf.area.width)
                .map(|x| buf[(x, y)].symbol())
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect()
}

#[test]
fn the_view_says_it_reads_then_why_it_could_not_then_draws_the_tree() {
    let mut v = GraphView::default();
    let rows = drawn(&v, 50, 4);
    assert_eq!(
        rows[0],
        "┌ Subtasks ──────────────────────────────────────┐"
    );
    assert_eq!(
        rows[1],
        "│Reading the subtasks…                           │"
    );
    v.error = Some("reset".into());
    assert_eq!(
        drawn(&v, 60, 4)[1],
        "│Cannot read the subtasks: reset. r reads again.           │"
    );
    let g = graph();
    v.nodes = tree(&g);
    v.graph = Some(g);
    v.error = None;
    let rows = drawn(&v, 60, 8);
    assert!(
        rows[0].starts_with("┌ Subtasks of #100 · 3 · one at a time "),
        "{rows:#?}"
    );
    assert!(rows[1].starts_with("│▸ #101 First"), "{rows:#?}");
}

#[test]
fn a_failed_read_over_a_read_tree_is_told_above_it() {
    let g = graph();
    let v = GraphView {
        nodes: tree(&g),
        graph: Some(g),
        error: Some("reset".into()),
        ..GraphView::default()
    };
    let rows = drawn(&v, 60, 8);
    assert!(
        rows[0].starts_with("┌ Subtasks of #100 · 3 · one at a time "),
        "{rows:#?}"
    );
    assert_eq!(
        rows[1],
        "│Cannot read the subtasks: reset. r reads again.           │"
    );
    assert!(rows[2].starts_with("│▸ #101 First"), "{rows:#?}");
}

#[test]
fn the_selected_subtask_is_kept_in_view() {
    let g = graph();
    let v = GraphView {
        nodes: tree(&g),
        selected: 2,
        graph: Some(g),
        ..GraphView::default()
    };
    let rows = drawn(&v, 60, 4);
    assert!(
        rows.iter()
            .any(|r| r.contains("▸ └ #103 Third, waiting for both")),
        "{rows:#?}"
    );
}

#[test]
fn a_parallel_chain_says_so() {
    let mut g = graph();
    g.schedule.parallel = true;
    assert_eq!(title(&g), " Subtasks of #100 · 3 · side by side ");
}

#[test]
fn a_task_page_with_its_tree_open_draws_the_tree_in_place_of_its_panes() {
    let mut a = crate::fixtures::on_task(&["ASK"]);
    let g = graph();
    a.task.as_mut().unwrap().graph = Some(Box::new(GraphView {
        nodes: tree(&g),
        graph: Some(g),
        ..GraphView::default()
    }));
    let mut term = Terminal::new(TestBackend::new(140, 12)).unwrap();
    let mut cache = crate::ui::Cache::default();
    term.draw(|f| crate::ui::task::draw(f, f.area(), a.task.as_ref(), &mut cache))
        .unwrap();
    let buf = term.backend().buffer().clone();
    let rows: Vec<String> = (0..buf.area.height)
        .map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect())
        .collect();
    assert!(rows[0].starts_with("#151 Rust TUI"), "{rows:#?}");
    assert!(rows[2].starts_with("┌ Subtasks of #100 "), "{rows:#?}");
    assert!(rows[3].starts_with("│▸ #101 First"), "{rows:#?}");
    assert!(
        !rows
            .iter()
            .any(|r| r.contains("Thread") || r.contains("Details")),
        "{rows:#?}"
    );
}
