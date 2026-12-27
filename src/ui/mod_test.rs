use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::layout::Position;
use ratatui::style::{Color, Modifier};
use serde_json::json;

use super::*;
use crate::api::ApiError;
use crate::api::model::Notifications;
use crate::api::model::{Draft, Inbox, PullRequest, RunEventData};
use crate::app::notice::Level;
use crate::app::{Msg, Screen};
use crate::fixtures::{
    app, drawn, entry, notice_timer, notification, notifications, on_task, summary,
};
use crate::stream::{Event, Status, Update};

const WIDTH: u16 = MIN_WIDTH;
const HEIGHT: u16 = MIN_HEIGHT;

/// The screen app draws, one string per row, trailing blanks trimmed.
fn screen(app: &App) -> Vec<String> {
    let mut t = Terminal::new(TestBackend::new(WIDTH, HEIGHT)).unwrap();
    t.draw(|f| draw(f, app, true, &mut Cache::default()))
        .unwrap();
    let buf = t.backend().buffer();
    (0..HEIGHT)
        .map(|y| {
            (0..WIDTH)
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

#[test]
fn inbox_lists_its_sections_and_the_tab_bar_names_the_host() {
    let mut a = app();
    let mut b = summary("12", "Fix the board");
    b.status = "REVIEW".into();
    a.update(Msg::Inbox(
        1,
        Ok(Inbox {
            waiting_on_you: vec![summary("11", "Rust TUI")],
            awaiting_approval: vec![],
            ready_to_merge: vec![],
            review: vec![b],
        }),
    ));
    assert_eq!(
        drawn(&a, WIDTH, HEIGHT)[0],
        " Gordon · gordon.example  [1] Inbox [2] Board [3] Chats [4] Notifications [/] Search [5] Builds [6] Pods [7] Limits"
    );
    let rows = screen(&a);
    assert!(has(&rows, "Waiting on you (1)"), "{rows:#?}");
    assert!(
        has(
            &rows,
            "#11    gordon         Rust TUI  waiting on you · do · claude-opus"
        ),
        "{rows:#?}"
    );
    assert!(has(&rows, "In review (1)"));
    assert!(has(&rows, "Fix the board  review · do"));
    assert!(
        rows[HEIGHT as usize - 1]
            .starts_with("Enter open · x commands · f filter · / search · ? help · q quit")
    );
}

#[test]
fn an_empty_list_says_so_and_an_error_shows_in_the_status_line() {
    let mut a = app();
    a.update(Msg::Inbox(
        1,
        Err(ApiError::Unauthorized(
            "missing, invalid, expired or revoked API token".into(),
        )),
    ));
    let rows = screen(&a);
    assert!(has(&rows, "Nothing here."));
    let last = &rows[HEIGHT as usize - 1];
    assert_eq!(
        last,
        "✗ Gordon refused the API token: missing, invalid, expired or revoked API token"
    );
    notice_timer(&mut a); // the error had its minimum
    a.tell(Level::Success, "ask sent");
    assert_eq!(
        screen(&a)[HEIGHT as usize - 1],
        "✓ ask sent - Enter open · x commands · f filter · / search · ? help · q quit"
    );
}

#[test]
fn a_status_wider_than_the_line_is_cut_without_the_keys() {
    let mut a = app();
    a.tell(Level::Info, "x".repeat(usize::from(WIDTH) + 20));
    let want = format!("• {}…", "x".repeat(usize::from(WIDTH) - 3));
    assert_eq!(screen(&a)[HEIGHT as usize - 1], want);
}

#[test]
fn board_and_chats_titles() {
    let mut a = app();
    a.screen = Screen::Board;
    assert!(has(&screen(&a), "Board · every project"));
    a.board.project = Some("puckdb".into());
    assert!(has(&screen(&a), "Board · puckdb"));
    a.screen = Screen::Chats;
    a.chats.projects = vec!["gordon".into()];
    let rows = screen(&a);
    assert!(has(&rows, "Global chat"));
    assert!(has(&rows, "gordon chat"));
}

#[test]
fn a_task_not_read_yet_says_so() {
    let mut a = app();
    a.open_task("77".into());
    assert!(has(&screen(&a), "Reading task 77…"));
}

#[test]
fn a_task_that_is_gone_says_so_instead_of_reading() {
    let mut a = app();
    a.open_task("404".into());
    a.update(Msg::Task(1, Ok(None)));
    let rows = screen(&a);
    assert!(has(&rows, "No task 404. Esc goes back."), "{rows:#?}");
    assert!(!has(&rows, "Reading task"), "{rows:#?}");
}

/// The thread of on_task is six lines (the description's three, the
/// entry's three); each added entry is three more. The pane shows the
/// screen's rows less the tab bar, the status line, the two-row header
/// and its borders.
#[test]
fn drawing_records_how_far_the_thread_scrolls() {
    const ENTRIES: usize = 30;
    const LINES: usize = 6 + 3 * ENTRIES;
    const PANE_ROWS: usize = HEIGHT as usize - 1 - 1 - 2 - 2;
    let mut a = on_task(&["ASK"]);
    screen(&a);
    assert_eq!(a.task.as_ref().unwrap().thread_max.get(), 0, "it fits");
    let t = a.task.as_mut().unwrap();
    for i in 0..ENTRIES {
        t.apply(Event::Entry(entry(&format!("e{i}"), "comment", "e", None)));
    }
    screen(&a);
    assert_eq!(a.task.as_ref().unwrap().thread_max.get(), LINES - PANE_ROWS);
}

#[test]
fn task_page_shows_header_thread_drafts_and_the_live_run() {
    let mut a = on_task(&["ASK", "DO"]);
    {
        let t = a.task.as_mut().unwrap();
        t.task.as_mut().unwrap().pull_requests = vec![PullRequest {
            repository: "sperano/gordon".into(),
            number: 370,
            url: String::new(),
        }];
        let mut reply = entry("8", "agent_reply", "It streams.", Some("ask/s/1"));
        reply.author = "claude".into();
        t.apply(Event::Entry(reply));
        t.apply(Event::Draft(Draft {
            key: "ask/s/2".into(),
            author: "claude".into(),
            body: "Half an ans".into(),
            at: "2026-12-23T10:05:00Z".into(),
        }));
        t.apply(Event::Run(crate::fixtures::stream("u", "task-151", "")));
        t.apply(Event::RunEvent(RunEventData { task_uid: "u".into(), pos: "1".into(), event: json!({"kind": "tool_call", "toolCall": {"name": "Bash", "inputText": "cargo test"}}) }));
    }
    a.update(Msg::Stream(1, Update::Status(Status::Open)));
    let rows = screen(&a);
    assert_eq!(rows[1], "#151 Rust TUI");
    assert_eq!(
        rows[2],
        "gordon · running · do · claude-opus · sperano/gordon#370 · live"
    );
    assert!(
        has(&rows, "2026-12-23 10:00 claude · agent_reply"),
        "{rows:#?}"
    );
    assert!(has(&rows, "  It streams."));
    assert!(has(&rows, "2026-12-23 10:05 claude (writing…)"));
    assert!(has(&rows, "Run task-151 · live"), "{rows:#?}");
    assert!(has(&rows, "▸ Bash: cargo test"));
    assert!(
        rows[HEIGHT as usize - 1]
            .starts_with("a reply · x commands · Tab pane · R runs · Esc back")
    );
    a.task.as_mut().unwrap().thread_scroll = 100;
    let rows = screen(&a);
    assert!(has(&rows, "│Description"), "scrolled to the top: {rows:#?}");
    assert!(has(&rows, "  GraphQL for views"));
}

/// The screen app draws on a fresh terminal, and where the terminal's
/// cursor is left: (0, 0) unless the view placed it.
fn screen_and_cursor(app: &App) -> (Vec<String>, Position) {
    let mut t = Terminal::new(TestBackend::new(WIDTH, HEIGHT)).unwrap();
    t.draw(|f| draw(f, app, true, &mut Cache::default()))
        .unwrap();
    (screen(app), t.get_cursor_position().unwrap())
}

/// on_task's page with its reply box open on text, keys pressed in it.
fn replying(text: &str, keys: &[KeyEvent]) -> App {
    let mut a = on_task(&["ASK", "DO"]);
    let t = a.task.as_mut().unwrap();
    t.open_compose("k".into(), None);
    let input = &mut t.compose.as_mut().unwrap().input;
    input.set_text(text);
    for k in keys {
        input.key(*k);
    }
    a
}

/// The box's text row the cursor is on when it has one row of text: the
/// last above the bottom border and the status line.
const LAST_TEXT_ROW: u16 = HEIGHT - 3;

#[test]
fn the_reply_box_names_its_mode_and_places_the_terminal_cursor() {
    let mut a = replying("why", &[]);
    let (rows, cursor) = screen_and_cursor(&a);
    assert!(has(&rows, " ask (Tab: mode, Ctrl+G: editor) "), "{rows:#?}");
    assert!(rows[usize::from(LAST_TEXT_ROW)].starts_with("│why "));
    assert_eq!(cursor, Position::new(4, LAST_TEXT_ROW), "after 'why'");
    assert!(
        rows[HEIGHT as usize - 1]
            .starts_with("Enter send · Tab mode · Alt+Enter new line · Ctrl+g editor · Esc close")
    );
    a.task.as_mut().unwrap().compose.as_mut().unwrap().sending = true;
    let (rows, cursor) = screen_and_cursor(&a);
    assert!(has(&rows, " ask · sending… (Tab: mode, Ctrl+G: editor) "));
    assert_eq!(cursor, Position::new(0, 0), "no cursor while sending");
}

#[test]
fn the_cursor_counts_cells_past_wide_characters() {
    let left = KeyEvent::new(KeyCode::Left, KeyModifiers::NONE);
    let a = replying("字字ab", &[left, left, left]);
    let (rows, cursor) = screen_and_cursor(&a);
    // The buffer holds a wide character's second cell as a blank.
    assert!(rows[usize::from(LAST_TEXT_ROW)].starts_with("│字 字 ab "));
    assert_eq!(
        cursor,
        Position::new(3, LAST_TEXT_ROW),
        "after one wide character"
    );
}

#[test]
fn a_long_reply_shows_the_rows_around_its_cursor() {
    let text = "first ".to_string() + &"word ".repeat(200) + "newest";
    let a = replying(&text, &[]);
    let (rows, cursor) = screen_and_cursor(&a);
    assert!(has(&rows, "newest"), "{rows:#?}");
    assert!(!has(&rows, "first"), "{rows:#?}");
    assert_eq!(
        cursor.y, LAST_TEXT_ROW,
        "the cursor's row is the last shown"
    );
    let home = KeyEvent::new(KeyCode::Home, KeyModifiers::CONTROL);
    let a = replying(&text, &[home]);
    let (rows, cursor) = screen_and_cursor(&a);
    assert!(has(&rows, "│first word"), "{rows:#?}");
    assert!(!has(&rows, "newest"), "{rows:#?}");
    let first_text_row = LAST_TEXT_ROW + 1 - task::COMPOSE_ROWS;
    assert_eq!(cursor, Position::new(1, first_text_row));
}

#[test]
fn stream_states_read_as_words() {
    use super::task::stream_label;
    use std::time::Duration;
    assert_eq!(stream_label(None), "connecting");
    assert_eq!(stream_label(Some(&Status::Open)), "live");
    let r = Status::Retrying {
        wait: Duration::from_secs(6),
        reason: "the stream closed".into(),
    };
    assert_eq!(
        stream_label(Some(&r)),
        "reconnecting in 6s (the stream closed)"
    );
    assert_eq!(
        stream_label(Some(&Status::Stopped("the task is gone".into()))),
        "stopped: the task is gone"
    );
}

#[test]
fn the_tab_bar_counts_the_unread_once_read_and_keeps_it_beside_a_long_host() {
    let mut a = app();
    assert!(
        screen(&a)[0].ends_with("[4] Notifications [/] Search [5] Builds [6] Pods [7] Limits"),
        "not read yet"
    );
    let list = Notifications {
        unread: 73,
        items: vec![notification("40", "151")],
    };
    a.update(Msg::Notifications(1, Ok(list)));
    assert_eq!(unread_tab_style(&a), (Color::Yellow, true), "some unread");
    assert_eq!(
        screen(&a)[0],
        " Gordon · gordon.example  [1] Inbox [2] Board [3] Chats [4] Notifications (73) [/] Search [5] Builds [6] Pods [7] Limits"
    );
    a.host = "h".repeat(usize::from(WIDTH));
    let top = &drawn(&a, WIDTH, HEIGHT)[0];
    assert!(
        top.ends_with("[3] Chats [4] Notifications (73) [/] Search [5] Builds [6] Pods [7] Limits"),
        "{top}"
    );
    assert_eq!(top.chars().count(), usize::from(WIDTH), "{top}");
    assert!(top.starts_with(" Gordon · hhh"), "{top}");
    assert!(top.contains("h… "), "{top}");
    a.screen = Screen::Task;
    assert!(
        screen(&a)[0].ends_with("[4] Notifications (73) [/] Search [5] Builds [6] Pods [7] Limits"),
        "every screen"
    );
}

#[test]
fn the_unread_count_is_spelled_out_up_to_99() {
    assert_eq!(unread_label(99), "99");
    assert_eq!(unread_label(100), "99+");
}

/// The foreground of the notifications tab's first cell and whether it
/// is bold.
fn unread_tab_style(app: &App) -> (Color, bool) {
    let mut t = Terminal::new(TestBackend::new(WIDTH, HEIGHT)).unwrap();
    t.draw(|f| draw(f, app, true, &mut Cache::default()))
        .unwrap();
    let row = screen(app).remove(0);
    let at = row.find("[4]").expect("the notifications tab");
    let x = u16::try_from(row[..at].chars().count()).unwrap();
    let cell = &t.backend().buffer()[(x, 0)];
    (cell.fg, cell.modifier.contains(Modifier::BOLD))
}

#[test]
fn the_tab_is_plain_with_nothing_unread() {
    let mut a = app();
    a.update(Msg::Notifications(1, Ok(notifications(vec![]))));
    assert!(
        screen(&a)[0].ends_with("[4] Notifications (0) [/] Search [5] Builds [6] Pods [7] Limits")
    );
    assert_eq!(unread_tab_style(&a), (Color::Reset, false));
}

#[test]
fn a_failed_read_is_told_on_an_empty_notifications_screen() {
    let mut a = app();
    a.screen = Screen::Notifications;
    a.update(Msg::Notifications(
        1,
        Err(ApiError::Unavailable("busy".into())),
    ));
    let rows = screen(&a);
    assert!(
        has(
            &rows,
            "Could not read the notifications; read again at the next refresh."
        ),
        "{rows:#?}"
    );
    assert!(!has(&rows, "Reading…"));
}

#[test]
fn the_notifications_screen_lists_them_in_the_order_read() {
    let mut a = app();
    a.screen = Screen::Notifications;
    assert!(has(&screen(&a), "Reading…"));
    a.update(Msg::Notifications(1, Ok(notifications(vec![]))));
    let rows = screen(&a);
    assert!(has(&rows, "Notifications · 0 unread"), "{rows:#?}");
    assert!(has(&rows, "Nothing unread."));
    let mut ready = notification("41", "12");
    ready.kind = "READY_TO_MERGE".into();
    a.update(Msg::Refresh);
    a.update(Msg::Notifications(
        2,
        Ok(notifications(vec![ready, notification("40", "11")])),
    ));
    let rows = screen(&a);
    assert!(has(&rows, "Notifications · 2 unread"), "{rows:#?}");
    assert!(
        has(
            &rows,
            "#12    gordon         ready to merge Task 12  2026-12-23 10:00"
        ),
        "{rows:#?}"
    );
    let row_of = |want: &str| rows.iter().position(|r| r.contains(want)).unwrap();
    assert!(
        row_of("#12 ") < row_of("#11 "),
        "Gordon's newest first: {rows:#?}"
    );
    assert!(has(&rows, "#11    gordon         waiting on you Task 11"));
    assert!(
        rows[HEIGHT as usize - 1].starts_with("Enter open · m mark all read · / search · ? help"),
        "{}",
        rows[HEIGHT as usize - 1]
    );
}

#[test]
fn the_run_pane_expands_to_the_page_and_shows_its_search_box_and_keys() {
    let mut a = on_task(&["ASK"]);
    let t = a.task.as_mut().unwrap();
    t.apply(Event::Run(crate::fixtures::stream("u", "task-151", "")));
    t.apply(Event::RunEvent(RunEventData {
        task_uid: "u".into(),
        pos: "1".into(),
        event: crate::fixtures::raw_event("cloning"),
    }));
    t.focus = crate::app::thread::Focus::Run;
    let rows = screen(&a);
    assert!(has(&rows, "┌ Thread "), "both panes: {rows:#?}");
    assert!(
        rows[HEIGHT as usize - 1].contains("o fold tools · f full screen · / search"),
        "{}",
        rows[HEIGHT as usize - 1]
    );
    let t = a.task.as_mut().unwrap();
    t.expanded = true;
    t.search = Some("clo".into());
    let rows = screen(&a);
    assert!(!has(&rows, "Thread"), "the run pane alone: {rows:#?}");
    assert!(
        rows[3].starts_with("┌ Run task-151 · live · following"),
        "{rows:#?}"
    );
    assert!(has(&rows, "│cloning"));
    assert!(has(&rows, "│/clo▏"));
    assert!(rows[HEIGHT as usize - 1].starts_with("Enter search · Esc close"));
}

fn filtered_inbox() -> App {
    let mut a = app();
    let mut other = summary("12", "Fix the board");
    other.project = "puckdb".into();
    a.update(Msg::Inbox(
        1,
        Ok(Inbox {
            waiting_on_you: vec![summary("11", "Rust TUI"), other],
            awaiting_approval: vec![],
            ready_to_merge: vec![],
            review: vec![],
        }),
    ));
    a
}

#[test]
fn a_filter_being_edited_shows_its_line_or_its_syntax_in_the_title() {
    let mut a = filtered_inbox();
    a.edit_filter();
    assert!(
        has(
            &screen(&a),
            "Inbox · filter: ▏ (words +project @agent #tag status:review)"
        ),
        "{:#?}",
        screen(&a)
    );
    a.set_filter("+gor".into());
    assert!(has(&screen(&a), "Inbox · filter: +gor▏ · 0 of 2 loaded"));
    a.set_filter("+".into());
    let rows = screen(&a);
    assert!(has(&rows, "┌ Inbox · filter: +▏ ─"), "{rows:#?}");
    assert!(has(&rows, "Enter keep · Esc cancel"), "{rows:#?}");
}

#[test]
fn an_active_filter_says_so_with_its_counts_and_an_emptied_list_why() {
    let mut a = filtered_inbox();
    a.set_filter(" +gordon ".into());
    let rows = screen(&a);
    assert!(
        has(&rows, "Inbox · filter: +gordon · 1 of 2 loaded"),
        "{rows:#?}"
    );
    assert!(has(&rows, "Waiting on you (1)"), "{rows:#?}");
    a.set_filter("zzz".into());
    assert!(has(&screen(&a), "No task loaded matches the filter."));
    a.set_filter(String::new());
    let rows = screen(&a);
    assert!(has(&rows, "┌ Inbox ─"), "{rows:#?}");
    assert!(has(&rows, "Waiting on you (2)"), "{rows:#?}");
}

#[test]
fn the_board_title_names_its_filter_and_a_row_its_tags() {
    let mut a = app();
    a.show(Screen::Board);
    let mut t = summary("11", "Rust TUI");
    t.tags = vec![crate::api::model::TaskTag {
        name: "ui".into(),
        color: String::new(),
    }];
    let n = match a.load_board() {
        crate::app::Effect::LoadBoard(_, n) => n,
        other => panic!("{other:?}"),
    };
    a.update(Msg::Board(
        n,
        Ok(crate::api::model::Board {
            project: None,
            columns: vec![crate::api::model::BoardColumn {
                status: "BACKLOG".into(),
                total: 1,
                tasks: vec![t],
            }],
            needs_approval: crate::api::model::BoardLane {
                total: 0,
                tasks: vec![],
            },
        }),
    ));
    a.set_filter("#ui".into());
    let rows = screen(&a);
    assert!(
        has(&rows, "Board · every project · filter: #ui · 1 of 1 loaded"),
        "{rows:#?}"
    );
    assert!(has(&rows, "[ui]"), "{rows:#?}");
}

#[test]
fn the_search_screen_draws_and_its_tab_is_marked() {
    let mut a = app();
    a.open_search();
    let rows = screen(&a);
    assert!(has(&rows, "│› ▏"), "{rows:#?}");
    assert!(has(&rows, "Enter open · Esc back"), "{rows:#?}");
}
