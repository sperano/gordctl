use super::*;
use crate::api::model::{BoardColumn, BoardLane};
use crate::fixtures::summary;

fn inbox() -> Inbox {
    Inbox {
        waiting_on_you: vec![summary("1", "a"), summary("2", "b")],
        awaiting_approval: vec![],
        ready_to_merge: vec![summary("3", "c")],
        review: vec![],
    }
}

#[test]
fn inbox_sections_leave_out_the_empty_ones() {
    let rows = inbox_rows(&inbox());
    assert_eq!(
        rows,
        vec![
            Row::Header("Waiting on you".into(), 2),
            Row::Task(summary("1", "a")),
            Row::Task(summary("2", "b")),
            Row::Header("Ready to merge".into(), 1),
            Row::Task(summary("3", "c")),
        ]
    );
}

#[test]
fn board_puts_approval_first_and_counts_the_totals() {
    let board = Board {
        project: None,
        columns: vec![
            BoardColumn {
                status: "BACKLOG".into(),
                total: 250,
                tasks: vec![summary("5", "e")],
            },
            BoardColumn {
                status: "WAITING_ON_YOU".into(),
                total: 0,
                tasks: vec![],
            },
        ],
        needs_approval: BoardLane {
            total: 1,
            tasks: vec![summary("4", "d")],
        },
    };
    assert_eq!(
        board_rows(&board),
        vec![
            Row::Header("Needs approval".into(), 1),
            Row::Task(summary("4", "d")),
            Row::Header("backlog".into(), 250),
            Row::Task(summary("5", "e")),
        ]
    );
}

#[test]
fn selection_skips_headers_and_stops_at_the_ends() {
    let mut r = Rows::default();
    r.replace(inbox_rows(&inbox()));
    assert_eq!(r.task().map(|t| t.id.as_str()), Some("1"));
    r.step(1);
    r.step(1);
    assert_eq!(r.task().map(|t| t.id.as_str()), Some("3"));
    r.step(5);
    assert_eq!(r.task().map(|t| t.id.as_str()), Some("3"));
    r.step(-10);
    assert_eq!(r.task().map(|t| t.id.as_str()), Some("1"));
    r.jump(true);
    assert_eq!(r.task().map(|t| t.id.as_str()), Some("3"));
    r.jump(false);
    assert_eq!(r.task().map(|t| t.id.as_str()), Some("1"));
}

#[test]
fn replace_keeps_the_selected_task_when_still_listed() {
    let mut r = Rows::default();
    r.replace(inbox_rows(&inbox()));
    r.step(1);
    let mut moved = inbox();
    moved.waiting_on_you.remove(0);
    r.replace(inbox_rows(&moved));
    assert_eq!(r.task().map(|t| t.id.as_str()), Some("2"));
    r.replace(vec![
        Row::Header("x".into(), 0),
        Row::Task(summary("9", "z")),
    ]);
    assert_eq!(r.task().map(|t| t.id.as_str()), Some("9"));
    r.replace(vec![]);
    assert_eq!(r.task(), None);
    r.step(1);
    assert_eq!(r.selected, None);
}

#[test]
fn status_reads_as_words() {
    assert_eq!(status_label("WAITING_ON_YOU"), "waiting on you");
}

/// Three sections: a (1, 2, 3), b (4), c (5, 6).
fn three() -> Rows {
    let mut r = Rows::default();
    r.replace(vec![
        Row::Header("a".into(), 3),
        Row::Task(summary("1", "x")),
        Row::Task(summary("2", "x")),
        Row::Task(summary("3", "x")),
        Row::Header("empty".into(), 0),
        Row::Header("b".into(), 9),
        Row::Task(summary("4", "x")),
        Row::Header("c".into(), 2),
        Row::Task(summary("5", "x")),
        Row::Task(summary("6", "x")),
    ]);
    r
}

fn id(r: &Rows) -> Option<&str> {
    r.task().map(|t| t.id.as_str())
}

#[test]
fn sections_are_the_task_rows_under_each_header_but_the_empty_ones() {
    let r = three();
    assert_eq!(r.sections(), vec![1..4, 6..7, 8..10]);
    let headers: Vec<_> = r.sections().iter().map(|s| r.section_header(s)).collect();
    assert_eq!(headers, [Some(("a", 3)), Some(("b", 9)), Some(("c", 2))]);
    let mut bare = Rows::default();
    bare.replace(vec![Row::Task(summary("1", "x"))]);
    assert_eq!(bare.sections(), vec![0..1]);
    assert_eq!(bare.section_header(&(0..1)), None);
}

#[test]
fn moving_within_a_section_stops_at_its_ends() {
    let mut r = three();
    r.step_within(1);
    r.step_within(5);
    assert_eq!(id(&r), Some("3"), "stops at the section's last task");
    assert_eq!(r.selected_place(), Some((0, 2)));
    r.step_within(-1);
    assert_eq!(id(&r), Some("2"));
    r.jump_within(false);
    assert_eq!(id(&r), Some("1"));
    r.jump_within(true);
    assert_eq!(id(&r), Some("3"));
}

#[test]
fn crossing_keeps_the_place_in_the_column_and_stops_at_the_ends() {
    let mut r = three();
    r.step_within(1);
    r.cross(1);
    assert_eq!(id(&r), Some("4"), "b holds one task");
    r.cross(1);
    assert_eq!(id(&r), Some("5"));
    r.cross(1);
    assert_eq!(id(&r), Some("5"), "c is the last section");
    r.step_within(1);
    r.cross(-2);
    assert_eq!(id(&r), Some("2"), "the second task again");
    r.cross(-1);
    assert_eq!(id(&r), Some("2"), "a is the first section");
}

#[test]
fn section_moves_on_no_task_select_nothing() {
    let mut r = Rows::default();
    r.cross(1);
    r.step_within(1);
    r.jump_within(true);
    assert_eq!(r.selected, None);
}

#[test]
fn a_task_gone_leaves_the_selection_at_its_place_in_its_section() {
    let mut r = three();
    r.cross(2);
    r.step_within(1);
    assert_eq!(id(&r), Some("6"));
    r.replace(vec![
        Row::Header("a".into(), 1),
        Row::Task(summary("1", "x")),
        Row::Header("c".into(), 1),
        Row::Task(summary("5", "x")),
    ]);
    assert_eq!(id(&r), Some("5"), "the nearest task left in c");
    r.replace(vec![
        Row::Header("a".into(), 1),
        Row::Task(summary("1", "x")),
        Row::Header("b".into(), 1),
        Row::Task(summary("7", "x")),
    ]);
    assert_eq!(id(&r), Some("1"), "c is gone: the first task");
}

#[test]
fn a_task_that_moved_section_keeps_the_selection() {
    let mut r = three();
    r.cross(1);
    r.replace(vec![
        Row::Header("a".into(), 1),
        Row::Task(summary("1", "x")),
        Row::Header("c".into(), 2),
        Row::Task(summary("5", "x")),
        Row::Task(summary("4", "x")),
    ]);
    assert_eq!((id(&r), r.selected_place()), (Some("4"), Some((1, 1))));
}
