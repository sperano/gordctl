//! Searching the output: the events held whose line or folded detail
//! contains the text, ignoring case. Only what is held is searched (as
//! in the web app, which searches the events loaded), and the matches
//! follow the chunks read and dropped.

use super::{Item, Output};

/// Whether item's line or detail contains needle (lowercased).
fn matches(item: &Item, needle: &str) -> bool {
    let has = |s: &str| s.to_lowercase().contains(needle);
    has(&item.line.text) || item.line.detail.as_deref().is_some_and(has)
}

impl Output {
    /// Searches for text: the first match at or after the first row
    /// shown (else the first held) is shown; None for an empty text. The
    /// answer is the number of matches.
    pub fn search(&mut self, text: &str) -> Option<usize> {
        let needle = text.trim().to_lowercase();
        if needle.is_empty() {
            self.clear_search();
            return None;
        }
        self.matches = self
            .items()
            .filter(|it| matches(it, &needle))
            .map(|it| it.pos)
            .collect();
        self.query = Some(needle);
        let from = self.item(self.anchor_index().min(self.len().saturating_sub(1)));
        let from = from.map_or(0, |it| it.pos);
        let first = self
            .matches
            .iter()
            .find(|p| **p >= from)
            .or_else(|| self.matches.first())
            .copied();
        self.current = first;
        if let Some(p) = first {
            self.show_pos(p);
        }
        Some(self.matches.len())
    }

    /// Ends the search.
    pub fn clear_search(&mut self) {
        self.query = None;
        self.matches.clear();
        self.current = None;
    }

    /// Shows the next match (the previous one, backwards), wrapping
    /// around what is held; false without one.
    pub fn next_match(&mut self, forward: bool) -> bool {
        let at = self.current.unwrap_or(0);
        let next = if forward {
            self.matches
                .iter()
                .find(|p| **p > at)
                .or_else(|| self.matches.first())
        } else {
            self.matches
                .iter()
                .rev()
                .find(|p| **p < at)
                .or_else(|| self.matches.last())
        };
        let Some(&p) = next else { return false };
        self.current = Some(p);
        self.show_pos(p);
        true
    }

    /// The current match's place among the matches, from 1.
    pub fn match_index(&self) -> Option<usize> {
        let c = self.current?;
        self.matches.iter().position(|p| *p == c).map(|i| i + 1)
    }

    /// Records item as a match when it is one (an event added at the end).
    pub(super) fn note_match(&mut self, item: &Item) {
        if let Some(q) = &self.query
            && matches(item, q)
        {
            self.matches.push(item.pos);
        }
    }

    /// The positions of the items matching the search.
    pub(super) fn found_in(&self, items: &[Item]) -> Vec<u64> {
        let Some(q) = &self.query else {
            return Vec::new();
        };
        items
            .iter()
            .filter(|it| matches(it, q))
            .map(|it| it.pos)
            .collect()
    }

    /// Keeps the matches of the events still held.
    pub(super) fn keep_held_matches(&mut self) {
        let (Some(lo), Some(hi)) = (
            self.items().next().map(|i| i.pos),
            self.items().next_back().map(|i| i.pos),
        ) else {
            self.matches.clear();
            return;
        };
        self.matches.retain(|p| (lo..=hi).contains(p));
        if self.current.is_some_and(|c| !(lo..=hi).contains(&c)) {
            self.current = None;
        }
    }
}

#[cfg(test)]
#[path = "search_test.rs"]
mod tests;
