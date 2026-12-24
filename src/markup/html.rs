//! Imported HTML as the Markdown parser's events, so both formats go
//! through one renderer: block tags open and close blocks, inline tags
//! styles, other tags go (their text stays), entities are decoded. Tags
//! are balanced: a closing tag closes what was opened inside it, one
//! that closes nothing open is dropped, and the end closes the rest.

use pulldown_cmark::{CodeBlockKind, CowStr, Event, HeadingLevel, LinkType, Tag, TagEnd};

/// The longest tag read: past it, the rest of the body is kept as text.
const MAX_TAG_CHARS: usize = 1024;
/// The longest entity read (`&thetasym;`, `&#x10FFFF;`).
const MAX_ENTITY_CHARS: usize = 10;

/// A tag or the text between tags.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Token {
    Text(String),
    Open {
        name: String,
        attrs: Vec<(String, String)>,
    },
    Close(String),
}

/// The events of html.
pub fn events(html: &str) -> Vec<Event<'static>> {
    let mut b = Builder::default();
    for t in tokens(html) {
        b.token(t);
    }
    b.finish()
}

/// html's tags and texts; comments, doctypes and processing
/// instructions go.
pub fn tokens(html: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(start) = rest.find('<') {
        push_text(&mut out, &rest[..start]);
        let after = &rest[start + 1..];
        if let Some(comment) = after.strip_prefix("!--") {
            rest = comment.find("-->").map_or("", |e| &comment[e + 3..]);
            continue;
        }
        if !opens_tag(after) {
            push_text(&mut out, "<");
            rest = after;
            continue;
        }
        let Some(end) = tag_end(after) else {
            push_text(&mut out, &rest[start..]);
            return out;
        };
        out.extend(tag(&after[..end]));
        rest = &after[end + 1..];
    }
    push_text(&mut out, rest);
    out
}

/// Whether the text after a '<' starts a tag (`<p`, `</p`, `<!x`, `<?`),
/// not a bare '<' of the text ("x < 3").
fn opens_tag(after: &str) -> bool {
    after
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || matches!(c, '/' | '!' | '?'))
}

/// The byte of the '>' ending the tag after a '<', outside quoted
/// values, within `MAX_TAG_CHARS`.
fn tag_end(after: &str) -> Option<usize> {
    let mut quote = None;
    for (n, (i, c)) in after.char_indices().enumerate() {
        if n > MAX_TAG_CHARS {
            return None;
        }
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (None, '"' | '\'') => quote = Some(c),
            (None, '>') => return Some(i),
            _ => {}
        }
    }
    None
}

/// The tag inside `<...>`; None for `<!...>` and `<?...>`.
fn tag(inner: &str) -> Option<Token> {
    if let Some(close) = inner.strip_prefix('/') {
        let name = close.split(|c: char| c.is_whitespace()).next()?;
        return Some(Token::Close(name.to_ascii_lowercase()));
    }
    if inner.starts_with(['!', '?']) {
        return None;
    }
    let end = inner
        .find(|c: char| c.is_whitespace() || c == '/')
        .unwrap_or(inner.len());
    Some(Token::Open {
        name: inner[..end].to_ascii_lowercase(),
        attrs: attrs(&inner[end..]),
    })
}

/// A tag's attributes, names lower-cased, values decoded.
fn attrs(mut s: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    loop {
        s = s.trim_start_matches(|c: char| c.is_whitespace() || c == '/');
        if s.is_empty() {
            return out;
        }
        let end = s
            .find(|c: char| c.is_whitespace() || matches!(c, '=' | '/'))
            .unwrap_or(s.len());
        let name = s[..end].to_ascii_lowercase();
        s = s[end..].trim_start();
        let mut value = String::new();
        if let Some(v) = s.strip_prefix('=') {
            let (raw, rest) = attr_value(v.trim_start());
            value = decode_entities(raw);
            s = rest;
        }
        out.push((name, value));
    }
}

/// A value (quoted or not) and what follows it.
fn attr_value(s: &str) -> (&str, &str) {
    if let Some(q) = s.chars().next().filter(|c| matches!(c, '"' | '\'')) {
        let body = &s[1..];
        return body
            .find(q)
            .map_or((body, ""), |e| (&body[..e], &body[e + 1..]));
    }
    let end = s.find(char::is_whitespace).unwrap_or(s.len());
    (&s[..end], &s[end..])
}

fn push_text(out: &mut Vec<Token>, raw: &str) {
    if raw.is_empty() {
        return;
    }
    let text = decode_entities(raw);
    if let Some(Token::Text(t)) = out.last_mut() {
        t.push_str(&text);
    } else {
        out.push(Token::Text(text));
    }
}

/// s with its character references decoded: the common named ones and
/// every numeric one; anything else stays as written.
pub fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        let decoded = after
            .char_indices()
            .take(MAX_ENTITY_CHARS + 1)
            .find(|(_, c)| *c == ';')
            .and_then(|(end, _)| entity(&after[..end]).map(|c| (c, end)));
        if let Some((c, end)) = decoded {
            out.push(c);
            rest = &after[end + 1..];
        } else {
            out.push('&');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

fn entity(name: &str) -> Option<char> {
    if let Some(num) = name.strip_prefix('#') {
        let code = match num.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => num.parse().ok()?,
        };
        return Some(char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER));
    }
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{a0}',
        "ndash" => '–',
        "mdash" => '—',
        "hellip" => '…',
        "lsquo" => '‘',
        "rsquo" => '’',
        "ldquo" => '“',
        "rdquo" => '”',
        "bull" => '•',
        "middot" => '·',
        "copy" => '©',
        "rarr" => '→',
        "larr" => '←',
        _ => return None,
    })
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
        // An inline code is its text only.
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
