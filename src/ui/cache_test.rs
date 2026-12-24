use std::cell::Cell;
use std::rc::Rc;

use ratatui::text::Line;

use super::*;

fn render(count: &Cell<u32>, text: &str) -> Vec<Line<'static>> {
    count.set(count.get() + 1);
    vec![Line::from(text.to_string())]
}

#[test]
fn an_item_is_rendered_again_only_when_its_source_page_or_width_changes() {
    let renders = Cell::new(0);
    let mut c = Cache::default();
    c.page(1, 40);
    let a = c.get("k", "a", || render(&renders, "a"));
    let same = c.get("k", "a", || render(&renders, "a"));
    assert!(Rc::ptr_eq(&a, &same));
    assert_eq!(renders.get(), 1);
    let changed = c.get("k", "b", || render(&renders, "b"));
    assert_eq!(changed[0], Line::from("b"));
    assert_eq!(renders.get(), 2);
    c.page(1, 40);
    c.get("k", "b", || render(&renders, "b"));
    assert_eq!(renders.get(), 2);
    c.page(1, 41);
    c.get("k", "b", || render(&renders, "b"));
    assert_eq!(renders.get(), 3);
    c.page(2, 41);
    c.get("k", "b", || render(&renders, "b"));
    assert_eq!(renders.get(), 4);
}
