//! The task page's links: a picker of every link of its description and
//! entries, and opening the chosen one in the browser (`http` and
//! `https` only: a link's target comes from anyone's comment).

use url::Url;

use super::notice::Level;
use super::picker::{Pick, Picker};
use super::thread::TaskView;
use super::{App, Effect, Modal};
use crate::markup::{self, Format, Link};

/// The schemes a link is opened with.
pub const OPENED_SCHEMES: [&str; 2] = ["http", "https"];

impl TaskView {
    /// The links of the description, then of each entry, in order.
    pub fn links(&self) -> Vec<Link> {
        let mut out = Vec::new();
        if let Some(t) = &self.task
            && let Some(d) = &t.description
        {
            out.extend(markup::links(
                d,
                Format::of_description(&t.description_format),
            ));
        }
        for e in &self.entries {
            out.extend(markup::links(&e.body, Format::of_entry(&e.source)));
        }
        out
    }
}

/// A link as the picker lists it: its text, then its URL unless that
/// is the text.
pub fn link_item(l: &Link) -> String {
    if l.text == l.url {
        l.url.clone()
    } else {
        format!("{} · {}", l.text, l.url)
    }
}

impl App {
    /// Opens the picker of the page's links, or tells it has none.
    pub(crate) fn pick_link(&mut self) {
        let links = self.task.as_ref().map(TaskView::links).unwrap_or_default();
        if links.is_empty() {
            self.tell(Level::Info, "no links on this page");
            return;
        }
        let items = links.iter().map(link_item).collect();
        let urls = links.into_iter().map(|l| l.url).collect();
        let p = Picker::new("Open a link".into(), items, false, 0, Pick::Link(urls));
        self.modal = Some(Modal::Picker(p));
    }

    /// Opens url in the browser when it is an `http` or `https` URL;
    /// tells why not otherwise.
    pub(crate) fn open_link(&mut self, url: &str) -> Vec<Effect> {
        match Url::parse(url) {
            Ok(u) if OPENED_SCHEMES.contains(&u.scheme()) => {
                self.tell(Level::Info, format!("opening {u}"));
                vec![Effect::OpenUrl(u.into())]
            }
            Ok(u) => {
                let scheme = u.scheme().to_string();
                self.tell(
                    Level::Error,
                    format!("not opened: a {scheme} link (only http and https links open)"),
                );
                vec![]
            }
            Err(e) => {
                self.tell(Level::Error, format!("not opened: {e}"));
                vec![]
            }
        }
    }
}

#[cfg(test)]
#[path = "links_test.rs"]
mod tests;
