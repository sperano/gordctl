use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::layout::Position;
use ratatui::style::Modifier;

use super::*;
use crate::api::edits::{EditRelations, TaskDescription};
use crate::app::edits::Kind;
use crate::app::outbox::Target;
use crate::app::{App, Modal};
use crate::fixtures::{on_task, summary};
use crate::ui::{Cache, MIN_HEIGHT, MIN_WIDTH, draw};

/// The buffer app draws at the smallest size, and where the terminal's
/// cursor is.
fn drawn(app: &App) -> (Buffer, Position) {
    let mut t = Terminal::new(TestBackend::new(MIN_WIDTH, MIN_HEIGHT)).unwrap();
    t.draw(|f| draw(f, app, true, &mut Cache::default()))
        .unwrap();
    let pos = t.get_cursor_position().unwrap();
    (t.backend().buffer().clone(), pos)
}

/// Its rows, trailing blanks trimmed.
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

fn target() -> Target {
    Target {
        id: "151".into(),
        label: "#151 Rust TUI".into(),
    }
}

/// Task 151's page with the editor of text in format open.
fn editing(text: &str, format: &str) -> App {
    let mut a = on_task(&["ASK"]);
    let base = TaskDescription {
        id: "151".into(),
        description: Some(text.into()),
        description_format: format.into(),
    };
    a.open_description(target(), base);
    a
}

#[test]
fn the_editor_shows_its_task_its_text_its_cursor_and_its_keys() {
    let a = editing("line one\nline two", "MARKDOWN");
    let (buf, cursor) = drawn(&a);
    let shown = rows(&buf);
    assert!(has(&shown, " Description · #151 Rust TUI "), "{shown:#?}");
    assert!(has(&shown, "│line one"), "{shown:#?}");
    let two = shown.iter().position(|r| r.contains("│line two")).unwrap();
    assert!(
        has(&shown, " Ctrl+s save · Ctrl+g editor · Esc close "),
        "{shown:#?}"
    );
    assert!(!has(&shown, CONVERTED));
    let col = shown[two].find("line two").unwrap();
    let col = shown[two][..col].chars().count() + "line two".len();
    assert_eq!(
        cursor,
        Position::new(
            crate::ui::overlay::to_u16(col),
            crate::ui::overlay::to_u16(two)
        )
    );
}

#[test]
fn an_imported_html_description_says_it_opened_as_markdown() {
    let a = editing("<p>x</p>", "HTML");
    let shown = rows(&drawn(&a).0);
    assert!(
        has(&shown, "Imported HTML, opened as Markdown"),
        "{shown:#?}"
    );
    assert!(has(&shown, "│x"), "{shown:#?}");
}

#[test]
fn the_editor_names_its_stage_and_why_the_last_save_wrote_nothing() {
    let mut a = editing("x", "MARKDOWN");
    let d = a.description.as_mut().unwrap();
    d.problem = Some("refused: task archived".into());
    let shown = rows(&drawn(&a).0);
    assert!(has(&shown, "✗ refused: task archived"), "{shown:#?}");
    a.description.as_mut().unwrap().stage = Stage::Saving(3);
    let (buf, _) = drawn(&a);
    assert!(has(&rows(&buf), " Description · #151 Rust TUI · saving… "));
    a.description.as_mut().unwrap().stage = Stage::Checking(3);
    assert!(has(&rows(&drawn(&a).0), "· checking Gordon's… "));
}

#[test]
fn a_long_text_shows_the_rows_around_its_cursor() {
    let text: Vec<String> = (1..=60).map(|i| format!("row {i}")).collect();
    let a = editing(&text.join("\n"), "MARKDOWN");
    let shown = rows(&drawn(&a).0);
    assert!(has(&shown, "│row 60"), "{shown:#?}");
    assert!(!has(&shown, "│row 1 "), "{shown:#?}");
}

/// Task 151's page with the finder of a blocked-by relation open.
fn finding() -> App {
    let mut a = on_task(&["ASK"]);
    a.kind_chosen(target(), Kind::BlockedBy, EditRelations::default());
    a
}

fn finder(a: &mut App) -> &mut Finder {
    match a.modal.as_mut() {
        Some(Modal::Finder(f)) => f,
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_finder_names_its_kind_and_task_and_says_what_it_takes() {
    let a = finding();
    let (buf, cursor) = drawn(&a);
    let shown = rows(&buf);
    assert!(
        has(&shown, " Relate as blocked by · #151 Rust TUI "),
        "{shown:#?}"
    );
    assert!(has(&shown, &format!("│{FIND_HINT}")), "{shown:#?}");
    assert!(has(&shown, "Enter relate · Esc cancel"), "{shown:#?}");
    let line = shown.iter().position(|r| r.contains("│› ")).unwrap();
    assert_eq!(usize::from(cursor.y), line);
}

#[test]
fn the_finder_lists_what_it_found_the_highlighted_one_reversed() {
    let mut a = finding();
    let f = finder(&mut a);
    f.input.set_text("tui");
    f.found = vec![summary("12", "TUI keys"), summary("13", "TUI help")];
    f.cursor = 1;
    f.cut = true;
    let (buf, _) = drawn(&a);
    let shown = rows(&buf);
    assert!(has(&shown, "│› tui"), "{shown:#?}");
    assert!(has(&shown, "│#12 TUI keys · gordon"), "{shown:#?}");
    let y = shown
        .iter()
        .position(|r| r.contains("#13 TUI help"))
        .unwrap();
    let x = shown[y].find("#13").unwrap();
    let x = shown[y][..x].chars().count();
    let cell = &buf[(crate::ui::overlay::to_u16(x), crate::ui::overlay::to_u16(y))];
    assert!(cell.modifier.contains(Modifier::REVERSED));
    assert!(has(&shown, "More were found: type more words."));
}

#[test]
fn the_finder_says_it_searches_found_nothing_takes_an_id_or_failed() {
    let mut a = finding();
    finder(&mut a).input.set_text("words");
    finder(&mut a).searching = true;
    assert!(has(&rows(&drawn(&a).0), "│searching…"));
    finder(&mut a).searching = false;
    assert!(has(&rows(&drawn(&a).0), "│No task found."));
    finder(&mut a).input.set_text("#12");
    let shown = rows(&drawn(&a).0);
    assert!(has(&shown, "│Enter relates #12"));
    assert!(!has(&shown, "No task found."), "an id is taken directly");
    finder(&mut a).input.set_text("words");
    finder(&mut a).error = Some("cannot search: down".into());
    let shown = rows(&drawn(&a).0);
    assert!(has(&shown, "│✗ cannot search: down"));
    assert!(!has(&shown, "No task found."), "nothing was read");
}
