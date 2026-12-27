//! An imported HTML description as Markdown, for the description editor,
//! which writes Markdown: the web app's conversion (`htmlToMarkdown` in
//! Gordon's web/src/lib/description.ts), so both editors open an HTML
//! description as the same text. Blocks are separated by a blank line,
//! inline formatting is kept, any other element gives its text, and what
//! Markdown would read as syntax in the text is escaped, so the Markdown
//! renders as the HTML showed. Where the web app's text would not render
//! so, this one differs: any block element (`<section>`, a `<span>`
//! holding paragraphs) is a block, a heading or a table cell stays on one
//! line, a nested table's rows stay in their cell, a code fence or span
//! outlasts the backticks inside it, a `<br>` in a `<pre>` is a line end,
//! and a link target's spaces, parentheses and `<` are percent-encoded.

use super::dom::{ENDS_PARAGRAPH, Element, Node, parse};

/// The elements dropped with everything inside them.
const DROPPED: [&str; 9] = [
    "script", "style", "template", "iframe", "object", "embed", "noscript", "svg", "math",
];
/// The characters of text that inline Markdown would read as syntax.
const INLINE_SYNTAX: [char; 9] = ['\\', '`', '*', '_', '[', ']', '<', '~', '&'];
/// The most digits of an ordered list's marker (the renderer's bound).
const MAX_LIST_DIGITS: usize = 9;
/// The most '#' of a heading's marker.
const MAX_HEADING: usize = 6;
/// An unordered item's marker.
const BULLET: &str = "- ";
/// The fewest backticks of a code block's fence.
const MIN_FENCE: usize = 3;
/// The characters of a link target that end it early, percent-encoded.
const TARGET_ENDS: [(char, &str); 4] = [(' ', "%20"), ('(', "%28"), (')', "%29"), ('<', "%3C")];

/// The elements an HTML body opens with (the web app's `HTML_OPENER`):
/// block elements, which the imported editor wrapped every body in, and
/// the void `<br>` and `<img>`. Another inline tag or an autolink can
/// open a Markdown line, so neither counts.
const HTML_OPENERS: [&str; 17] = [
    "p",
    "div",
    "ul",
    "ol",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "blockquote",
    "pre",
    "table",
    "hr",
    "br",
    "img",
    "figure",
];

/// The text the description editor opens with: Markdown as it is, an
/// imported body holding no HTML (a Markdown one) as it is too, an HTML
/// one converted, none empty.
pub fn editable_text(description: Option<&str>, format: &str) -> String {
    match description {
        None => String::new(),
        Some(d) if format == "HTML" && opens_with_html(d) => html_to_markdown(d),
        Some(d) => d.to_owned(),
    }
}

/// Whether body opens with one of `HTML_OPENERS`' tags.
pub fn opens_with_html(body: &str) -> bool {
    let Some(rest) = body.trim_start().strip_prefix('<') else {
        return false;
    };
    let end = rest
        .find(|c: char| c.is_whitespace() || matches!(c, '/' | '>'))
        .unwrap_or(rest.len());
    HTML_OPENERS.contains(&rest[..end].to_ascii_lowercase().as_str())
}

/// The Markdown of an HTML fragment.
pub fn html_to_markdown(html: &str) -> String {
    blocks(&parse(html)).trim().to_owned()
}

/// Whether name is dropped with its content.
fn dropped(name: &str) -> bool {
    DROPPED.contains(&name)
}

/// The Markdown of nodes, block elements on lines of their own.
fn blocks(nodes: &[Node]) -> String {
    let mut out = String::new();
    let mut inline = String::new();
    let flush = |out: &mut String, inline: &mut String| {
        let text = prose(inline.trim());
        if !text.is_empty() {
            out.push_str(&text);
            out.push_str("\n\n");
        }
        inline.clear();
    };
    for node in nodes {
        let block = match node {
            Node::Element(e) if dropped(&e.name) => continue,
            Node::Element(e) => block_of(e),
            Node::Text(_) => None,
        };
        let Some(block) = block else {
            inline.push_str(&inline_of(node));
            continue;
        };
        flush(&mut out, &mut inline);
        if !block.is_empty() {
            out.push_str(&block);
            out.push_str("\n\n");
        }
    }
    flush(&mut out, &mut inline);
    out
}

/// The heading level of name (`h1` to `h6`).
fn heading(name: &str) -> Option<usize> {
    let level = name.strip_prefix('h')?.parse::<usize>().ok()?;
    (1..=MAX_HEADING).contains(&level).then_some(level)
}

/// The Markdown of a block element; None for an inline one.
fn block_of(e: &Element) -> Option<String> {
    let name = e.name.as_str();
    if let Some(level) = heading(name) {
        return Some(format!(
            "{} {}",
            "#".repeat(level),
            one_line(&inline_text(e))
        ));
    }
    let block = match name {
        n if dropped(n) => String::new(),
        "p" | "div" => blocks(&e.children).trim().to_owned(),
        "pre" => code_block(e),
        "blockquote" => prefixed(blocks(&e.children).trim(), "> "),
        "ul" | "ol" => list(e, name == "ol"),
        "hr" => "---".into(),
        "table" => table(e),
        n if block_level(n) || holds_block(e) => blocks(&e.children).trim().to_owned(),
        _ => return None,
    };
    Some(block)
}

/// Whether a child of e is a block element, so that e's children are
/// blocks of their own (a `<span>` holding paragraphs).
fn holds_block(e: &Element) -> bool {
    e.elements().any(|c| {
        let n = c.name.as_str();
        heading(n).is_some() || block_level(n) || holds_block(c)
    })
}

/// Whether name is an element a browser shows on lines of its own.
fn block_level(name: &str) -> bool {
    ENDS_PARAGRAPH.contains(&name) || matches!(name, "dt" | "dd" | "li")
}

/// A pre's text in a fence longer than any backtick run starting one of
/// its lines, each br a line end.
fn code_block(e: &Element) -> String {
    let mut text = String::new();
    pre_text(&e.children, &mut text);
    // A parser drops the line end right after <pre>.
    let text = text.strip_prefix('\n').unwrap_or(&text);
    let text = text.strip_suffix('\n').unwrap_or(text);
    let longest = text
        .lines()
        .map(|l| l.trim_start().len() - l.trim_start().trim_start_matches('`').len())
        .max()
        .unwrap_or(0);
    let fence = "`".repeat(MIN_FENCE.max(longest + 1));
    format!("{fence}\n{text}\n{fence}")
}

/// The text of nodes as a pre shows it: br as a line end, dropped
/// elements left out.
fn pre_text(nodes: &[Node], out: &mut String) {
    for n in nodes {
        match n {
            Node::Text(t) => out.push_str(t),
            Node::Element(e) if e.name == "br" => out.push('\n'),
            Node::Element(e) if dropped(&e.name) => {}
            Node::Element(e) => pre_text(&e.children, out),
        }
    }
}

/// An inline code span of text, its fence longer than any backtick run
/// in it, padded when the text starts or ends with a backtick.
fn code_span(text: &str) -> String {
    let mut longest = 0;
    let mut run = 0;
    for c in text.chars() {
        run = if c == '`' { run + 1 } else { 0 };
        longest = longest.max(run);
    }
    let fence = "`".repeat(longest + 1);
    let pad = if text.starts_with('`') || text.ends_with('`') {
        " "
    } else {
        ""
    };
    format!("{fence}{pad}{text}{pad}{fence}")
}

/// A link or image target with what would end it early percent-encoded.
fn target(href: &str) -> String {
    let mut out = String::with_capacity(href.len());
    for c in href.chars() {
        match TARGET_ENDS.iter().find(|(end, _)| *end == c) {
            Some((_, code)) => out.push_str(code),
            None if c.is_whitespace() => out.push_str("%20"),
            None => out.push(c),
        }
    }
    out
}

/// text with its line ends made spaces: a heading or a table cell is one
/// line.
fn one_line(text: &str) -> String {
    text.split('\n')
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Every line of text after prefix (a blank line keeps the prefix
/// without its trailing space).
fn prefixed(text: &str, prefix: &str) -> String {
    text.split('\n')
        .map(|line| {
            if line.is_empty() {
                prefix.trim_end().to_owned()
            } else {
                format!("{prefix}{line}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The first number of an ordered list: its start attribute when it is
/// 1 to 9 digits, else 1.
fn list_start(e: &Element) -> usize {
    let start = e.attr("start").map_or("", str::trim);
    let digits = !start.is_empty()
        && start.len() <= MAX_LIST_DIGITS
        && start.bytes().all(|b| b.is_ascii_digit());
    if digits {
        start.parse().unwrap_or(1)
    } else {
        1
    }
}

/// A list's items, each on its marker (an ol's numbered from its
/// start), what follows its first line indented under it.
fn list(e: &Element, ordered: bool) -> String {
    let first = list_start(e);
    let mut items: Vec<String> = Vec::new();
    for li in e.elements().filter(|c| c.name == "li") {
        let marker = if ordered {
            format!("{}. ", first + items.len())
        } else {
            BULLET.to_owned()
        };
        let body = blocks(&li.children);
        let mut lines = body.trim().lines();
        let head = lines.next().unwrap_or_default();
        let indent = " ".repeat(marker.len());
        let mut item = format!("{marker}{head}");
        for line in lines {
            item.push('\n');
            if !line.is_empty() {
                item.push_str(&indent);
                item.push_str(line);
            }
        }
        items.push(item);
    }
    items.join("\n")
}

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

/// A table cell's Markdown on one line: a table nested in it gives its
/// cells' texts, as a pipe table cannot hold a table.
fn cell_text(cell: &Element) -> String {
    let text: String = cell
        .children
        .iter()
        .map(|n| match n {
            Node::Element(t) if t.name == "table" => {
                let mut rows = Vec::new();
                own_rows(t, &mut rows);
                let cells = rows.iter().flat_map(|r| r.elements()).map(cell_text);
                format!(" {} ", cells.collect::<Vec<_>>().join(" "))
            }
            n => inline_of(n),
        })
        .collect();
    one_line(&text)
}

/// A table's rows as a pipe table, its first row the header.
fn table(e: &Element) -> String {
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

/// An element's inline Markdown on one line.
fn inline_text(e: &Element) -> String {
    inner(e).trim().to_owned()
}

/// The inline Markdown of an element's children.
fn inner(e: &Element) -> String {
    e.children.iter().map(inline_of).collect()
}

/// The Markdown of an inline node: its text with its whitespace
/// collapsed and its syntax escaped, and its formatting.
fn inline_of(node: &Node) -> String {
    let e = match node {
        Node::Text(t) => return escape_inline(&collapse(t)),
        Node::Element(e) => e,
    };
    match e.name.as_str() {
        "br" => "\n".into(),
        "strong" | "b" => wrap(&inner(e), "**"),
        "em" | "i" => wrap(&inner(e), "*"),
        "s" | "del" => wrap(&inner(e), "~~"),
        "code" => code_span(&e.text_content()),
        "a" => match e.attr("href").filter(|h| !h.is_empty()) {
            Some(href) => format!("[{}]({})", inner(e), target(href)),
            None => inner(e),
        },
        "img" => match e.attr("src").filter(|s| !s.is_empty()) {
            Some(src) => format!(
                "![{}]({})",
                escape_inline(e.attr("alt").unwrap_or("")),
                target(src)
            ),
            None => String::new(),
        },
        n if dropped(n) => String::new(),
        _ => block_of(e).unwrap_or_else(|| inner(e)),
    }
}

/// Every run of whitespace as one space.
fn collapse(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut space = false;
    for c in text.chars() {
        if c.is_whitespace() {
            if !space {
                out.push(' ');
            }
            space = true;
        } else {
            out.push(c);
            space = false;
        }
    }
    out
}

/// text with what Markdown would read as inline syntax escaped.
fn escape_inline(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if INLINE_SYNTAX.contains(&c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// A paragraph's lines with a leading block marker escaped, and runs of
/// blank lines (from br) made one.
fn prose(text: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut blanks = 0;
    for line in text.split('\n') {
        blanks = if line.is_empty() { blanks + 1 } else { 0 };
        if blanks < 2 {
            lines.push(escape_ordered(&escape_block(line)));
        }
    }
    lines.join("\n")
}

/// line with the marker of a heading, a setext underline, a quote, a
/// list item or a rule that starts it escaped.
fn escape_block(line: &str) -> String {
    let body = line.trim_start();
    let lead = &line[..line.len() - body.len()];
    let marker_end = if let Some(rest) = body.strip_prefix('=') {
        rest.trim_start_matches('=')
            .trim_end_matches([' ', '\t'])
            .is_empty()
            .then_some(0)
    } else if body.starts_with('#') {
        let hashes = body.len() - body.trim_start_matches('#').len();
        let after = body[hashes..].chars().next();
        (hashes <= MAX_HEADING && after.is_none_or(char::is_whitespace)).then_some(0)
    } else if body.starts_with('>') {
        Some(0)
    } else if body.starts_with(['-', '+']) {
        let after = body[1..].chars().next();
        after
            .is_none_or(|c| c.is_whitespace() || matches!(c, '-' | '+'))
            .then_some(0)
    } else {
        None
    };
    match marker_end {
        Some(_) => format!("{lead}\\{body}"),
        None => line.to_owned(),
    }
}

/// line with the '.' or ')' of an ordered list's marker that starts it
/// escaped.
fn escape_ordered(line: &str) -> String {
    let body = line.trim_start();
    let digits = body.len() - body.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let rest = &body[digits..];
    let marker = rest.starts_with(['.', ')']);
    let after = rest.get(1..).and_then(|r| r.chars().next());
    if (1..=MAX_LIST_DIGITS).contains(&digits) && marker && after.is_none_or(char::is_whitespace) {
        let at = line.len() - rest.len();
        format!("{}\\{}", &line[..at], &line[at..])
    } else {
        line.to_owned()
    }
}

/// text between marker, its surrounding spaces outside them;
/// whitespace-only text as it is, without the marker.
fn wrap(text: &str, marker: &str) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return text.to_owned();
    }
    let lead = if text.starts_with(' ') { " " } else { "" };
    let trail = if text.ends_with(' ') { " " } else { "" };
    format!("{lead}{marker}{trimmed}{marker}{trail}")
}

#[cfg(test)]
#[path = "markdown_test.rs"]
mod tests;
