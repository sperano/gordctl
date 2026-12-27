use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::*;

fn key(i: &mut TextInput, code: KeyCode, m: KeyModifiers) -> bool {
    i.key(KeyEvent::new(code, m))
}

fn press(i: &mut TextInput, code: KeyCode) -> bool {
    key(i, code, KeyModifiers::NONE)
}

fn ctrl(i: &mut TextInput, c: char) -> bool {
    key(i, KeyCode::Char(c), KeyModifiers::CONTROL)
}

fn alt(i: &mut TextInput, code: KeyCode) -> bool {
    key(i, code, KeyModifiers::ALT)
}

/// An input holding text with the cursor at byte at.
fn at(text: &str, at: usize) -> TextInput {
    let mut i = TextInput::default();
    i.set_text(text);
    i.cursor = at;
    i
}

/// The text with a '|' at the cursor.
fn shown(i: &TextInput) -> String {
    format!("{}|{}", &i.text[..i.cursor], &i.text[i.cursor..])
}

#[test]
fn typing_inserts_at_the_cursor_anywhere() {
    let mut i = at("held", 2);
    for c in "XY".chars() {
        assert!(press(&mut i, KeyCode::Char(c)));
    }
    assert_eq!(shown(&i), "heXY|ld");
    key(&mut i, KeyCode::Char('Z'), KeyModifiers::SHIFT);
    key(
        &mut i,
        KeyCode::Char('@'),
        KeyModifiers::CONTROL | KeyModifiers::ALT,
    );
    assert_eq!(shown(&i), "heXYZ@|ld", "shift and AltGr type");
}

#[test]
fn ctrl_and_alt_chords_that_mean_nothing_are_not_taken() {
    let mut i = at("ab", 1);
    assert!(!ctrl(&mut i, 'x'));
    assert!(!alt(&mut i, KeyCode::Char('x')));
    assert!(!press(&mut i, KeyCode::Enter));
    assert!(!press(&mut i, KeyCode::Tab));
    assert!(!press(&mut i, KeyCode::Esc));
    assert_eq!(shown(&i), "a|b");
}

#[test]
fn alt_enter_shift_enter_and_ctrl_j_insert_a_newline() {
    let mut i = at("ab", 1);
    alt(&mut i, KeyCode::Enter);
    key(&mut i, KeyCode::Enter, KeyModifiers::SHIFT);
    ctrl(&mut i, 'j');
    assert_eq!(shown(&i), "a\n\n\n|b");
}

#[test]
fn backspace_and_delete_take_a_whole_grapheme_either_side() {
    // e + combining acute, then a wide character, then a flag (two code points).
    let text = "e\u{301}字🇨🇦";
    let mut i = at(text, "e\u{301}字".len());
    press(&mut i, KeyCode::Backspace);
    assert_eq!(shown(&i), "e\u{301}|🇨🇦");
    press(&mut i, KeyCode::Delete);
    assert_eq!(shown(&i), "e\u{301}|");
    press(&mut i, KeyCode::Backspace);
    assert_eq!(shown(&i), "|");
    press(&mut i, KeyCode::Backspace);
    press(&mut i, KeyCode::Delete);
    assert_eq!(shown(&i), "|", "nothing left to delete");
}

#[test]
fn ctrl_h_and_ctrl_d_delete_back_and_forward() {
    let mut i = at("abc", 1);
    ctrl(&mut i, 'd');
    assert_eq!(shown(&i), "a|c");
    ctrl(&mut i, 'h');
    assert_eq!(shown(&i), "|c");
}

#[test]
fn left_and_right_step_over_graphemes_and_stop_at_the_ends() {
    let mut i = at("ae\u{301}字", 0);
    press(&mut i, KeyCode::Left);
    assert_eq!(i.cursor, 0, "already at the start");
    press(&mut i, KeyCode::Right);
    press(&mut i, KeyCode::Right);
    assert_eq!(shown(&i), "ae\u{301}|字");
    ctrl(&mut i, 'f');
    assert_eq!(shown(&i), "ae\u{301}字|");
    press(&mut i, KeyCode::Right);
    assert_eq!(shown(&i), "ae\u{301}字|", "already at the end");
    ctrl(&mut i, 'b');
    assert_eq!(shown(&i), "ae\u{301}|字");
}

#[test]
fn word_moves_skip_punctuation_then_the_word() {
    let text = "say hi, über_x  now";
    let mut i = at(text, text.len());
    let mut stops = Vec::new();
    for _ in 0..5 {
        key(&mut i, KeyCode::Left, KeyModifiers::CONTROL);
        stops.push(i.cursor);
    }
    assert_eq!(stops, [17, 8, 4, 0, 0]);
    let mut stops = Vec::new();
    for _ in 0..5 {
        alt(&mut i, KeyCode::Char('f'));
        stops.push(i.cursor);
    }
    assert_eq!(stops, [3, 6, 15, 20, 20]);
    alt(&mut i, KeyCode::Char('b'));
    assert_eq!(i.cursor, 17);
    alt(&mut i, KeyCode::Right);
    assert_eq!(i.cursor, 20);
    alt(&mut i, KeyCode::Left);
    assert_eq!(i.cursor, 17);
}

#[test]
fn word_deletes_take_the_word_before_or_after() {
    let mut i = at("one two three", 7);
    ctrl(&mut i, 'w');
    assert_eq!(shown(&i), "one | three");
    alt(&mut i, KeyCode::Char('d'));
    assert_eq!(shown(&i), "one |");
    alt(&mut i, KeyCode::Backspace);
    assert_eq!(shown(&i), "|");
    let mut i = at("one two three", 4);
    key(&mut i, KeyCode::Delete, KeyModifiers::CONTROL);
    assert_eq!(shown(&i), "one | three");
    key(&mut i, KeyCode::Backspace, KeyModifiers::CONTROL);
    assert_eq!(shown(&i), "| three");
}

#[test]
fn line_keys_stay_within_the_cursors_line() {
    let mut i = at("ab\ncdef\ngh", 5);
    press(&mut i, KeyCode::Home);
    assert_eq!(i.cursor, 3);
    press(&mut i, KeyCode::End);
    assert_eq!(i.cursor, 7);
    ctrl(&mut i, 'a');
    assert_eq!(i.cursor, 3);
    ctrl(&mut i, 'e');
    assert_eq!(i.cursor, 7);
    key(&mut i, KeyCode::Home, KeyModifiers::CONTROL);
    assert_eq!(i.cursor, 0);
    key(&mut i, KeyCode::End, KeyModifiers::CONTROL);
    assert_eq!(i.cursor, 10);
    let mut i = at("ab\ncdef\ngh", 5);
    ctrl(&mut i, 'k');
    assert_eq!(shown(&i), "ab\ncd|\ngh");
    ctrl(&mut i, 'u');
    assert_eq!(shown(&i), "ab\n|\ngh");
}

#[test]
fn up_and_down_keep_the_column_across_a_short_line() {
    let mut i = at("abcdef\nx\nabcdef", 4);
    press(&mut i, KeyCode::Down);
    assert_eq!(shown(&i), "abcdef\nx|\nabcdef", "the short line's end");
    press(&mut i, KeyCode::Down);
    assert_eq!(shown(&i), "abcdef\nx\nabcd|ef", "the column comes back");
    press(&mut i, KeyCode::Down);
    assert_eq!(i.cursor, i.text.len(), "down from the last line: the end");
    ctrl(&mut i, 'p');
    assert_eq!(shown(&i), "abcdef\nx|\nabcdef");
    press(&mut i, KeyCode::Up);
    assert_eq!(shown(&i), "abcdef|\nx\nabcdef");
    press(&mut i, KeyCode::Up);
    assert_eq!(i.cursor, 0, "up from the first line: the start");
    ctrl(&mut i, 'n');
    assert_eq!(shown(&i), "abcdef\n|x\nabcdef", "a move resets the goal");
}

#[test]
fn up_and_down_count_cells_and_never_land_inside_a_wide_character() {
    // The cursor after "ab" is at cell 2; the line below is two wide
    // characters, and cell 2 is the boundary between them.
    let mut i = at("abc\n字字", 2);
    press(&mut i, KeyCode::Down);
    assert_eq!(shown(&i), "abc\n字|字");
    // Cell 3 falls inside the second wide character: before it.
    let mut i = at("abc\n字字", 3);
    press(&mut i, KeyCode::Down);
    assert_eq!(shown(&i), "abc\n字|字");
    press(&mut i, KeyCode::Up);
    assert_eq!(shown(&i), "abc|\n字字", "the goal of 3 cells is kept");
}

#[test]
fn a_paste_keeps_its_newlines_and_drops_other_control_characters() {
    let mut i = at("[]", 1);
    i.insert("one\r\ntwo\rthree\n\tfour\u{1b}[31m");
    assert_eq!(shown(&i), "[one\ntwo\nthree\n\tfour[31m|]");
}

#[test]
fn set_text_replaces_the_text_and_puts_the_cursor_at_its_end() {
    let mut i = at("old", 1);
    i.set_text("new\r\ntext");
    assert_eq!(shown(&i), "new\ntext|");
}

#[test]
fn wrap_cuts_rows_at_the_width_in_cells() {
    let i = at("abcdef\n\ngh", 0);
    assert_eq!(
        i.wrap(4),
        Wrapped {
            rows: vec!["abcd".into(), "ef".into(), String::new(), "gh".into()],
            cursor: (0, 0),
        }
    );
}

#[test]
fn wrap_never_splits_a_wide_character_or_a_grapheme() {
    let i = at("a字字e\u{301}", "a字字e\u{301}".len());
    assert_eq!(
        i.wrap(4),
        Wrapped {
            rows: vec!["a字".into(), "字e\u{301}".into()],
            cursor: (1, 3),
        }
    );
}

#[test]
fn wrap_places_the_cursor_where_it_is() {
    let text = "abcd\nef";
    let cursor = |at_byte| at(text, at_byte).wrap(4).cursor;
    assert_eq!(cursor(2), (0, 2));
    assert_eq!(cursor(5), (1, 0), "after the newline");
    assert_eq!(cursor(text.len()), (1, 2));
    // At the end of a full row, before its newline: a row of its own.
    let i = at(text, 4);
    assert_eq!(
        i.wrap(4),
        Wrapped {
            rows: vec!["abcd".into(), String::new(), "ef".into()],
            cursor: (1, 0),
        }
    );
    // At a wrap inside a line: the next row's start.
    assert_eq!(at("abcdef", 4).wrap(4).cursor, (1, 0));
    assert_eq!(
        at("abcd", 4).wrap(4),
        Wrapped {
            rows: vec!["abcd".into(), String::new()],
            cursor: (1, 0),
        }
    );
}

#[test]
fn wrap_shows_a_tab_as_one_space_and_an_empty_text_as_one_row() {
    let i = at("a\tb", 2);
    assert_eq!(
        i.wrap(10),
        Wrapped {
            rows: vec!["a b".into()],
            cursor: (0, 2),
        }
    );
    assert_eq!(
        TextInput::default().wrap(0),
        Wrapped {
            rows: vec![String::new()],
            cursor: (0, 0),
        }
    );
}
