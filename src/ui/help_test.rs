use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::text::Line;

use super::*;
use crate::app::keymap::{ALWAYS, BOARD, LIST, SCREENS, TASK};
use crate::app::{Help, Screen};
use crate::fixtures::{app, on_task};
use crate::ui::{MIN_HEIGHT, MIN_WIDTH};

fn texts(lines: &[Line]) -> Vec<String> {
    lines
        .iter()
        .map(|l| l.to_string().trim_end().to_string())
        .collect()
}

fn with_help(mut a: App) -> App {
    a.help = Some(Help::default());
    a
}

/// The rows the whole app draws at width by height.
fn drawn(a: &App, width: u16, height: u16) -> Vec<String> {
    let mut t = Terminal::new(TestBackend::new(width, height)).unwrap();
    t.draw(|f| crate::ui::draw(f, a, true, &mut crate::ui::Cache::default()))
        .unwrap();
    rows(t.backend().buffer())
}

/// The rows the help alone draws on width by height.
fn help_only(a: &App, width: u16, height: u16) -> Vec<String> {
    let mut t = Terminal::new(TestBackend::new(width, height)).unwrap();
    t.draw(|f| draw(f, f.area(), a)).unwrap();
    rows(t.backend().buffer())
}

fn rows(buf: &ratatui::buffer::Buffer) -> Vec<String> {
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
fn sections_that_fit_stack_in_one_column_with_aligned_keys() {
    let got = texts(&lines(&[&SCREENS, &LIST], 100, 100));
    assert_eq!(got[0], "Screens");
    assert_eq!(got[1], "  1/i     inbox");
    assert_eq!(got[4], "  4/n     notifications");
    assert_eq!(got[5], "  5       image builds");
    assert_eq!(got[12], "");
    assert_eq!(got[13], "List");
    assert_eq!(got[14], "  j/↓     next");
    assert_eq!(got.len(), 1 + 11 + 1 + 1 + 10);
}

#[test]
fn sections_too_tall_go_side_by_side_unsplit() {
    let got = texts(&lines(&[&SCREENS, &LIST], 100, 12));
    assert_eq!(got.len(), 12, "the taller section's rows");
    assert!(got[0].starts_with("Screens"), "{got:#?}");
    assert!(got[0].ends_with("   List"), "{got:#?}");
    assert_eq!(got[0].find("List"), got[1].find("  j/↓"), "aligned");
    assert!(got[1].starts_with("  1/i     inbox"));
    assert!(got[1].ends_with("  j/↓     next"));
    let first = "  4/n     notifications".len();
    assert_eq!(
        got[7],
        format!("{:<first$}   {}", "  7       limits", "  Enter   open")
    );
    assert_eq!(
        got[10],
        format!(
            "{:<first$}   {}",
            "  ?       help", "  F       clear the filter"
        )
    );
    assert_eq!(got[11], "  q       quit");
}

#[test]
fn sections_the_in_order_fill_leaves_too_wide_take_the_narrowest_split_that_fits() {
    // In order, Everywhere and List fill the first column, leaving Board
    // and Screens a column each: 81 columns.
    let got = texts(&lines(&[&ALWAYS, &LIST, &BOARD, &SCREENS], 74, 16));
    assert_eq!(got.len(), 16, "List and Board: {got:#?}");
    let words: Vec<&str> = got[0].split_whitespace().collect();
    assert_eq!(words, ["Everywhere", "List", "Screens"], "{got:#?}");
    assert_eq!(got[12].trim_start(), "Board", "{got:#?}");
    assert_eq!(got[12].find("Board"), got[0].find("List"), "{got:#?}");
    assert!(got[11].ends_with("  q       quit"), "{got:#?}");
    assert!(got.iter().all(|r| r.chars().count() <= 74), "{got:#?}");
}

#[test]
fn columns_too_wide_fall_back_to_one_which_scrolls() {
    let one = texts(&lines(&[&SCREENS, &LIST, &TASK], 100, 100));
    let narrow = texts(&lines(&[&SCREENS, &LIST, &TASK], 30, 10));
    assert_eq!(narrow, one);
}

#[test]
fn the_help_lists_every_key_of_each_screen_at_the_smallest_size() {
    let mut board = app();
    board.screen = Screen::Board;
    let mut chats = app();
    chats.screen = Screen::Chats;
    let mut screens = vec![app(), board, chats, on_task(&["ASK"])];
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
    let mut output = app();
    output.screen = Screen::Builds;
    output.ops.builds.output = Some(crate::app::buildoutput::OutputView::default());
    screens.push(output);
    for a in screens {
        let a = with_help(a);
        let shown = drawn(&a, MIN_WIDTH, MIN_HEIGHT);
        for s in keymap::screen_sections(&a) {
            assert!(
                shown.iter().any(|r| r.contains(s.title)),
                "{}: {shown:#?}",
                s.title
            );
            for b in s.bindings {
                assert!(
                    shown
                        .iter()
                        .any(|r| r.contains(&format!("{}  ", b.keys_label())) && r.contains(b.help)),
                    "{} {}: {shown:#?}",
                    b.keys_label(),
                    b.help
                );
            }
        }
        assert!(
            shown.iter().any(|r| r.contains(" Esc/?/q close ")),
            "{shown:#?}"
        );
        assert_eq!(a.help.as_ref().unwrap().max.get(), 0, "it fits");
    }
}

#[test]
fn a_help_taller_than_its_room_scrolls_to_its_end() {
    const WIDTH: u16 = 30;
    const HEIGHT: u16 = 12;
    let mut a = with_help(on_task(&["ASK"]));
    let top = help_only(&a, WIDTH, HEIGHT);
    assert!(top.iter().any(|r| r.contains("Everywhere")), "{top:#?}");
    let max = a.help.as_ref().unwrap().max.get();
    assert!(max > 0);
    a.help.as_mut().unwrap().scroll = max + 5;
    let end = help_only(&a, WIDTH, HEIGHT);
    assert!(end.iter().any(|r| has_words(r, "q", "quit")), "{end:#?}");
    assert!(!end.iter().any(|r| r.contains("Everywhere")), "{end:#?}");
}

/// Whether row has the word a right before the word b.
fn has_words(row: &str, a: &str, b: &str) -> bool {
    let words: Vec<&str> = row.split_whitespace().collect();
    words.windows(2).any(|w| w == [a, b])
}
