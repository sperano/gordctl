//! The thread's rendered bodies, kept between frames: an entry is
//! rendered once for a page and a width, not on every frame.

use std::collections::HashMap;
use std::rc::Rc;

use ratatui::text::Line;

/// Rendered lines by key, for one page at one width.
#[derive(Debug, Default)]
pub struct Cache {
    /// The page generation and the width the lines were rendered for.
    at: Option<(u64, usize)>,
    items: HashMap<String, Item>,
}

#[derive(Debug)]
struct Item {
    source: String,
    lines: Rc<[Line<'static>]>,
}

impl Cache {
    /// Drops every item unless they were rendered for page generation
    /// at width.
    pub fn page(&mut self, generation: u64, width: usize) {
        if self.at != Some((generation, width)) {
            self.items.clear();
            self.at = Some((generation, width));
        }
    }

    /// The lines of key, rendered by render unless they were from the
    /// same source.
    pub fn get(
        &mut self,
        key: &str,
        source: &str,
        render: impl FnOnce() -> Vec<Line<'static>>,
    ) -> Rc<[Line<'static>]> {
        if let Some(item) = self.items.get(key).filter(|i| i.source == source) {
            return Rc::clone(&item.lines);
        }
        let lines: Rc<[Line<'static>]> = render().into();
        self.items.insert(
            key.to_string(),
            Item {
                source: source.to_string(),
                lines: Rc::clone(&lines),
            },
        );
        lines
    }
}

#[cfg(test)]
#[path = "cache_test.rs"]
mod tests;
