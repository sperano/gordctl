//! A table as a pipe table, each cell on one line.

use super::super::dom::{Element, Node};
use super::{block_level, dropped, heading, inline_of, inline_text, one_line};

/// The rows of a table, its sections' included, a nested table's not.
fn own_rows<'a>(e: &'a Element, out: &mut Vec<&'a Element>) {
    for c in e.elements() {
        match c.name.as_str() {
            "tr" => out.push(c),
            "table" => {}
            _ => own_rows(c, out),
        }
    }
}

/// A table cell's Markdown on one line: a table nested in it, at any
/// depth, gives its cells' texts, as a pipe table cannot hold a table.
fn cell_text(cell: &Element) -> String {
    let mut text = String::new();
    cell_inline(&cell.children, &mut text);
    one_line(&text)
}

/// The Markdown of a cell's nodes, each block and nested cell apart
/// from what is around it.
fn cell_inline(nodes: &[Node], out: &mut String) {
    for n in nodes {
        match n {
            Node::Element(e) if dropped(&e.name) => {}
            Node::Element(t) if t.name == "table" => {
                let mut rows = Vec::new();
                own_rows(t, &mut rows);
                for cell in rows.iter().flat_map(|r| r.elements()) {
                    push_apart(out, &cell_text(cell));
                }
            }
            Node::Element(e) if holds_table(e) => {
                space(out);
                cell_inline(&e.children, out);
                space(out);
            }
            // A pipe table cell holds no heading: its text alone.
            Node::Element(e) if heading(&e.name).is_some() => push_apart(out, &inline_text(e)),
            Node::Element(e) if block_level(&e.name) => push_apart(out, &inline_of(n)),
            n => {
                let text = inline_of(n);
                // A block before already ended out with a space.
                let text = if out.ends_with(' ') {
                    text.trim_start()
                } else {
                    &text
                };
                out.push_str(text);
            }
        }
    }
}

/// Whether a table is nested anywhere in e.
fn holds_table(e: &Element) -> bool {
    e.elements().any(|c| c.name == "table" || holds_table(c))
}

/// Pushes text on out apart from what is around it.
fn push_apart(out: &mut String, text: &str) {
    space(out);
    out.push_str(text);
    space(out);
}

/// Ends out with a space, unless it is empty or does already.
fn space(out: &mut String) {
    if !out.is_empty() && !out.ends_with(' ') {
        out.push(' ');
    }
}

/// A table's rows as a pipe table, its first row the header.
pub(super) fn table(e: &Element) -> String {
    let mut trs = Vec::new();
    own_rows(e, &mut trs);
    let rows: Vec<Vec<String>> = trs
        .iter()
        .map(|tr| {
            tr.elements()
                .map(|cell| cell_text(cell).replace('|', "\\|"))
                .collect()
        })
        .collect();
    let Some((head, body)) = rows.split_first() else {
        return String::new();
    };
    let line = |cells: &[String]| format!("| {} |", cells.join(" | "));
    let rule: Vec<String> = head.iter().map(|_| "---".to_owned()).collect();
    let mut out = vec![line(head), line(&rule)];
    out.extend(body.iter().map(|r| line(r)));
    out.join("\n")
}
