use std::ffi::OsStr;

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier};

use crate::app::notice::Level;
use crate::app::picker::{Pick, Picker};
use crate::app::{App, Modal, Screen, keymap};
use crate::fixtures::{app, on_task};
use crate::ui::{MIN_HEIGHT, MIN_WIDTH, color_enabled, draw};

/// The buffer app draws on a width by height terminal.
fn buffer(app: &App, width: u16, height: u16, color: bool) -> Buffer {
    let mut t = Terminal::new(TestBackend::new(width, height)).unwrap();
    t.draw(|f| draw(f, app, color, &mut crate::ui::Cache::default()))
        .unwrap();
    t.backend().buffer().clone()
}

/// Its rows, trailing blanks trimmed.
fn rows(buf: &Buffer) -> Vec<String> {
    let a = buf.area;
    (0..a.height)
        .map(|y| {
            (0..a.width)
                .map(|x| buf[(x, y)].symbol())
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect()
}

/// The rows of app drawn at the smallest size.
fn smallest(app: &App) -> Vec<String> {
    rows(&buffer(app, MIN_WIDTH, MIN_HEIGHT, true))
}

fn has(rows: &[String], want: &str) -> bool {
    rows.iter().any(|r| r.contains(want))
}

#[test]
fn the_confirm_dialog_names_the_action_the_task_and_its_keys() {
    let mut a = on_task(&["ASK"]);
    crate::fixtures::confirming(&mut a);
    let shown = smallest(&a);
    assert!(has(&shown, " Confirm "), "{shown:#?}");
    assert!(has(&shown, "│Cancel the task's run?"), "{shown:#?}");
    assert!(has(&shown, "│#151 Rust TUI"));
    assert!(has(&shown, "│y/Enter yes · n/Esc no"));
    assert!(shown[usize::from(MIN_HEIGHT) - 1].starts_with("y yes · n no"));
}

fn with_picker(multi: bool, filter: &str) -> App {
    let mut a = app();
    a.screen = Screen::Board;
    let items = ["every project", "gordon", "puckdb"]
        .map(String::from)
        .to_vec();
    let mut p = Picker::new("Board project".into(), items, multi, 1, Pick::Project);
    p.filter = filter.into();
    if multi {
        p.toggle();
    }
    a.modal = Some(Modal::Picker(p));
    a
}

#[test]
fn the_picker_shows_its_filter_its_items_and_its_keys() {
    let shown = smallest(&with_picker(false, ""));
    assert!(has(&shown, " Board project "), "{shown:#?}");
    assert!(has(&shown, "│› ▏"));
    assert!(has(&shown, "│every project"));
    assert!(has(&shown, "│gordon"));
    assert!(
        has(
            &shown,
            " Enter choose · Esc cancel · Ctrl+f favourite · Ctrl+a archive ┘"
        ),
        "{shown:#?}"
    );
    assert!(!has(&shown, "Tab mark"), "one choice: no marking");
    let shown = smallest(&with_picker(true, ""));
    assert!(has(&shown, "│[x] gordon"), "{shown:#?}");
    assert!(has(&shown, "│[ ] puckdb"));
    assert!(
        has(
            &shown,
            " Enter choose · Esc cancel · Tab mark · Ctrl+f favourite · Ctrl+a archive "
        ),
        "{shown:#?}"
    );
    let mut noted = with_picker(false, "");
    if let Some(Modal::Picker(p)) = noted.modal.as_mut() {
        p.notes = vec![String::new(), "★ archived".into()];
    }
    let shown = smallest(&noted);
    assert!(has(&shown, "│gordon  ★ archived"), "{shown:#?}");
    let row = shown
        .iter()
        .find(|l| l.contains("│puckdb"))
        .expect("the puckdb row");
    assert_eq!(
        row.split('│')
            .find(|c| c.starts_with("puckdb"))
            .map(str::trim_end),
        Some("puckdb"),
        "no note past the notes: {shown:#?}"
    );
    let shown = smallest(&with_picker(false, "zz"));
    assert!(has(&shown, "│› zz▏"));
    assert!(has(&shown, "│No match."), "{shown:#?}");
}

#[test]
fn every_screen_fits_the_smallest_terminal() {
    let mut board = app();
    board.screen = Screen::Board;
    let mut search = app();
    search.open_search();
    assert_eq!(search.screen, Screen::Search);
    let mut screens = vec![app(), board, on_task(&["ASK"]), search];
    for screen in [
        Screen::Notifications,
        Screen::Builds,
        Screen::Pods,
        Screen::Limits,
    ] {
        let mut a = app();
        a.screen = screen;
        screens.push(a);
    }
    for a in screens {
        let shown = smallest(&a);
        assert_eq!(
            shown[0],
            " Gordon · gordon.example  [1] Inbox [2] Board [3] Chats [4] Notifications [/] Search [5] Builds [6] Pods [7] Limits"
        );
        let hints = keymap::hints(&keymap::active(&a));
        assert_eq!(shown[usize::from(MIN_HEIGHT) - 1], hints);
    }
}

#[test]
fn a_smaller_terminal_gets_a_message_instead_of_the_screens() {
    let a = on_task(&["ASK"]);
    for (w, h) in [(MIN_WIDTH - 1, MIN_HEIGHT), (MIN_WIDTH, MIN_HEIGHT - 1)] {
        let shown = rows(&buffer(&a, w, h, true));
        let text = shown.join(" ");
        assert!(
            text.contains(&format!(
                "gordctl needs a terminal of at least 120x30; this one is {w}x{h}."
            )),
            "{shown:#?}"
        );
        assert!(!has(&shown, "Rust TUI"));
    }
}

#[test]
fn the_notice_levels_are_told_apart_by_their_mark_and_colour() {
    for (level, mark, fg, bold) in [
        (Level::Info, "• ", Color::Blue, false),
        (Level::Success, "✓ ", Color::Green, false),
        (Level::Error, "✗ ", Color::Red, true),
    ] {
        let mut a = app();
        a.tell(level, "told");
        let buf = buffer(&a, MIN_WIDTH, MIN_HEIGHT, true);
        let shown = rows(&buf);
        let last = &shown[usize::from(MIN_HEIGHT) - 1];
        assert_eq!(
            last,
            &format!(
                "{mark}told - Enter open · x commands · f filter · / search · ? help · q quit"
            )
        );
        let first = &buf[(0, MIN_HEIGHT - 1)];
        assert_eq!(first.fg, fg, "{level:?}");
        assert_eq!(first.modifier.contains(Modifier::BOLD), bold, "{level:?}");
    }
}

fn colored(buf: &Buffer) -> bool {
    buf.content
        .iter()
        .any(|c| c.fg != Color::Reset || c.bg != Color::Reset)
}

#[test]
fn no_color_draws_without_colours_but_keeps_the_rest() {
    let mut a = on_task(&["ASK"]);
    a.tell(Level::Error, "refused");
    crate::fixtures::confirming(&mut a);
    assert!(colored(&buffer(&a, MIN_WIDTH, MIN_HEIGHT, true)));
    let plain = buffer(&a, MIN_WIDTH, MIN_HEIGHT, false);
    assert!(!colored(&plain));
    assert!(has(&rows(&plain), "Cancel the task's run?"));
    let bold = plain
        .content
        .iter()
        .any(|c| c.modifier.contains(Modifier::BOLD));
    assert!(bold, "bold stays");
}

#[test]
fn no_color_set_to_anything_but_empty_turns_colours_off() {
    assert!(color_enabled(None));
    assert!(color_enabled(Some(OsStr::new(""))));
    assert!(!color_enabled(Some(OsStr::new("1"))));
    assert!(!color_enabled(Some(OsStr::new("0"))));
}

/// Task 151's page with the date prompt holding text and error.
fn with_prompt(text: &str, error: Option<&str>) -> App {
    let mut a = on_task(&["ASK"]);
    let mut input = crate::app::input::TextInput::default();
    input.set_text(text);
    a.modal = Some(Modal::Prompt(crate::app::settings::Prompt {
        task: crate::app::outbox::Target {
            id: "151".into(),
            label: "#151 Rust TUI".into(),
        },
        input,
        error: error.map(str::to_owned),
    }));
    a
}

#[test]
fn the_date_prompt_shows_the_task_what_it_takes_its_line_and_keys() {
    let shown = smallest(&with_prompt("2027-01", None));
    assert!(has(&shown, " Snooze until "), "{shown:#?}");
    assert!(has(&shown, "│#151 Rust TUI"), "{shown:#?}");
    assert!(has(&shown, crate::app::settings::DATE_HINT), "{shown:#?}");
    assert!(has(&shown, "│> 2027-01"), "{shown:#?}");
    assert!(has(&shown, "│Enter snooze · Esc cancel"), "{shown:#?}");
    assert!(shown[usize::from(MIN_HEIGHT) - 1].starts_with("Enter snooze · Esc cancel"));
    let shown = smallest(&with_prompt("soon", Some("bad date")));
    assert!(has(&shown, "│bad date"), "{shown:#?}");
}

#[test]
fn the_date_prompt_puts_the_cursor_after_the_text() {
    let a = with_prompt("2027", None);
    let mut t = Terminal::new(TestBackend::new(MIN_WIDTH, MIN_HEIGHT)).unwrap();
    t.draw(|f| draw(f, &a, true, &mut crate::ui::Cache::default()))
        .unwrap();
    let buf = t.backend().buffer().clone();
    let pos = t.get_cursor_position().unwrap();
    let row = rows(&buf)[usize::from(pos.y)].clone();
    let before: String = row.chars().take(usize::from(pos.x)).collect();
    assert!(before.ends_with("│> 2027"), "{row:?} at {pos:?}");
}
