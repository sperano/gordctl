//! HTML read as tags and texts, entities decoded; the text of `<script>`
//! and `<style>` is skipped raw.

/// The longest tag read: past it, the rest of the body is kept as text.
const MAX_TAG_CHARS: usize = 1024;
/// The longest entity read (`&thetasym;`, `&#x10FFFF;`).
const MAX_ENTITY_CHARS: usize = 10;
/// The elements whose text is read raw, up to their closing tag.
const RAW_TEXT: [&str; 2] = ["script", "style"];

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
        let t = tag(&after[..end]);
        rest = &after[end + 1..];
        if let Some(Token::Open { name, .. }) = &t
            && RAW_TEXT.contains(&name.as_str())
        {
            rest = skip_raw_text(rest, name);
        }
        out.extend(t);
    }
    push_text(&mut out, rest);
    out
}

/// rest from the first `</name` (any case) that ends the name (a space,
/// '/', '>' or the end follows), the raw text before it skipped whole,
/// a '<' opening a tag included; "" when there is none.
fn skip_raw_text<'a>(rest: &'a str, name: &str) -> &'a str {
    let close = format!("</{name}");
    rest.match_indices("</")
        .find(|(at, _)| {
            rest.as_bytes()
                .get(*at..at + close.len())
                .is_some_and(|b| b.eq_ignore_ascii_case(close.as_bytes()))
                && rest[at + close.len()..]
                    .chars()
                    .next()
                    .is_none_or(|c| c.is_ascii_whitespace() || matches!(c, '/' | '>'))
        })
        .map_or("", |(at, _)| &rest[at..])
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
/// values (a quote opens one only where a value starts, after '='),
/// within `MAX_TAG_CHARS`.
fn tag_end(after: &str) -> Option<usize> {
    let mut quote = None;
    let mut value_starts = false;
    for (n, (i, c)) in after.char_indices().enumerate() {
        if n > MAX_TAG_CHARS {
            return None;
        }
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => continue,
            (None, '"' | '\'') if value_starts => {
                quote = Some(c);
                continue;
            }
            (None, '>') => return Some(i),
            _ => {}
        }
        value_starts = c == '=' || (value_starts && c.is_whitespace());
    }
    None
}

/// The tag inside `<...>`; None for `<!...>` and `<?...>`.
fn tag(inner: &str) -> Option<Token> {
    if let Some(close) = inner.strip_prefix('/') {
        let name = close
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()?;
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
/// every numeric one up to `MAX_ENTITY_CHARS` long; anything else stays
/// as written.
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

#[cfg(test)]
#[path = "tokens_test.rs"]
mod tests;
