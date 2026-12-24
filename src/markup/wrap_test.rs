use ratatui::style::{Modifier, Style};

use super::*;

fn plain(s: &str) -> Piece {
    Piece::Text(s.into(), Style::new())
}

fn bold() -> Style {
    Style::new().add_modifier(Modifier::BOLD)
}

fn rows(pieces: &[Piece], width: usize) -> Vec<String> {
    wrap(pieces, width)
        .iter()
        .map(|l| l.iter().map(|s| s.content.as_ref()).collect())
        .collect()
}

#[test]
fn words_wrap_at_the_width_with_one_space_between_them() {
    assert_eq!(
        rows(&[plain("  one two   three four")], 9),
        vec!["one two", "three", "four"]
    );
}

#[test]
fn a_word_wider_than_the_line_is_cut_at_its_characters() {
    assert_eq!(rows(&[plain("ab abcdefgh")], 4), vec!["ab", "abcd", "efgh"]);
    assert_eq!(rows(&[plain("abc")], 0), vec!["a", "b", "c"]);
}

#[test]
fn a_break_ends_the_line_and_a_no_break_space_holds_words_together() {
    assert_eq!(
        rows(&[plain("a"), Piece::Break, plain("b\u{a0}c d")], 3),
        vec!["a", "b\u{a0}c", "d"]
    );
}

#[test]
fn wide_characters_take_two_columns() {
    assert_eq!(rows(&[plain("日本語")], 4), vec!["日本", "語"]);
    assert_eq!(text_width("日本語x"), 7);
}

#[test]
fn a_word_across_styles_stays_whole_and_keeps_its_runs() {
    let pieces = [plain("xx "), Piece::Text("bo".into(), bold()), plain("ld")];
    let lines = wrap(&pieces, 4);
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[1][0].content, "bo");
    assert_eq!(lines[1][0].style, bold());
    assert_eq!(lines[1][1].content, "ld");
    assert_eq!(lines[1][1].style, Style::new());
}

#[test]
fn the_natural_width_is_the_widest_line_between_breaks() {
    let pieces = [plain("one two"), Piece::Break, plain("three")];
    assert_eq!(natural_width(&pieces), 7);
    assert_eq!(natural_width(&[]), 0);
}

#[test]
fn only_whitespace_makes_no_line() {
    assert!(rows(&[plain("   ")], 5).is_empty());
}

#[test]
fn a_wide_character_on_a_one_column_line_takes_a_line_of_its_own() {
    assert_eq!(rows(&[plain("中 a")], 1), vec!["中", "a"]);
}
