use super::*;

fn link(text: &str, url: &str) -> Link {
    Link {
        text: text.into(),
        url: url.into(),
    }
}

fn shown(src: &str, format: Format) -> Vec<String> {
    render(src, format, 80)
        .iter()
        .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
        .collect()
}

#[test]
fn the_links_of_markdown_in_order_with_their_text() {
    assert_eq!(
        links(
            "[the *docs*](https://x.y/d) and <https://a.b> and [](mailto:me@x.y)",
            Format::Markdown
        ),
        vec![
            link("the docs", "https://x.y/d"),
            link("https://a.b", "https://a.b"),
            link("mailto:me@x.y", "mailto:me@x.y"),
        ]
    );
}

#[test]
fn the_links_of_html() {
    assert_eq!(
        links(
            r#"<p><a href="https://x.y/?a=1&amp;b=2">go <b>there</b></a></p>"#,
            Format::Html
        ),
        vec![link("go there", "https://x.y/?a=1&b=2")]
    );
}

#[test]
fn bare_urls_are_links_less_the_sentences_punctuation() {
    assert_eq!(
        links(
            "see https://x.y/a_b, (https://w.org/wiki/A_(b)) and http://p.q. Not xhttps://no.pe",
            Format::Markdown
        ),
        vec![
            link("https://x.y/a_b", "https://x.y/a_b"),
            link("https://w.org/wiki/A_(b)", "https://w.org/wiki/A_(b)"),
            link("http://p.q", "http://p.q"),
        ]
    );
    assert_eq!(
        shown("see https://x.y/a, ok", Format::Markdown),
        vec!["see https://x.y/a, ok"]
    );
}

#[test]
fn a_scheme_alone_is_not_a_link_but_a_later_url_is() {
    assert_eq!(
        links("https:// then https://x.y", Format::Markdown),
        vec![link("https://x.y", "https://x.y")]
    );
}

#[test]
fn urls_in_code_and_inside_links_are_not_linked_again() {
    assert_eq!(
        links(
            "`https://in.code` [https://t.x](https://u.x)\n\n```\nhttps://block\n```",
            Format::Markdown
        ),
        vec![link("https://t.x", "https://u.x")]
    );
    assert_eq!(
        links(
            "<p>https://bare.html</p><pre>https://pre</pre>",
            Format::Html
        ),
        vec![link("https://bare.html", "https://bare.html")]
    );
}

#[test]
fn a_links_text_and_url_lose_their_control_characters() {
    assert_eq!(
        links("[a\u{1b}b](https://x.y/&#7;z)", Format::Markdown),
        vec![link("ab", "https://x.y/z")]
    );
    assert_eq!(
        links("<a href=\"https://x.y/&#27;z\">a&#155;b</a>", Format::Html),
        vec![link("ab", "https://x.y/z")]
    );
}

#[test]
fn a_links_url_loses_newlines_and_tabs_too() {
    assert_eq!(
        links("<a href=\"https://x.y/&#10;a&#9;z\">go</a>", Format::Html),
        vec![link("go", "https://x.y/az")]
    );
}

#[test]
fn formats_follow_the_description_format_and_the_entry_source() {
    assert_eq!(Format::of_description("HTML"), Format::Html);
    assert_eq!(Format::of_description("MARKDOWN"), Format::Markdown);
    assert_eq!(Format::of_description(""), Format::Markdown);
    assert_eq!(Format::of_entry("vikunja"), Format::Html);
    assert_eq!(Format::of_entry("github"), Format::Markdown);
}

#[test]
fn a_line_break_tag_is_told_apart() {
    assert!(is_line_break("<br>"));
    assert!(is_line_break("<BR />"));
    assert!(is_line_break("<br/>"));
    assert!(is_line_break(r#"<br class="x">"#));
    assert!(is_line_break("<br\tstyle=a>"));
    assert!(!is_line_break("</br>"));
    assert!(!is_line_break("<bra>"));
    assert!(!is_line_break("<b>"));
}
