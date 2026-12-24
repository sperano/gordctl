use pulldown_cmark::Alignment;
use ratatui::style::{Modifier, Style};

use super::*;

fn cell(s: &str) -> Vec<Piece> {
    vec![Piece::Text(s.into(), Style::new())]
}

fn row(head: bool, cells: &[&str]) -> Row {
    Row {
        head,
        cells: cells.iter().map(|c| cell(c)).collect(),
    }
}

fn shown(lines: &[Vec<ratatui::text::Span>]) -> Vec<String> {
    lines
        .iter()
        .map(|l| l.iter().map(|s| s.content.as_ref()).collect())
        .collect()
}

#[test]
fn columns_take_their_natural_width_when_the_table_fits() {
    let rows = [row(true, &["a", "bb"]), row(false, &["ccc", "d"])];
    let aligns = [Alignment::None, Alignment::Right];
    assert_eq!(
        shown(&lines(&rows, &aligns, 40)),
        vec!["a   │ bb", "────┼───", "ccc │  d"]
    );
}

#[test]
fn a_wide_table_is_narrowed_and_its_cells_wrapped() {
    let rows = [row(false, &["x", "one two three"])];
    assert_eq!(
        shown(&lines(&rows, &[], 11)),
        vec!["x │ one two", "  │ three  "]
    );
}

#[test]
fn a_centred_cell_splits_its_room_and_a_short_row_is_padded() {
    let rows = [row(false, &["abcd", "z"]), row(false, &["ab"])];
    let aligns = [Alignment::Center];
    assert_eq!(
        shown(&lines(&rows, &aligns, 40)),
        vec!["abcd │ z", " ab  │  "]
    );
}

#[test]
fn header_cells_are_bold() {
    let out = lines(&[row(true, &["h"])], &[], 10);
    assert!(out[0][0].style.add_modifier.contains(Modifier::BOLD));
}

#[test]
fn fit_gives_the_narrow_columns_their_width_and_shares_the_rest() {
    assert_eq!(fit(&[2, 10, 10], 30), vec![2, 10, 10]);
    assert_eq!(fit(&[2, 10, 10], 12), vec![2, 5, 5]);
    assert_eq!(fit(&[3, 3], 1), vec![1, 1]);
}

#[test]
fn a_table_without_cells_has_no_lines() {
    assert!(lines(&[Row::default()], &[], 10).is_empty());
}

#[test]
fn a_table_with_more_columns_than_room_stacks_its_cells() {
    let rows = [row(true, &["h1", "h2", "h3"]), row(false, &["a", "b", "c"])];
    let out = lines(&rows, &[], 4);
    assert_eq!(shown(&out), vec!["h1", "h2", "h3", "────", "a", "b", "c"]);
    assert!(out[0][0].style.add_modifier.contains(Modifier::BOLD));
    assert_eq!(out[4][0].style, Style::new());
}

#[test]
fn a_table_with_one_column_each_is_not_stacked() {
    let rows = [row(false, &["ab", "cd"])];
    assert_eq!(shown(&lines(&rows, &[], 5)), vec!["a │ c", "b │ d"]);
}
