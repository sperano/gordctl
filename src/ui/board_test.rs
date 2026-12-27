use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;

use super::*;
use crate::api::model::{Board, BoardColumn, BoardLane, TaskTag};
use crate::app::rows::board_rows;
use crate::app::{App, Screen};
use crate::fixtures::{app, summary};

const HEIGHT: u16 = crate::ui::MIN_HEIGHT;
/// The smallest terminal, wide enough for the board's three columns.
const WIDE: u16 = crate::ui::MIN_WIDTH;
/// The columns of `one_cell_short_of_the_columns_draws_one_list`: more
/// than the smallest terminal holds side by side.
const MANY: u16 = 5;

fn buffer(a: &App, width: u16) -> Buffer {
    let mut t = Terminal::new(TestBackend::new(width, HEIGHT)).unwrap();
    t.draw(|f| crate::ui::draw(f, a, true, &mut crate::ui::Cache::default()))
        .unwrap();
    t.backend().buffer().clone()
}

fn rows(buf: &Buffer) -> Vec<String> {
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

fn has(rows: &[String], want: &str) -> bool {
    rows.iter().any(|r| r.contains(want))
}

fn card() -> TaskSummary {
    let mut t = summary("12", "Fix the board");
    t.priority = Some("HIGH".into());
    t.open_blockers = 2;
    t.tags = vec![
        TaskTag {
            name: "ui".into(),
            color: "#ff0000".into(),
        },
        TaskTag {
            name: "tui".into(),
            color: String::new(),
        },
    ];
    t
}

/// The board of needs approval (11), backlog (12, the card) and running
/// (13), read.
fn on_board() -> App {
    let mut a = app();
    a.screen = Screen::Board;
    let col = |status: &str, total, t: TaskSummary| BoardColumn {
        status: status.into(),
        total,
        tasks: vec![t],
    };
    let board = Board {
        project: None,
        columns: vec![
            col("BACKLOG", 250, card()),
            col("RUNNING", 1, summary("13", "Run it")),
        ],
        needs_approval: BoardLane {
            total: 1,
            tasks: vec![summary("11", "Approve me")],
        },
    };
    a.board.rows.replace(board_rows(&board));
    a
}

#[test]
fn a_wide_screen_draws_the_columns_side_by_side() {
    let a = on_board();
    let shown = rows(&buffer(&a, WIDE));
    assert!(a.board.columns.get());
    assert!(has(&shown, "┌ Needs approval (1) "), "{shown:#?}");
    let heads = shown.iter().find(|r| r.contains("Needs approval")).unwrap();
    assert!(
        heads.contains("┌ backlog (250) ") && heads.contains("┌ running (1) "),
        "on one row: {heads}"
    );
    assert!(has(&shown, "│#12 Fix the board"), "{shown:#?}");
    assert!(has(&shown, "│claude-opus · gordon"), "{shown:#?}");
    assert!(has(&shown, "│high · blocked by 2"), "{shown:#?}");
    assert!(has(&shown, "│[ui] [tui]"), "{shown:#?}");
    assert!(has(&shown, "│#13 Run it"));
}

#[test]
fn one_cell_short_of_the_columns_draws_one_list() {
    let mut a = on_board();
    let mut rows_shown = a.board.rows.rows.clone();
    rows_shown.push(Row::Header("done".into(), 1));
    rows_shown.push(Row::Task(summary("14", "Done")));
    rows_shown.push(Row::Header("failed".into(), 1));
    rows_shown.push(Row::Task(summary("15", "Failed")));
    a.board.rows.replace(rows_shown);
    let width = MANY * COLUMN_MIN_WIDTH + BORDERS;
    assert!(
        width > WIDE,
        "the columns need more than the smallest terminal"
    );
    let shown = rows(&buffer(&a, width - 1));
    assert!(!a.board.columns.get());
    assert!(has(&shown, "Needs approval (1)"), "{shown:#?}");
    assert!(
        has(
            &shown,
            "Fix the board  waiting on you · do · claude-opus · high · blocked by 2 · [ui] [tui]"
        ),
        "{shown:#?}"
    );
}

#[test]
fn an_empty_board_is_one_list_saying_so() {
    let mut a = app();
    a.screen = Screen::Board;
    let shown = rows(&buffer(&a, WIDE));
    assert!(!a.board.columns.get());
    assert!(has(&shown, "Nothing here."));
}

#[test]
fn one_projects_board_leaves_the_project_off_its_cards() {
    let mut a = on_board();
    a.board.project = Some("gordon".into());
    let shown = rows(&buffer(&a, WIDE));
    assert!(has(&shown, "││claude-opus  "), "{shown:#?}");
    assert!(!has(&shown, "claude-opus · gordon"), "{shown:#?}");
}

/// The cell of buf where want starts.
fn find(buf: &Buffer, want: &str) -> (u16, u16) {
    let rows = rows(buf);
    for (y, r) in rows.iter().enumerate() {
        if let Some(byte) = r.find(want) {
            let x = r[..byte].chars().count();
            return (u16::try_from(x).unwrap(), u16::try_from(y).unwrap());
        }
    }
    panic!("no {want} in {rows:#?}")
}

#[test]
fn the_selected_card_is_reversed_in_its_column_and_tags_take_their_colour() {
    let a = on_board();
    let buf = buffer(&a, WIDE);
    let (x, y) = find(&buf, "#11 Approve me");
    assert!(buf[(x, y)].modifier.contains(Modifier::REVERSED));
    assert!(
        buf[(x, y)].modifier.contains(Modifier::BOLD),
        "titles are bold"
    );
    let (x, y) = find(&buf, "#12 Fix the board");
    assert!(!buf[(x, y)].modifier.contains(Modifier::REVERSED));
    let (x, y) = find(&buf, "[ui]");
    assert_eq!(buf[(x, y)].fg, Color::Rgb(255, 0, 0));
    let (x, y) = find(&buf, "[tui]");
    assert_eq!(buf[(x, y)].fg, Color::Reset, "no colour: the default");
    let (x, y) = find(&buf, "blocked by 2");
    assert_eq!(buf[(x, y)].fg, Color::Red);
}

#[test]
fn priorities_are_styled_by_weight() {
    let styled = |p: &str| {
        let mut t = summary("1", "t");
        t.priority = Some(p.into());
        let s = priority(&t).unwrap();
        (s.content.to_string(), s.style)
    };
    assert_eq!(
        styled("URGENT"),
        ("urgent".into(), Style::new().red().bold())
    );
    assert_eq!(styled("HIGH"), ("high".into(), Style::new().yellow()));
    assert_eq!(styled("NORMAL"), ("normal".into(), Style::new()));
    assert_eq!(styled("LOW"), ("low".into(), Style::new().dim()));
    assert_eq!(priority(&summary("1", "t")), None);
    assert_eq!(blockers(&summary("1", "t")), None);
}

#[test]
fn only_a_six_digit_hex_is_a_colour() {
    assert_eq!(rgb("#0a10ff"), Some(Color::Rgb(10, 16, 255)));
    assert_eq!(rgb("0a10ff"), None);
    assert_eq!(rgb("#0a10f"), None);
    assert_eq!(rgb("#0a10fg"), None);
    assert_eq!(rgb("#ééé"), None);
    assert_eq!(rgb(""), None);
}
