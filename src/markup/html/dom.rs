//! HTML read into a tree of elements and texts, as a browser's parser
//! nests them for the bodies Gordon imports: void elements hold nothing,
//! a block start ends an open paragraph, a list item, a row or a cell
//! ends the open one, a closing tag closes what was opened inside it,
//! one that closes nothing open is dropped, and the end closes the rest.
//! Past `MAX_DEPTH` open elements, a start tag is dropped.

use super::tokens::{Token, tokens};

/// A node of the tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    Text(String),
    Element(Element),
}

/// An element: its lower-cased name, its attributes and its children.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Element {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Node>,
}

impl Element {
    /// The value of attribute name, if it is set.
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }

    /// The text of every descendant, in order (the DOM's textContent).
    pub fn text_content(&self) -> String {
        let mut out = String::new();
        collect_text(&self.children, &mut out);
        out
    }

    /// The element children.
    pub fn elements(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|n| match n {
            Node::Element(e) => Some(e),
            Node::Text(_) => None,
        })
    }
}

fn collect_text(nodes: &[Node], out: &mut String) {
    for n in nodes {
        match n {
            Node::Text(t) => out.push_str(t),
            Node::Element(e) => collect_text(&e.children, out),
        }
    }
}

/// The most elements open at once: a tag opening past it is dropped and
/// its content kept, so that the tree's readers, which recurse, are
/// bounded.
pub const MAX_DEPTH: usize = 128;

/// The elements that hold no children.
const VOID: [&str; 14] = [
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

/// The elements whose start ends an open paragraph.
pub const ENDS_PARAGRAPH: [&str; 29] = [
    "address",
    "article",
    "aside",
    "blockquote",
    "details",
    "div",
    "dl",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hr",
    "main",
    "menu",
    "nav",
    "ol",
    "p",
    "pre",
    "section",
    "table",
    "ul",
];

/// The elements past which an implied end looks no further: what is
/// open outside them is not ended from inside.
const SCOPE: [&str; 6] = ["table", "td", "th", "caption", "button", "template"];

/// The elements a list item ends at most to: an item of another list
/// does not end the outer list's.
const LIST_SCOPE: [&str; 3] = ["ul", "ol", "blockquote"];

/// The children of html's body.
pub fn parse(html: &str) -> Vec<Node> {
    let mut b = Builder::default();
    for t in tokens(html) {
        match t {
            Token::Text(s) => b.push(Node::Text(s)),
            Token::Open { name, attrs } => b.open(name, attrs),
            Token::Close(name) => b.close(&name),
        }
    }
    b.finish()
}

#[derive(Debug, Default)]
struct Builder {
    root: Vec<Node>,
    /// The elements open, outermost first.
    open: Vec<Element>,
    /// The names of the start tags dropped past `MAX_DEPTH` inside the
    /// innermost open element, outermost first: their end tags close
    /// nothing open.
    dropped: Vec<String>,
}

impl Builder {
    fn push(&mut self, node: Node) {
        let children = match self.open.last_mut() {
            Some(e) => &mut e.children,
            None => &mut self.root,
        };
        if let (Node::Text(t), Some(Node::Text(last))) = (&node, children.last_mut()) {
            last.push_str(t);
            return;
        }
        children.push(node);
    }

    fn open(&mut self, name: String, attrs: Vec<(String, String)>) {
        self.implied_ends(&name);
        let e = Element {
            name,
            attrs,
            children: Vec::new(),
        };
        if VOID.contains(&e.name.as_str()) {
            self.push(Node::Element(e));
        } else if self.open.len() < MAX_DEPTH {
            self.open.push(e);
        } else {
            self.dropped.push(e.name);
        }
    }

    /// Ends what the start of an element name ends.
    fn implied_ends(&mut self, name: &str) {
        if ENDS_PARAGRAPH.contains(&name) {
            self.end_open("p", &SCOPE);
        }
        match name {
            "li" => self.end_open("li", &[&SCOPE[..], &LIST_SCOPE[..]].concat()),
            "dt" | "dd" => {
                self.end_open("dt", &SCOPE);
                self.end_open("dd", &SCOPE);
            }
            "tr" => self.end_open("tr", &["table"]),
            "td" | "th" => {
                self.end_open("td", &["tr", "table"]);
                self.end_open("th", &["tr", "table"]);
            }
            _ => {}
        }
    }

    /// Closes the innermost open name, unless an element of stops is
    /// open inside it.
    fn end_open(&mut self, name: &str, stops: &[&str]) {
        for i in (0..self.open.len()).rev() {
            let n = self.open[i].name.as_str();
            if n == name {
                self.close_to(i);
                return;
            }
            if stops.contains(&n) {
                return;
            }
        }
    }

    /// A closing tag: ends the innermost dropped start of its name and
    /// those inside it, else closes the innermost open element of its
    /// name and everything inside it; dropped when none is open.
    fn close(&mut self, name: &str) {
        if let Some(i) = self.dropped.iter().rposition(|n| n == name) {
            self.dropped.truncate(i);
        } else if let Some(i) = self.open.iter().rposition(|e| e.name == name) {
            self.close_to(i);
        }
    }

    /// Closes the open elements from i inward.
    fn close_to(&mut self, i: usize) {
        if i < self.open.len() {
            // The dropped starts sat inside the innermost element.
            self.dropped.clear();
        }
        while self.open.len() > i {
            let e = self.open.pop().expect("open holds past i");
            self.push(Node::Element(e));
        }
    }

    fn finish(mut self) -> Vec<Node> {
        self.close_to(0);
        self.root
    }
}

#[cfg(test)]
#[path = "dom_test.rs"]
mod tests;
