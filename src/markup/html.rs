//! Imported HTML as the Markdown parser's events, so both formats go
//! through one renderer: block tags open and close blocks, inline tags
//! styles, other tags go (their text stays), entities are decoded. Tags
//! are balanced: a closing tag closes what was opened inside it, one
//! that closes nothing open is dropped, and the end closes the rest.

use pulldown_cmark::{CodeBlockKind, CowStr, Event, HeadingLevel, LinkType, Tag, TagEnd};

mod dom;
pub(super) mod markdown;
mod tokens;

use tokens::{Token, tokens};

/// The events of html.
pub fn events(html: &str) -> Vec<Event<'static>> {
    let mut b = Builder::default();
    for t in tokens(html) {
        b.token(t);
    }
    b.finish()
}

/// What an open element is, to close it.
#[derive(Debug)]
enum Open {
    /// An element of the events: its end.
    Tag(TagEnd),
    /// A `<pre>`: a code block, its text kept as written.
    Pre,
    /// An inline `<code>`: its text, an inline code once closed.
    Code,
    /// A `<script>` or `<style>`: its text goes.
    Hidden,
    /// Anything else: only its text is kept.
    Other,
}

#[derive(Debug, Default)]
struct Builder {
    out: Vec<Event<'static>>,
    open: Vec<(String, Open)>,
    pre: usize,
    hidden: usize,
    /// The inline code being read.
    code: Option<String>,
    /// For each list item open, whether it has its task marker.
    items: Vec<bool>,
}

impl Builder {
    fn token(&mut self, t: Token) {
        match t {
            Token::Text(s) => self.text(s),
            Token::Open { name, attrs } => self.open_tag(name, &attrs),
            Token::Close(name) => self.close_tag(&name),
        }
    }

    fn text(&mut self, s: String) {
        if self.hidden > 0 {
            return;
        }
        if let Some(code) = self.code.as_mut() {
            code.push_str(&s);
        } else if self.pre > 0 {
            self.out.push(Event::Text(s.into()));
        } else {
            let collapsed = s.split_ascii_whitespace().collect::<Vec<_>>().join(" ");
            let lead = s.starts_with(|c: char| c.is_ascii_whitespace());
            let trail = s.ends_with(|c: char| c.is_ascii_whitespace()) && !collapsed.is_empty();
            let text = format!(
                "{}{collapsed}{}",
                if lead { " " } else { "" },
                if trail { " " } else { "" }
            );
            self.out.push(Event::Text(text.into()));
        }
    }

    fn open_tag(&mut self, name: String, attrs: &[(String, String)]) {
        // A block ends an inline code left open; inside one, any other
        // tag is its text only.
        if self.code.is_some() && is_block(&name) {
            self.close_code();
        }
        if self.code.is_some() {
            self.open.push((name, Open::Other));
            return;
        }
        if self.void(&name, attrs) {
            return;
        }
        let open = match name.as_str() {
            "script" | "style" => {
                self.hidden += 1;
                Open::Hidden
            }
            "pre" => {
                self.pre += 1;
                self.start(Tag::CodeBlock(CodeBlockKind::Fenced(CowStr::from(""))));
                Open::Pre
            }
            "code" if self.pre == 0 && self.code.is_none() => {
                self.code = Some(String::new());
                Open::Code
            }
            _ => match block_or_style(&name, attrs) {
                Some(tag) => {
                    let end = tag.to_end();
                    self.start(tag);
                    if end == TagEnd::Item {
                        self.items.push(false);
                        if let Some((_, v)) = attrs.iter().find(|(k, _)| k == "data-checked") {
                            self.task_marker(v == "true");
                        }
                    }
                    Open::Tag(end)
                }
                None => Open::Other,
            },
        };
        self.open.push((name, open));
    }

    /// Handles an element with no content (`<br>`, `<hr>`, `<img>`,
    /// `<input>`); false for any other.
    fn void(&mut self, name: &str, attrs: &[(String, String)]) -> bool {
        let attr = |k: &str| attrs.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
        match name {
            "br" => self.push(Event::HardBreak),
            "hr" => self.push(Event::Rule),
            "img" => {
                let alt = attr("alt").unwrap_or_default();
                if !alt.is_empty() {
                    self.text(alt.to_string());
                }
            }
            "input" if attr("type") == Some("checkbox") => {
                self.task_marker(attr("checked").is_some());
            }
            "input" | "meta" | "link" | "wbr" | "source" | "col" => {}
            _ => return false,
        }
        true
    }

    /// Marks the innermost list item a task, unless it already is one.
    fn task_marker(&mut self, checked: bool) {
        if let Some(marked) = self.items.last_mut().filter(|m| !**m) {
            *marked = true;
            self.out.push(Event::TaskListMarker(checked));
        }
    }

    fn push(&mut self, e: Event<'static>) {
        if self.hidden == 0 {
            self.out.push(e);
        }
    }

    fn start(&mut self, tag: Tag<'static>) {
        self.push(Event::Start(tag));
    }

    /// Closes the innermost element named name and every one opened
    /// inside it; nothing when none is open.
    fn close_tag(&mut self, name: &str) {
        let Some(at) = self.open.iter().rposition(|(n, _)| n == name) else {
            return;
        };
        while self.open.len() > at {
            self.close_last();
        }
    }

    /// Closes the inline code open and every element opened inside it,
    /// a nested `<code>` included.
    fn close_code(&mut self) {
        if let Some(at) = self.open.iter().rposition(|(_, o)| matches!(o, Open::Code)) {
            while self.open.len() > at {
                self.close_last();
            }
        }
    }

    fn close_last(&mut self) {
        let Some((_, open)) = self.open.pop() else {
            return;
        };
        match open {
            Open::Tag(end) => {
                if end == TagEnd::Item {
                    self.items.pop();
                }
                self.push(Event::End(end));
            }
            Open::Pre => {
                self.pre -= 1;
                self.push(Event::End(TagEnd::CodeBlock));
            }
            Open::Code => {
                let code = self.code.take().unwrap_or_default();
                self.push(Event::Code(code.into()));
            }
            Open::Hidden => self.hidden -= 1,
            Open::Other => {}
        }
    }

    fn finish(mut self) -> Vec<Event<'static>> {
        while !self.open.is_empty() {
            self.close_last();
        }
        self.out
    }
}

/// The block or inline element of the events a tag opens, if any.
fn block_or_style(name: &str, attrs: &[(String, String)]) -> Option<Tag<'static>> {
    let attr = |k: &str| attrs.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
    Some(match name {
        "p" | "div" | "details" | "summary" | "figure" | "figcaption" => Tag::Paragraph,
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => Tag::Heading {
            level: heading_level(name),
            id: None,
            classes: Vec::new(),
            attrs: Vec::new(),
        },
        "blockquote" => Tag::BlockQuote(None),
        "ul" => Tag::List(None),
        "ol" => Tag::List(Some(
            attr("start")
                .and_then(|s| s.trim().parse().ok())
                .unwrap_or(1),
        )),
        "li" => Tag::Item,
        "table" => Tag::Table(Vec::new()),
        "thead" => Tag::TableHead,
        "tr" => Tag::TableRow,
        "th" | "td" => Tag::TableCell,
        "strong" | "b" => Tag::Strong,
        "em" | "i" => Tag::Emphasis,
        "s" | "del" | "strike" => Tag::Strikethrough,
        "a" => Tag::Link {
            link_type: LinkType::Inline,
            dest_url: attr("href")?.into(),
            title: CowStr::from(""),
            id: CowStr::from(""),
        },
        _ => return None,
    })
}

/// Whether a tag opens or is a block (which an inline code cannot hold).
fn is_block(name: &str) -> bool {
    matches!(
        name,
        "p" | "div"
            | "details"
            | "summary"
            | "figure"
            | "figcaption"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "blockquote"
            | "ul"
            | "ol"
            | "li"
            | "table"
            | "thead"
            | "tbody"
            | "tr"
            | "th"
            | "td"
            | "pre"
            | "hr"
    )
}

fn heading_level(name: &str) -> HeadingLevel {
    match name {
        "h1" => HeadingLevel::H1,
        "h2" => HeadingLevel::H2,
        "h3" => HeadingLevel::H3,
        "h4" => HeadingLevel::H4,
        "h5" => HeadingLevel::H5,
        _ => HeadingLevel::H6,
    }
}

#[cfg(test)]
#[path = "html_test.rs"]
mod tests;
