use super::*;

#[test]
fn short_time_keeps_the_minute() {
    assert_eq!(
        short_time("2026-12-08T00:12:42.833524Z"),
        "2026-12-08 00:12"
    );
    assert_eq!(short_time("soon"), "soon");
    assert_eq!(short_time("2026-12-08 00:12:42"), "2026-12-08 00:12:42");
}

#[test]
fn wrap_keeps_blank_lines_and_width() {
    assert_eq!(
        wrap("one two three\n\nfour", 7),
        vec!["one two", "three", "", "four"]
    );
    assert_eq!(wrap("ab", 0), vec!["a", "b"]);
}

#[test]
fn clip_to_marks_the_cut_within_max() {
    assert_eq!(clip_to("héllo", 5), "héllo");
    assert_eq!(clip_to("héllo world", 5), "héll…");
    assert_eq!(clip_to("abc", 0), "");
}

#[test]
fn printable_drops_control_characters_but_newline_and_tab() {
    assert_eq!(
        printable("a\x1b[31mb\x07\r\n\tc\u{7f}\u{9b}d"),
        "a[31mb\n\tcd"
    );
}

#[test]
fn clip_cols_counts_display_columns() {
    assert_eq!(clip_cols("abc", 3), "abc", "fits");
    assert_eq!(clip_cols("abcd", 3), "ab…");
    assert_eq!(clip_cols("日本語", 6), "日本語", "two columns each");
    assert_eq!(clip_cols("日本語", 5), "日本…");
    assert_eq!(clip_cols("日本語", 4), "日…", "a glyph never split");
    assert_eq!(clip_cols("abcd", 1), "…");
    assert_eq!(clip_cols("abcd", 0), "");
}
