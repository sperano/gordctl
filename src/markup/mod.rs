//! Markdown and imported HTML as styled lines: both are read into the
//! Markdown parser's events (`html` makes them from HTML) and drawn by
//! one renderer. Bare `http` and `https` URLs in the text are links, as
//! GitHub shows them.

mod html;
mod render;
mod table;
mod wrap;

use pulldown_cmark::{CowStr, Event, LinkType, Options, Parser, Tag, TagEnd};
use ratatui::text::Line;

use crate::text::printable;

pub use html::markdown::{editable_text, opens_with_html};

/// The URL schemes a bare URL of the text is a link with.
const BARE_SCHEMES: [&str; 2] = ["https://", "http://"];
/// Taken off the end of a bare URL: the sentence's, not the URL's.
const TRAILING_PUNCTUATION: &[char] = &['.', ',', ':', ';', '!', '?', '\'', '"', '*', '_'];

/// How a body is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Markdown,
    /// Imported from Vikunja.
    Html,
}

impl Format {
    /// The format of a task's description (its `descriptionFormat`).
    pub fn of_description(format: &str) -> Self {
        if format == "HTML" {
            Self::Html
        } else {
            Self::Markdown
        }
    }

    /// The format of a transcript entry from source: imported ones are
    /// HTML.
    pub fn of_entry(source: &str) -> Self {
        if source == "vikunja" {
            Self::Html
        } else {
            Self::Markdown
        }
    }
}

/// A link of a body: its text and where it goes, both printable, the URL
/// without any control character.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub text: String,
    pub url: String,
}

/// src, written in format, as lines width columns wide.
pub fn render(src: &str, format: Format, width: usize) -> Vec<Line<'static>> {
    render::render(events(src, format), width)
}

/// The links of src, in order; a link without text is named by its URL.
pub fn links(src: &str, format: Format) -> Vec<Link> {
    let mut out = Vec::new();
    let mut open: Option<(String, String)> = None;
    for e in events(src, format) {
        match (e, open.as_mut()) {
            (Event::Start(Tag::Link { dest_url, .. }), None) => {
                open = Some((without_controls(&dest_url), String::new()));
            }
            (Event::Text(t) | Event::Code(t), Some((_, text))) => text.push_str(&printable(&t)),
            (Event::SoftBreak | Event::HardBreak, Some((_, text))) => text.push(' '),
            (Event::End(TagEnd::Link), Some(_)) => {
                let (url, text) = open.take().unwrap_or_default();
                let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
                let text = if text.is_empty() { url.clone() } else { text };
                out.push(Link { text, url });
            }
            _ => {}
        }
    }
    out
}

/// url without its control characters, newline and tab included: none
/// belongs in a URL handed to the opener.
fn without_controls(url: &str) -> String {
    url.chars().filter(|c| !c.is_control()).collect()
}

/// The events of src: an HTML block of Markdown is read as HTML, an
/// inline tag goes but a `<br>`, which breaks the line.
fn events(src: &str, format: Format) -> Vec<Event<'static>> {
    let raw = match format {
        Format::Html => html::events(src),
        Format::Markdown => markdown_events(src),
    };
    autolink(merge_text(raw))
}

fn options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_FOOTNOTES
}

fn markdown_events(src: &str) -> Vec<Event<'static>> {
    let mut out = Vec::new();
    let mut block: Option<String> = None;
    for e in Parser::new_ext(src, options()) {
        match e {
            Event::Start(Tag::HtmlBlock) => block = Some(String::new()),
            Event::End(TagEnd::HtmlBlock) => {
                out.extend(html::events(&block.take().unwrap_or_default()));
            }
            Event::Html(s) => match block.as_mut() {
                Some(b) => b.push_str(&s),
                None => out.extend(html::events(&s)),
            },
            Event::InlineHtml(s) => {
                if is_line_break(&s) {
                    out.push(Event::HardBreak);
                }
            }
            e => out.push(e.into_static()),
        }
    }
    out
}

/// Whether an inline tag is `<br>` (`<br/>`, `<BR />`, `<br class="x">`).
fn is_line_break(tag: &str) -> bool {
    let inner = tag.strip_prefix('<').unwrap_or(tag);
    let name = inner
        .split(|c: char| c.is_whitespace() || matches!(c, '/' | '>'))
        .next()
        .unwrap_or_default();
    name.eq_ignore_ascii_case("br")
}

/// events with each run of texts joined into one, so a URL the parser
/// split is found whole.
fn merge_text(events: Vec<Event<'static>>) -> Vec<Event<'static>> {
    let mut out: Vec<Event<'static>> = Vec::with_capacity(events.len());
    for e in events {
        match (out.last_mut(), e) {
            (Some(Event::Text(prev)), Event::Text(t)) => {
                *prev = CowStr::from(format!("{prev}{t}"));
            }
            (_, e) => out.push(e),
        }
    }
    out
}

/// events with the bare URLs of their text (outside links, images and
/// code) made links.
fn autolink(events: Vec<Event<'static>>) -> Vec<Event<'static>> {
    let mut out = Vec::with_capacity(events.len());
    let mut inside = 0usize;
    for e in events {
        match &e {
            Event::Start(Tag::Link { .. } | Tag::Image { .. } | Tag::CodeBlock(_)) => inside += 1,
            Event::End(TagEnd::Link | TagEnd::Image | TagEnd::CodeBlock) => {
                inside = inside.saturating_sub(1);
            }
            Event::Text(t) if inside == 0 => {
                split_urls(t, &mut out);
                continue;
            }
            _ => {}
        }
        out.push(e);
    }
    out
}

/// text's events: its bare URLs as links, the rest as text.
fn split_urls(text: &str, out: &mut Vec<Event<'static>>) {
    let mut rest = text;
    while let Some((start, len)) = find_url(rest) {
        if start > 0 {
            out.push(Event::Text(rest[..start].to_string().into()));
        }
        let url = &rest[start..start + len];
        out.push(Event::Start(Tag::Link {
            link_type: LinkType::Autolink,
            dest_url: url.to_string().into(),
            title: CowStr::from(""),
            id: CowStr::from(""),
        }));
        out.push(Event::Text(url.to_string().into()));
        out.push(Event::End(TagEnd::Link));
        rest = &rest[start + len..];
    }
    if !rest.is_empty() {
        out.push(Event::Text(rest.to_string().into()));
    }
}

/// The byte and length of the first bare URL of text: a scheme of
/// `BARE_SCHEMES` at a word's start, then up to whitespace or '<', less
/// trailing punctuation and a ')' it does not open.
fn find_url(text: &str) -> Option<(usize, usize)> {
    let mut starts: Vec<(usize, usize)> = BARE_SCHEMES
        .iter()
        .flat_map(|s| text.match_indices(s).map(|(i, m)| (i, m.len())))
        .filter(|&(i, _)| at_word_start(text, i))
        .collect();
    starts.sort_unstable();
    starts
        .into_iter()
        .find_map(|(start, scheme)| url_length(&text[start..], scheme).map(|len| (start, len)))
}

/// The length of the URL tail starts with, its scheme scheme bytes
/// long; None when nothing follows the scheme.
fn url_length(tail: &str, scheme: usize) -> Option<usize> {
    let mut end = tail
        .find(|c: char| c.is_whitespace() || c == '<')
        .unwrap_or(tail.len());
    loop {
        let url = &tail[..end];
        let unopened = url.ends_with(')') && url.matches(')').count() > url.matches('(').count();
        if url.ends_with(TRAILING_PUNCTUATION) || unopened {
            end -= 1;
        } else {
            break;
        }
    }
    (end > scheme).then_some(end)
}

fn at_word_start(text: &str, i: usize) -> bool {
    text[..i]
        .chars()
        .next_back()
        .is_none_or(|c| !c.is_alphanumeric())
}

#[cfg(test)]
#[path = "mod_test.rs"]
mod tests;
