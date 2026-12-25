use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::layout::Position;

use crate::api::newtask::Chip;
use crate::app::App;
use crate::app::newtask::{Entry, Field, Form, Quick, Stage};
use crate::fixtures::{app, new_task_project, on_form, quick_reading};
use crate::ui::{Cache, MIN_HEIGHT, MIN_WIDTH, draw};

/// The rows app draws at the smallest size, trailing blanks trimmed, and
/// where the terminal's cursor is.
fn drawn(app: &App) -> (Vec<String>, Position) {
    let mut t = Terminal::new(TestBackend::new(MIN_WIDTH, MIN_HEIGHT)).unwrap();
    t.draw(|f| draw(f, app, true, &mut Cache::default()))
        .unwrap();
    let buf = t.backend().buffer().clone();
    let rows = (0..buf.area.height)
        .map(|y| {
            (0..buf.area.width)
                .map(|x| buf[(x, y)].symbol())
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect();
    (rows, t.get_cursor_position().unwrap())
}

fn has(rows: &[String], want: &str) -> bool {
    rows.iter().any(|r| r.contains(want))
}

/// The row holding want.
fn row_of(rows: &[String], want: &str) -> usize {
    rows.iter()
        .position(|r| r.contains(want))
        .unwrap_or_else(|| panic!("{want}: {rows:#?}"))
}

/// The column, in characters, where want starts in row.
fn column(row: &str, want: &str) -> usize {
    row[..row.find(want).unwrap()].chars().count()
}

fn form(a: &mut App) -> &mut Form {
    match a.new_task.as_mut().map(|nt| &mut nt.entry) {
        Some(Entry::Form(f)) => f,
        other => panic!("{other:?}"),
    }
}

fn quick(a: &mut App) -> &mut Quick {
    match a.new_task.as_mut().map(|nt| &mut nt.entry) {
        Some(Entry::Quick(q)) => q,
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_form_shows_its_fields_their_defaults_and_the_focus() {
    let mut a = on_form(&["gordon"]);
    form(&mut a).title.set_text("Fix it");
    let (rows, cursor) = drawn(&a);
    assert!(has(&rows, " New task "), "{rows:#?}");
    assert!(has(&rows, "│  Project        gordon"), "{rows:#?}");
    assert!(has(&rows, "│› Title          Fix it"), "{rows:#?}");
    assert!(
        has(&rows, "│  Agent          default (claude-opus)"),
        "{rows:#?}"
    );
    assert!(has(&rows, "│  Effort         default (high)"));
    assert!(has(&rows, "│  Cores          default (small)"));
    assert!(has(&rows, "│  Account        default (primary)"));
    assert!(has(&rows, "│  Auto merge     yes"));
    assert!(!has(&rows, "Memory"), "no memory choice is configured");
    assert!(
        has(&rows, "Enter save · Ctrl+s save and start"),
        "{rows:#?}"
    );
    let title = row_of(&rows, "› Title");
    let x = column(&rows[title], "Fix it") + "Fix it".len();
    assert_eq!(
        cursor,
        Position::new(u16::try_from(x).unwrap(), u16::try_from(title).unwrap())
    );
}

#[test]
fn a_focused_choice_is_marked_and_the_description_keeps_its_rows() {
    let mut a = on_form(&["gordon"]);
    let f = form(&mut a);
    f.focus = Field::Mode;
    f.description.set_text("one\ntwo");
    let (rows, _) = drawn(&a);
    assert!(has(&rows, "│› Mode          ‹do›"), "{rows:#?}");
    let d = row_of(&rows, "Description");
    assert!(rows[d].contains("│  Description    one"), "{rows:#?}");
    assert!(rows[d + 1].contains("two"));
    assert!(
        rows[d + super::DESCRIPTION_ROWS].contains("Mode"),
        "the description takes its rows: {rows:#?}"
    );
}

#[test]
fn a_long_description_scrolls_to_keep_the_cursor_row_shown() {
    let mut a = on_form(&["gordon"]);
    let f = form(&mut a);
    f.focus = Field::Description;
    f.description.set_text("one\ntwo\nthree\nfour\nfive");
    let (rows, cursor) = drawn(&a);
    let d = row_of(&rows, "Description");
    assert!(rows[d].contains("│› Description    three"), "{rows:#?}");
    assert!(rows[d + 1].contains("four"), "{rows:#?}");
    assert!(rows[d + 2].contains("five"), "{rows:#?}");
    assert!(!has(&rows, "two"), "{rows:#?}");
    let x = column(&rows[d + 2], "five") + "five".len();
    assert_eq!(
        cursor,
        Position::new(u16::try_from(x).unwrap(), u16::try_from(d + 2).unwrap())
    );
}

#[test]
fn a_title_one_cell_past_its_row_wraps_inside_the_border() {
    let mut a = on_form(&["gordon"]);
    // The form's inner width, less the label and the space after it.
    let fits = usize::from(super::WIDTH - crate::ui::overlay::BORDERS) - super::LABEL - 1;
    let f = form(&mut a);
    f.title.set_text(&("x".repeat(fits) + "z"));
    f.title.key(crossterm::event::KeyEvent::from(
        crossterm::event::KeyCode::Left,
    ));
    let (rows, cursor) = drawn(&a);
    let row = row_of(&rows, "› Title");
    assert!(rows[row].contains("Title          z "), "{rows:#?}");
    assert_eq!(
        cursor,
        Position::new(
            u16::try_from(column(&rows[row], "z ")).unwrap(),
            u16::try_from(row).unwrap()
        ),
        "the cursor on the z, wrapped to the next row"
    );
}

#[test]
fn the_tallest_form_fits_the_smallest_terminal() {
    let mut p = new_task_project("gordon");
    p.modes.push("OPS".into());
    p.ops_targets = vec!["CLUSTER".into()];
    p.memory = p.cores.clone();
    let mut a = on_form(&["gordon"]);
    let f = form(&mut a);
    f.options = vec![p];
    f.mode = "OPS".into();
    f.ops_target = "CLUSTER".into();
    let nt = a.new_task.as_mut().unwrap();
    nt.problem = Some("Give the task a title.".into());
    let (rows, _) = drawn(&a);
    for want in [
        "Project",
        "Ops target",
        "Memory",
        "Auto merge",
        "✗ Give the task a title.",
    ] {
        assert!(has(&rows, want), "{want}: {rows:#?}");
    }
    assert!(has(&rows, "└ Enter save"), "the bottom border: {rows:#?}");
}

#[test]
fn a_saved_task_names_its_stage_and_hides_the_cursor() {
    let mut a = on_form(&["gordon"]);
    let mut t = Terminal::new(TestBackend::new(MIN_WIDTH, MIN_HEIGHT)).unwrap();
    for (stage, label) in [
        (Stage::Sending, "· saving…"),
        (Stage::Waiting { polls: 1 }, "· waiting for Gordon…"),
        (Stage::Finding, "· created, opening it…"),
    ] {
        a.new_task.as_mut().unwrap().stage = stage;
        let (rows, _) = drawn(&a);
        assert!(has(&rows, &format!(" New task {label}")), "{rows:#?}");
        assert!(has(&rows, "Esc leaves it to Gordon"), "{rows:#?}");
        t.draw(|f| draw(f, &a, true, &mut Cache::default()))
            .unwrap();
        t.backend_mut().assert_cursor_position(Position::ORIGIN);
    }
}

#[test]
fn a_blank_quick_line_shows_the_syntax() {
    let mut a = app();
    a.open_quick_add();
    let (rows, cursor) = drawn(&a);
    assert!(has(&rows, " Quick add "), "{rows:#?}");
    assert!(has(&rows, "Tokens: +project @agent"), "{rows:#?}");
    let line = row_of(&rows, "│› ");
    assert_eq!(cursor.y, u16::try_from(line).unwrap());
    assert_eq!(usize::from(cursor.x), column(&rows[line], "› ") + 2);
}

#[test]
fn a_quick_line_shows_its_reading_once_read_and_its_problems() {
    let mut a = app();
    a.open_quick_add();
    let q = quick(&mut a);
    q.line.set_text("fix it @nope");
    let (rows, _) = drawn(&a);
    assert!(has(&rows, "reading…"), "{rows:#?}");
    let mut p = quick_reading("fix it @nope", "fix it");
    p.ok = false;
    p.local = true;
    p.chips = vec![Chip {
        kind: "AGENT".into(),
        text: "@nope".into(),
        value: None,
        detail: None,
        error: Some("unknown agent".into()),
    }];
    p.problems = vec!["no title".into()];
    p.relations = vec![crate::api::newtask::QuickAddRelation {
        kind: "BLOCKED_BY".into(),
        task: "12".into(),
        title: "Other".into(),
    }];
    quick(&mut a).parsed = Some(p);
    let (rows, _) = drawn(&a);
    for want in [
        "│› fix it @nope",
        "Creates in gordctl",
        "Title: fix it",
        "agent claude-opus · mode do · effort high · local · auto merge on",
        "blocked by #12 Other",
        "✗ @nope: unknown agent",
        "✗ no title",
    ] {
        assert!(has(&rows, want), "{want}: {rows:#?}");
    }
}

#[test]
fn a_quick_line_too_long_without_a_project_or_unread_says_so() {
    let mut a = app();
    a.open_quick_add();
    quick(&mut a)
        .line
        .set_text(&"x".repeat(crate::api::newtask::MAX_LINE_BYTES + 1));
    assert!(has(&drawn(&a).0, "✗ The line is longer than 2048 bytes."));
    let q = quick(&mut a);
    q.line.set_text("fix");
    q.error = Some("down".into());
    assert!(has(&drawn(&a).0, "✗ cannot read the line: down"));
    let q = quick(&mut a);
    q.error = None;
    let mut p = quick_reading("fix", "fix");
    p.project = None;
    q.parsed = Some(p);
    assert!(has(
        &drawn(&a).0,
        "No project yet: add +project to the line."
    ));
}
