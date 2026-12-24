use pulldown_cmark::{CodeBlockKind, CowStr, Event, LinkType, Tag, TagEnd};

use super::*;

fn text(s: &str) -> Event<'static> {
    Event::Text(s.to_string().into())
}

#[test]
fn blocks_and_styles_become_the_parsers_events() {
    assert_eq!(
        events(r#"<p>a <strong>b</strong> <a href="https://x.y">l</a></p>"#),
        vec![
            Event::Start(Tag::Paragraph),
            text("a "),
            Event::Start(Tag::Strong),
            text("b"),
            Event::End(TagEnd::Strong),
            text(" "),
            Event::Start(Tag::Link {
                link_type: LinkType::Inline,
                dest_url: "https://x.y".into(),
                title: CowStr::from(""),
                id: CowStr::from(""),
            }),
            text("l"),
            Event::End(TagEnd::Link),
            Event::End(TagEnd::Paragraph),
        ]
    );
}

#[test]
fn tags_are_balanced() {
    assert_eq!(
        events("<p><em>a</p></b>b"),
        vec![
            Event::Start(Tag::Paragraph),
            Event::Start(Tag::Emphasis),
            text("a"),
            Event::End(TagEnd::Emphasis),
            Event::End(TagEnd::Paragraph),
            text("b"),
        ]
    );
    assert_eq!(
        events("<ul><li>x"),
        vec![
            Event::Start(Tag::List(None)),
            Event::Start(Tag::Item),
            text("x"),
            Event::End(TagEnd::Item),
            Event::End(TagEnd::List(false)),
        ]
    );
}

#[test]
fn whitespace_collapses_but_in_pre_and_code_collects_its_text() {
    assert_eq!(
        events("<p> a \n\n b </p><pre>x\n  <b>y</b></pre><code>c <i>d</i></code>"),
        vec![
            Event::Start(Tag::Paragraph),
            text(" a b "),
            Event::End(TagEnd::Paragraph),
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced("".into()))),
            text("x\n  "),
            Event::Start(Tag::Strong),
            text("y"),
            Event::End(TagEnd::Strong),
            Event::End(TagEnd::CodeBlock),
            Event::Code("c d".into()),
        ]
    );
}

#[test]
fn scripts_and_styles_are_dropped() {
    assert_eq!(
        events("<style>p{}</style><script>x()<b>y</b></script>z"),
        vec![text("z")]
    );
}

#[test]
fn a_task_item_is_marked_once() {
    let tiptap = r#"<ul><li data-checked="true"><label><input type="checkbox" checked="checked"></label><p>t</p></li><li><input type="checkbox">u</li></ul>"#;
    let markers: Vec<_> = events(tiptap)
        .into_iter()
        .filter(|e| matches!(e, Event::TaskListMarker(_)))
        .collect();
    assert_eq!(
        markers,
        vec![Event::TaskListMarker(true), Event::TaskListMarker(false)]
    );
    assert!(
        !events(r#"<p><input type="checkbox"></p>"#)
            .iter()
            .any(|e| matches!(e, Event::TaskListMarker(_)))
    );
}

#[test]
fn void_elements_and_list_numbers() {
    assert_eq!(
        events(
            r#"a<br>b<hr><img alt="pic" src="x.png"><img src="y.png"><ol start="3"><li>c</li></ol><ol start="x"></ol>"#
        ),
        vec![
            text("a"),
            Event::HardBreak,
            text("b"),
            Event::Rule,
            text("pic"),
            Event::Start(Tag::List(Some(3))),
            Event::Start(Tag::Item),
            text("c"),
            Event::End(TagEnd::Item),
            Event::End(TagEnd::List(true)),
            Event::Start(Tag::List(Some(1))),
            Event::End(TagEnd::List(true)),
        ]
    );
}

#[test]
fn an_anchor_without_href_keeps_only_its_text() {
    assert_eq!(events("<a name=x>t</a>"), vec![text("t")]);
}

#[test]
fn scripts_with_a_less_than_keep_the_body_after_them() {
    assert_eq!(
        events("<script>if(a<b){}</script><p>kept</p>"),
        vec![
            Event::Start(Tag::Paragraph),
            text("kept"),
            Event::End(TagEnd::Paragraph),
        ]
    );
}

#[test]
fn a_block_ends_an_inline_code_left_open() {
    assert_eq!(
        events("<code>x<p>y</p>z"),
        vec![
            Event::Code("x".into()),
            Event::Start(Tag::Paragraph),
            text("y"),
            Event::End(TagEnd::Paragraph),
            text("z"),
        ]
    );
    assert_eq!(
        events("<code>a<b>b</b></code>"),
        vec![Event::Code("ab".into())]
    );
}

#[test]
fn every_block_tag_ends_an_inline_code_left_open() {
    for name in [
        "p",
        "div",
        "details",
        "summary",
        "figure",
        "figcaption",
        "h1",
        "h6",
        "blockquote",
        "ul",
        "ol",
        "li",
        "table",
        "thead",
        "tbody",
        "tr",
        "th",
        "td",
        "pre",
        "hr",
    ] {
        let got = events(&format!("<code>x<{name}>y"));
        assert_eq!(got.first(), Some(&Event::Code("x".into())), "<{name}>");
        assert!(
            got.iter().all(|e| *e != Event::Code("xy".into())),
            "<{name}> left y in the code"
        );
    }
}

#[test]
fn a_block_ends_an_inline_code_holding_a_nested_code() {
    assert_eq!(
        events("<code>a<code>b<p>c</p>"),
        vec![
            Event::Code("ab".into()),
            Event::Start(Tag::Paragraph),
            text("c"),
            Event::End(TagEnd::Paragraph),
        ]
    );
}

#[test]
fn strikethrough_tags_strike_their_text() {
    let struck = |s: &str| {
        vec![
            Event::Start(Tag::Strikethrough),
            text(s),
            Event::End(TagEnd::Strikethrough),
        ]
    };
    assert_eq!(
        events("<s>a</s><del>b</del><strike>c</strike>"),
        [struck("a"), struck("b"), struck("c")].concat()
    );
}

#[test]
fn each_heading_tag_has_its_level() {
    let levels: Vec<_> = events("<h1>a</h1><h2>b</h2><h3>c</h3><h4>d</h4><h5>e</h5><h6>f</h6>")
        .into_iter()
        .filter_map(|e| match e {
            Event::Start(Tag::Heading { level, .. }) => Some(level),
            _ => None,
        })
        .collect();
    assert_eq!(
        levels,
        vec![
            HeadingLevel::H1,
            HeadingLevel::H2,
            HeadingLevel::H3,
            HeadingLevel::H4,
            HeadingLevel::H5,
            HeadingLevel::H6
        ]
    );
}
