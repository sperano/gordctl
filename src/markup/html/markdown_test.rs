use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

use super::*;

/// The web app's cases (`htmlToMarkdown` in Gordon's
/// web/src/lib/description.test.ts), each HTML with its Markdown.
const CASES: &[(&str, &str, &str)] = &[
    ("paragraphs", "<p>One</p>\n<p>Two</p>", "One\n\nTwo"),
    (
        "inline formatting",
        "<p>a <strong>bold</strong> <em>word</em>, <s>gone</s> and <code>x&lt;y</code></p>",
        "a **bold** *word*, ~~gone~~ and `x<y`",
    ),
    (
        "a link and an image",
        r#"<p><a href="https://x.example/a">the doc</a> <img src="/api/attachments/3" alt="shot"></p>"#,
        "[the doc](https://x.example/a) ![shot](/api/attachments/3)",
    ),
    (
        "headings keep their level",
        "<h1>Top</h1><h3>Third</h3>",
        "# Top\n\n### Third",
    ),
    (
        "a list with a nested list",
        "<ul><li><p>one</p></li><li>two<ul><li>deep</li></ul></li></ul>",
        "- one\n- two\n\n  - deep",
    ),
    (
        "an ordered list",
        "<ol><li>first</li><li>second</li></ol>",
        "1. first\n2. second",
    ),
    (
        "a code block",
        "<pre><code>go test ./...\nok\n</code></pre>",
        "```\ngo test ./...\nok\n```",
    ),
    (
        "a quote",
        "<blockquote><p>said</p><p>twice</p></blockquote>",
        "> said\n>\n> twice",
    ),
    ("a rule", "<p>a</p><hr><p>b</p>", "a\n\n---\n\nb"),
    (
        "a table",
        "<table><tr><th>k</th><th>v</th></tr><tr><td>a|b</td><td>1</td></tr></table>",
        "| k | v |\n| --- | --- |\n| a\\|b | 1 |",
    ),
    (
        "scripts are dropped, unknown elements keep their text",
        "<p>x<script>alert(1)</script><span>y</span></p>",
        "xy",
    ),
    (
        "text outside a paragraph",
        "plain <b>text</b>",
        "plain **text**",
    ),
    ("a line break", "<p>a<br>b</p>", "a\nb"),
    (
        "an ordered list from its start",
        r#"<ol start="5"><li>fifth</li><li>sixth</li></ol>"#,
        "5. fifth\n6. sixth",
    ),
    (
        "an ordered list with a bad start from 1",
        r#"<ol start="x"><li>first</li></ol>"#,
        "1. first",
    ),
    (
        "an ordered list with a negative start from 1",
        r#"<ol start="-3"><li>first</li></ol>"#,
        "1. first",
    ),
    (
        "an ordered list with a ten-digit start from 1",
        r#"<ol start="1234567890"><li>first</li></ol>"#,
        "1. first",
    ),
    (
        "an ordered list with a nine-digit start keeps it",
        r#"<ol start="123456789"><li>n</li></ol>"#,
        "123456789. n",
    ),
    (
        "image alt syntax is escaped",
        r#"<p><img src="/a" alt="a_b*"></p>"#,
        "![a\\_b\\*](/a)",
    ),
    (
        "an ampersand is escaped",
        "<p>&amp;amp; and a &amp; b</p>",
        "\\&amp; and a \\& b",
    ),
    (
        "a line of equals signs is escaped",
        "<p>Title<br>===</p><p>a == b</p>",
        "Title\n\\===\n\na == b",
    ),
    (
        "a code block keeps its blank lines",
        "<pre>a\n\n\n\nb</pre>",
        "```\na\n\n\n\nb\n```",
    ),
    (
        "line breaks make one blank line at most",
        "<p>a<br><br><br><br>b</p>",
        "a\n\nb",
    ),
    (
        "inline syntax in text is escaped",
        "<p>Use *args*, _x_, `y`, [z], ~~w~~, &lt;b&gt; and a\\b</p>",
        "Use \\*args\\*, \\_x\\_, \\`y\\`, \\[z\\], \\~\\~w\\~\\~, \\<b> and a\\\\b",
    ),
    (
        "block markers starting a line are escaped",
        "<p># no</p><p>- no</p><p>+ no</p><p>&gt; no</p><p>5. no</p><p>2) no</p><p>---</p>",
        "\\# no\n\n\\- no\n\n\\+ no\n\n\\> no\n\n5\\. no\n\n2\\) no\n\n\\---",
    ),
    (
        "markers inside a line, or not followed by space, stay as they are",
        "<p>a - b # c</p><p>-5 and 3.14</p>",
        "a - b # c\n\n-5 and 3.14",
    ),
    ("an empty description", "", ""),
];

#[test]
fn html_converts_as_the_web_app_converts_it() {
    for (name, html, markdown) in CASES {
        assert_eq!(html_to_markdown(html), *markdown, "{name}");
    }
}

#[test]
fn seven_hashes_or_a_ten_digit_number_are_no_marker() {
    assert_eq!(
        html_to_markdown("<p>####### x</p><p>1234567890. x</p>"),
        "####### x\n\n1234567890. x"
    );
}

#[test]
fn a_pre_drops_the_line_end_right_after_its_tag() {
    assert_eq!(html_to_markdown("<pre>\nx\n</pre>"), "```\nx\n```");
}

#[test]
fn an_empty_link_or_image_source_keeps_only_the_text() {
    assert_eq!(
        html_to_markdown(r#"<p><a href="">t</a><img src="" alt="a"></p>"#),
        "t"
    );
}

#[test]
fn dropped_elements_inside_a_paragraph_and_whitespace_formatting_go() {
    assert_eq!(
        html_to_markdown("<p>a<svg><text>x</text></svg><b> </b>b</p><noscript>n</noscript>"),
        "a b"
    );
}

/// The paragraphs' texts and the ordered lists' starts of markdown, as
/// the Markdown renderer reads it.
fn read(markdown: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut text = String::new();
    for e in Parser::new_ext(markdown, Options::ENABLE_STRIKETHROUGH) {
        match e {
            Event::Text(t) => text.push_str(&t),
            Event::Start(Tag::List(Some(start))) => out.push(format!("list from {start}")),
            Event::Start(Tag::Heading { .. }) => out.push("heading".into()),
            Event::End(TagEnd::Paragraph | TagEnd::Item) if !text.is_empty() => {
                out.push(std::mem::take(&mut text));
            }
            _ => {}
        }
    }
    out
}

#[test]
fn converted_text_renders_as_the_html_showed_it() {
    let md = html_to_markdown(
        r#"<p>Use *args* and 2 * 3</p><p># not a heading</p><ol start="5"><li>five</li></ol>"#,
    );
    assert_eq!(
        read(&md),
        vec![
            "Use *args* and 2 * 3".to_owned(),
            "# not a heading".to_owned(),
            "list from 5".to_owned(),
            "five".to_owned(),
        ]
    );
}

#[test]
fn the_editor_opens_markdown_as_it_is_html_converted_and_none_empty() {
    assert_eq!(
        editable_text(Some("Do *it* <b>raw</b>"), "MARKDOWN"),
        "Do *it* <b>raw</b>"
    );
    assert_eq!(
        editable_text(Some("<p>Do <em>it</em></p>"), "HTML"),
        "Do *it*"
    );
    // An imported body holding no HTML was written as Markdown.
    assert_eq!(
        editable_text(Some("## Plan\n\n- a_b"), "HTML"),
        "## Plan\n\n- a_b"
    );
    assert_eq!(editable_text(None, "HTML"), "");
}

#[test]
fn only_a_block_tag_br_or_img_opens_an_html_body() {
    for body in ["  <P>x", "<br/>", "<img src=a>", "<h6>", "<hr>", "<ul\n>"] {
        assert!(opens_with_html(body), "{body}");
    }
    for body in [
        "<kbd>x</kbd>",
        "<https://x.example>",
        "<pre_x>",
        "x <p>",
        "<",
        "<span>",
    ] {
        assert!(!opens_with_html(body), "{body}");
    }
}

#[test]
fn paragraphs_inside_other_block_elements_stay_apart() {
    for html in [
        "<section><p>a</p><p>b</p></section>",
        "<article><p>a</p><p>b</p></article>",
        "<main><p>a</p><p>b</p></main>",
        "<span><p>a</p><p>b</p></span>",
        "<section>a</section><section>b</section>",
        "<dl><dt>a</dt><dd>b</dd></dl>",
    ] {
        assert_eq!(html_to_markdown(html), "a\n\nb", "{html}");
    }
}

#[test]
fn a_line_break_in_a_heading_or_a_cell_is_a_space() {
    assert_eq!(html_to_markdown("<h2>a<br>b</h2>"), "## a b");
    assert_eq!(
        html_to_markdown("<table><tr><th>k</th></tr><tr><td>a<br>b</td></tr></table>"),
        "| k |\n| --- |\n| a b |"
    );
}

#[test]
fn a_nested_table_stays_in_its_cell() {
    assert_eq!(
        html_to_markdown(
            "<table><tr><th>k</th></tr><tr><td>x<table><tr><td>a</td><td>b</td></tr></table></td></tr></table>"
        ),
        "| k |\n| --- |\n| x a b |"
    );
}

#[test]
fn a_backtick_in_inline_code_lengthens_its_fence() {
    assert_eq!(html_to_markdown("<p><code>x`y</code></p>"), "``x`y``");
    assert_eq!(html_to_markdown("<p><code>`x</code></p>"), "`` `x ``");
    let md = html_to_markdown("<p><code>a``b`</code></p>");
    assert_eq!(md, "``` a``b` ```");
    let code: Vec<String> = Parser::new(&md)
        .filter_map(|e| match e {
            Event::Code(c) => Some(c.to_string()),
            _ => None,
        })
        .collect();
    assert_eq!(code, ["a``b`"]);
}

#[test]
fn a_code_block_fence_is_longer_than_a_fence_in_its_text() {
    assert_eq!(
        html_to_markdown("<pre>a\n```\nb</pre>"),
        "````\na\n```\nb\n````"
    );
    assert_eq!(html_to_markdown("<pre>a<br>b</pre>"), "```\na\nb\n```");
}

#[test]
fn a_link_or_image_target_ending_early_is_encoded() {
    assert_eq!(
        html_to_markdown(r#"<p><a href="https://x.example/a b(1)<">t</a></p>"#),
        "[t](https://x.example/a%20b%281%29%3C)"
    );
    assert_eq!(
        html_to_markdown(r#"<p><img src="/a b" alt="s"></p>"#),
        "![s](/a%20b)"
    );
    assert_eq!(
        html_to_markdown("<p><a href=\"/a\tb\">t</a></p>"),
        "[t](/a%20b)"
    );
}

#[test]
fn no_heading_past_h6_or_before_h1() {
    assert_eq!(html_to_markdown("<h7>x</h7><h0>y</h0>"), "xy");
}

#[test]
fn inline_formatting_keeps_its_padding_outside_the_marker() {
    assert_eq!(html_to_markdown("<p>a<b> x </b>b</p>"), "a **x** b");
}

#[test]
fn deeply_nested_html_converts_without_overflow() {
    const NESTED: usize = 100_000;
    let html = format!("{}x{}", "<div>".repeat(NESTED), "</div>".repeat(NESTED));
    assert_eq!(html_to_markdown(&html), "x");
}

#[test]
fn a_pre_keeps_a_leading_br_and_drops_only_the_parsers_line_end() {
    assert_eq!(html_to_markdown("<pre><br>a</pre>"), "```\n\na\n```");
    assert_eq!(
        html_to_markdown("<pre><code>\nx</code></pre>"),
        "```\n\nx\n```"
    );
}

#[test]
fn text_after_a_block_in_a_cell_is_one_space_apart() {
    assert_eq!(
        html_to_markdown("<table><tr><td><p>a</p> b</td></tr></table>"),
        "| a b |\n| --- |"
    );
}

#[test]
fn a_heading_in_a_cell_is_apart_from_its_neighbours() {
    assert_eq!(
        html_to_markdown("<table><tr><td>a<h2>b</h2>c</td></tr></table>"),
        "| a b c |\n| --- |"
    );
}

#[test]
fn a_dropped_element_holding_a_table_in_a_cell_is_left_out() {
    assert_eq!(
        html_to_markdown(
            "<table><tr><td>a<noscript><table><tr><td>x</td></tr></table></noscript></td></tr></table>"
        ),
        "| a |\n| --- |"
    );
}

#[test]
fn a_dropped_element_inside_a_pre_is_left_out() {
    assert_eq!(
        html_to_markdown("<pre>a<script>x</script>b</pre>"),
        "```\nab\n```"
    );
}

#[test]
fn a_table_nested_under_a_block_in_a_cell_stays_in_it() {
    assert_eq!(
        html_to_markdown(
            "<table><tr><th>k</th></tr><tr><td><div>x<table><tr><td>a</td><td>b</td></tr></table></div></td></tr></table>"
        ),
        "| k |\n| --- |\n| x a b |"
    );
}

#[test]
fn the_blocks_of_a_cell_stay_apart() {
    assert_eq!(
        html_to_markdown("<table><tr><td><p>a</p><p>b</p>c</td></tr></table>"),
        "| a b c |\n| --- |"
    );
}
