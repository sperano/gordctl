use ratatui::style::{Modifier, Style};
use ratatui::text::Line;

use super::*;
use crate::markup::{Format, render as render_src};

fn rows(lines: &[Line]) -> Vec<String> {
    lines
        .iter()
        .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
        .collect()
}

fn md(src: &str, width: usize) -> Vec<String> {
    rows(&render_src(src, Format::Markdown, width))
}

/// The style of the span of line row whose text is content.
fn style_of(lines: &[Line], row: usize, content: &str) -> Style {
    lines[row]
        .spans
        .iter()
        .find(|s| s.content == content)
        .unwrap_or_else(|| panic!("no span {content:?} in row {row}"))
        .style
}

#[test]
fn paragraphs_wrap_and_are_separated_by_a_blank_line() {
    assert_eq!(
        md("one two three\nfour\n\nfive", 9),
        vec!["one two", "three", "four", "", "five"]
    );
}

#[test]
fn headings_emphasis_and_code_are_styled_not_marked() {
    let lines = render_src(
        "# Top\n\n## Sub\n\n*i* **b** ~~s~~ `c`\n\n### Deep\n\n###### Deepest",
        Format::Markdown,
        40,
    );
    assert_eq!(
        rows(&lines),
        vec!["Top", "", "Sub", "", "i b s c", "", "Deep", "", "Deepest"]
    );
    let top = style_of(&lines, 0, "Top").add_modifier;
    assert!(top.contains(Modifier::BOLD | Modifier::UNDERLINED));
    assert_eq!(style_of(&lines, 2, "Sub").add_modifier, Modifier::BOLD);
    assert_eq!(style_of(&lines, 4, "i").add_modifier, Modifier::ITALIC);
    assert_eq!(style_of(&lines, 4, "b").add_modifier, Modifier::BOLD);
    assert_eq!(style_of(&lines, 4, "s").add_modifier, Modifier::CROSSED_OUT);
    assert_eq!(style_of(&lines, 4, "c"), code_style());
    for (row, text) in [(6, "Deep"), (8, "Deepest")] {
        assert_eq!(
            style_of(&lines, row, text).add_modifier,
            Modifier::BOLD | Modifier::ITALIC
        );
    }
}

#[test]
fn a_links_text_is_shown_in_the_link_style() {
    let lines = render_src("see [the docs](https://x.y/d)", Format::Markdown, 40);
    assert_eq!(rows(&lines), vec!["see the docs"]);
    assert_eq!(style_of(&lines, 0, "the docs"), link_style());
}

#[test]
fn lists_nest_number_and_indent_their_wrapped_lines() {
    assert_eq!(
        md(
            "- one two three\n  - deep\n    - deeper\n- [x] done\n- [ ] open\n\n3. c\n4. d",
            12
        ),
        vec![
            "• one two",
            "  three",
            "  ◦ deep",
            "    ▪ deeper",
            "• [x] done",
            "• [ ] open",
            "",
            "3. c",
            "4. d",
        ]
    );
}

#[test]
fn a_loose_lists_paragraphs_are_separated_inside_their_item() {
    assert_eq!(
        md("text\n\n- a\n\n  more\n\n- b", 20),
        vec!["text", "", "• a", "", "  more", "• b"]
    );
}

#[test]
fn a_quote_bars_each_of_its_lines() {
    assert_eq!(
        md("before\n\n> one two three\n>\n> four\n\nafter", 9),
        vec![
            "before",
            "",
            "│ one two",
            "│ three",
            "│",
            "│ four",
            "",
            "after"
        ]
    );
}

#[test]
fn a_code_block_is_kept_as_written_with_its_tabs_expanded() {
    let lines = render_src(
        "```\nfn main() {\n\tlet long_name = 1;\n}\n```\n\nafter",
        Format::Markdown,
        10,
    );
    assert_eq!(
        rows(&lines),
        vec![
            "  fn main() {",
            "      let long_name = 1;",
            "  }",
            "",
            "after"
        ]
    );
    assert_eq!(style_of(&lines, 0, "  fn main() {"), code_style());
    assert_eq!(md("```\nopen fence", 20), vec!["  open fence"]);
}

#[test]
fn a_table_is_drawn_with_its_alignment() {
    assert_eq!(
        md("| a | b |\n|---|--:|\n| xx | 1 |", 40),
        vec!["a  │ b", "───┼──", "xx │ 1"]
    );
}

#[test]
fn a_rule_fills_the_room_left() {
    assert_eq!(
        md("a\n\n---\n\n> ***", 6),
        vec!["a", "", "──────", "", "│ ────"]
    );
}

#[test]
fn control_characters_are_stripped_however_they_are_written() {
    let src = "a\u{1b}]0;title\u{7}b &#27;[2Jc\n\n```\nd\u{1b}[31me\n```";
    assert_eq!(md(src, 40), vec!["a]0;titleb [2Jc", "", "  d[31me"]);
    assert_eq!(
        rows(&render_src("<p>x&#27;[1my\u{9b}z</p>", Format::Html, 40)),
        vec!["x[1myz"]
    );
}

#[test]
fn html_goes_through_the_same_renderer_as_markdown() {
    let from_md = render_src(
        "# T\n\na *b* `c`\n\n- x\n- [x] y\n\n> q\n\n```\nz\n```",
        Format::Markdown,
        30,
    );
    let from_html = render_src(
        "<h1>T</h1><p>a <em>b</em> <code>c</code></p><ul><li><p>x</p></li>\
         <li data-checked=\"true\"><p>y</p></li></ul><blockquote><p>q</p></blockquote>\
         <pre><code>z</code></pre>",
        Format::Html,
        30,
    );
    assert_eq!(from_html, from_md);
}

#[test]
fn an_html_table_with_paragraphs_and_a_nested_table_in_its_cells() {
    assert_eq!(
        rows(&render_src(
            "<table><thead><tr><th><p>h</p></th></tr></thead><tbody><tr><td><p>a</p><p>b</p>\
             </td><td><table><tr><td>in</td></tr></table></td></tr></tbody></table>",
            Format::Html,
            40,
        )),
        vec!["h   │   ", "────┼───", "a b │ in"]
    );
}

#[test]
fn table_parts_outside_a_table_are_read_as_text() {
    assert_eq!(
        rows(&render_src(
            "<tr><td>a</td><td>b</td></tr>",
            Format::Html,
            40
        )),
        vec!["a", "", "b"]
    );
}

#[test]
fn html_in_markdown_keeps_its_text_and_line_breaks() {
    assert_eq!(
        md(
            "<details>\n<summary>More</summary>\n\nhidden\n\n</details>\n\na<br>b <kbd>K</kbd>[^1]\n\n[^1]: n",
            40
        )[..5],
        ["More", "", "hidden", "", "a"]
    );
    assert_eq!(md("a<br/>b <kbd>K</kbd>", 40), vec!["a", "b K"]);
}

#[test]
fn a_footnote_reference_is_shown_in_brackets() {
    assert_eq!(md("x[^n]\n\n[^n]: note", 40), vec!["x[n]", "", "note"]);
}

#[test]
fn expand_tabs_stops_at_each_tab_width() {
    assert_eq!(expand_tabs("a\tb\t\tc"), "a   b       c");
}
