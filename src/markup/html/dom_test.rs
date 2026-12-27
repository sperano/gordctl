use super::*;

fn text(s: &str) -> Node {
    Node::Text(s.into())
}

fn el(name: &str, children: Vec<Node>) -> Node {
    Node::Element(Element {
        name: name.into(),
        attrs: Vec::new(),
        children,
    })
}

#[test]
fn elements_nest_and_texts_join() {
    assert_eq!(
        parse("a<p>b <b>c</b></p>d"),
        vec![
            text("a"),
            el("p", vec![text("b "), el("b", vec![text("c")])]),
            text("d")
        ]
    );
}

#[test]
fn a_void_element_holds_nothing() {
    assert_eq!(
        parse("<p>a<br>b<img src=x>c</p>"),
        vec![el(
            "p",
            vec![
                text("a"),
                el("br", vec![]),
                text("b"),
                Node::Element(Element {
                    name: "img".into(),
                    attrs: vec![("src".into(), "x".into())],
                    children: vec![],
                }),
                text("c"),
            ]
        )]
    );
}

#[test]
fn a_block_ends_an_open_paragraph() {
    assert_eq!(
        parse("<p>a<span>b<ul><li>c</li></ul>"),
        vec![
            el("p", vec![text("a"), el("span", vec![text("b")])]),
            el("ul", vec![el("li", vec![text("c")])]),
        ]
    );
}

#[test]
fn a_paragraph_in_a_cell_is_not_ended_from_outside_it() {
    assert_eq!(
        parse("<p>a<table><tr><td><p>b<p>c</td></tr></table>"),
        vec![
            el("p", vec![text("a")]),
            el(
                "table",
                vec![el(
                    "tr",
                    vec![el(
                        "td",
                        vec![el("p", vec![text("b")]), el("p", vec![text("c")])]
                    )]
                )]
            ),
        ]
    );
}

#[test]
fn an_item_ends_the_open_item_of_its_own_list_only() {
    assert_eq!(
        parse("<ul><li>a<li>b<ul><li>c<li>d</ul><li>e</ul>"),
        vec![el(
            "ul",
            vec![
                el("li", vec![text("a")]),
                el(
                    "li",
                    vec![
                        text("b"),
                        el(
                            "ul",
                            vec![el("li", vec![text("c")]), el("li", vec![text("d")])]
                        ),
                    ]
                ),
                el("li", vec![text("e")]),
            ]
        )]
    );
}

#[test]
fn rows_and_cells_end_the_open_ones() {
    assert_eq!(
        parse("<table><tr><th>a<td>b<tr><td>c</table>"),
        vec![el(
            "table",
            vec![
                el(
                    "tr",
                    vec![el("th", vec![text("a")]), el("td", vec![text("b")])]
                ),
                el("tr", vec![el("td", vec![text("c")])]),
            ]
        )]
    );
}

#[test]
fn definition_terms_and_descriptions_end_each_other() {
    assert_eq!(
        parse("<dl><dt>a<dd>b<dt>c</dl>"),
        vec![el(
            "dl",
            vec![
                el("dt", vec![text("a")]),
                el("dd", vec![text("b")]),
                el("dt", vec![text("c")]),
            ]
        )]
    );
}

#[test]
fn a_closing_tag_closes_what_it_holds_and_a_stray_one_is_dropped() {
    assert_eq!(
        parse("<div><b>a<i>b</div>c</i>d"),
        vec![
            el(
                "div",
                vec![el("b", vec![text("a"), el("i", vec![text("b")])])]
            ),
            text("cd"),
        ]
    );
}

#[test]
fn text_content_and_descendants_read_the_whole_subtree() {
    let nodes = parse("<table><tbody><tr><td>a<b>b</b></td></tr></tbody></table>");
    let Node::Element(table) = &nodes[0] else {
        panic!("{nodes:?}")
    };
    assert_eq!(table.text_content(), "ab");
    let mut rows = Vec::new();
    table.descendants("tr", &mut rows);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].attr("x"), None);
}
