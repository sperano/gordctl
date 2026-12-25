use super::*;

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
fn script_and_style_text_is_skipped_raw_up_to_its_closing_tag() {
    assert_eq!(
        tokens("<script>if(a<b)x()</SCRIPT><p>after</p>"),
        vec![
            open("script", &[]),
            Token::Close("script".into()),
            open("p", &[]),
            Token::Text("after".into()),
            Token::Close("p".into()),
        ]
    );
    assert_eq!(
        tokens("<style>a<b{}</style>z"),
        vec![
            open("style", &[]),
            Token::Close("style".into()),
            Token::Text("z".into())
        ]
    );
    assert_eq!(tokens("<script>x<y"), vec![open("script", &[])]);
}

#[test]
fn raw_text_skips_tags_and_other_closings_up_to_its_own() {
    assert_eq!(
        tokens("<script></b></scrip><b>é</sCrIpT>z"),
        vec![
            open("script", &[]),
            Token::Close("script".into()),
            Token::Text("z".into())
        ]
    );
    assert_eq!(tokens("<style>a</"), vec![open("style", &[])]);
    assert_eq!(
        tokens("<script></scriptx></script >z"),
        vec![
            open("script", &[]),
            Token::Close("script".into()),
            Token::Text("z".into())
        ]
    );
    assert_eq!(
        tokens("<style>a</style"),
        vec![open("style", &[]), Token::Text("</style".into())]
    );
    for after_name in ["\t", "\n", "/"] {
        assert_eq!(
            tokens(&format!("<script></scriptx></script{after_name}>z")),
            vec![
                open("script", &[]),
                Token::Close("script".into()),
                Token::Text("z".into())
            ],
            "closing name followed by {after_name:?}"
        );
    }
}

#[test]
fn a_closing_name_ends_at_a_slash() {
    assert_eq!(
        tokens("<b>x</b/>"),
        vec![
            open("b", &[]),
            Token::Text("x".into()),
            Token::Close("b".into())
        ]
    );
}

#[test]
fn a_quote_inside_an_unquoted_value_opens_no_quoted_value() {
    assert_eq!(
        tokens("<p class=it's>hi</p><p>more</p>"),
        vec![
            open("p", &[("class", "it's")]),
            Token::Text("hi".into()),
            Token::Close("p".into()),
            open("p", &[]),
            Token::Text("more".into()),
            Token::Close("p".into()),
        ]
    );
    assert_eq!(
        tokens(r#"<a href = "x>y">t</a>"#),
        vec![
            open("a", &[("href", "x>y")]),
            Token::Text("t".into()),
            Token::Close("a".into()),
        ]
    );
}

#[test]
fn a_numeric_reference_past_the_bound_stays_as_written() {
    assert_eq!(decode_entities("&#0000000000065;"), "&#0000000000065;");
    assert_eq!(decode_entities("&#000000065;"), "A");
}
