use pulldown_cmark::{CodeBlockKind, CowStr, Event, LinkType, Tag, TagEnd};

use super::*;

fn text(s: &str) -> Event<'static> {
    Event::Text(s.to_string().into())
}

fn open(name: &str, attrs: &[(&str, &str)]) -> Token {
    Token::Open {
        name: name.into(),
        attrs: attrs
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect(),
    }
}

#[test]
fn tags_attributes_and_text_are_read() {
    assert_eq!(
        tokens(r#"<A HREF="x?a=1&amp;b=2" title='a > b' data-x=y checked>t</a>"#),
        vec![
            open(
                "a",
                &[
                    ("href", "x?a=1&b=2"),
                    ("title", "a > b"),
                    ("data-x", "y"),
                    ("checked", "")
                ]
            ),
            Token::Text("t".into()),
            Token::Close("a".into()),
        ]
    );
    assert_eq!(tokens("<br/>"), vec![open("br", &[])]);
}

#[test]
fn a_bare_less_than_comments_and_doctypes() {
    assert_eq!(
        tokens("<!DOCTYPE html>if x < 3 <!-- c --> and <3"),
        vec![Token::Text("if x < 3  and <3".into())]
    );
    assert_eq!(
        tokens("a <!-- never closed"),
        vec![Token::Text("a ".into())]
    );
    assert_eq!(tokens("tail <"), vec![Token::Text("tail <".into())]);
}

#[test]
fn a_tag_without_its_end_or_past_the_bound_is_kept_as_text() {
    assert_eq!(tokens("a <b and c"), vec![Token::Text("a <b and c".into())]);
    let long = format!("<{}>x", "a".repeat(MAX_TAG_CHARS + 1));
    assert_eq!(tokens(&long), vec![Token::Text(long.clone())]);
    let at_bound = format!("<{}>x", "a".repeat(MAX_TAG_CHARS));
    assert_eq!(
        tokens(&at_bound),
        vec![
            open(&"a".repeat(MAX_TAG_CHARS), &[]),
            Token::Text("x".into())
        ]
    );
}

#[test]
fn entities_are_decoded_and_unknown_ones_kept() {
    assert_eq!(
        decode_entities("&lt;a&gt; &amp;amp; &#65;&#x42;&#X43; &nbsp;&mdash; &bogus; & x &#xD800;"),
        "<a> &amp; ABC \u{a0}— &bogus; & x \u{fffd}"
    );
    assert_eq!(decode_entities("&ampno semicolon"), "&ampno semicolon");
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
