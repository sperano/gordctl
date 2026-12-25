use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::*;
use crate::api::model::Task;
use crate::app::Msg;
use crate::fixtures::{app, entry, task, told, work};

fn press(a: &mut App, code: KeyCode) -> Vec<Effect> {
    a.key(KeyEvent::new(code, KeyModifiers::NONE))
}

/// app on a task page read as read.
fn on(read: Task) -> App {
    let mut a = app();
    a.open_task(read.id.clone());
    let g = a.task.as_ref().unwrap().generation;
    a.update(Msg::Task(g, Ok(Some((Box::new(read), false)))));
    a
}

/// A page with a Markdown description and an imported entry, linking
/// the URLs of bodies.
fn linked(description: &str, imported: &str) -> App {
    let mut e = entry("7", "comment", imported, None);
    e.source = "vikunja".into();
    let mut read = task("151", &[], vec![e, entry("8", "comment", "no link", None)]);
    read.description = Some(description.into());
    on(read)
}

fn picker(a: &App) -> &Picker {
    match &a.modal {
        Some(Modal::Picker(p)) => p,
        other => panic!("no picker: {other:?}"),
    }
}

#[test]
fn o_lists_the_links_of_the_description_then_of_each_entry() {
    let mut a = linked(
        "[docs](https://x.y/d) and https://bare.z",
        r#"<p><a href="ftp://f.g/h">file</a></p>"#,
    );
    press(&mut a, KeyCode::Char('o'));
    let p = picker(&a);
    assert_eq!(
        p.items,
        vec![
            "docs · https://x.y/d",
            "https://bare.z",
            "file · ftp://f.g/h"
        ]
    );
    assert_eq!(
        p.pick,
        Pick::Link(vec![
            "https://x.y/d".into(),
            "https://bare.z".into(),
            "ftp://f.g/h".into()
        ])
    );
}

#[test]
fn choosing_an_https_link_opens_it() {
    let mut a = linked("[docs](https://x.y/d)", "");
    press(&mut a, KeyCode::Char('o'));
    let fx = work(press(&mut a, KeyCode::Enter));
    assert_eq!(fx, vec![Effect::OpenUrl("https://x.y/d".into())]);
    assert_eq!(a.modal, None);
    assert_eq!(
        told(&a),
        Some((Level::Info, "opening https://x.y/d".into()))
    );
}

#[test]
fn choosing_a_later_link_opens_that_one() {
    let mut a = linked("[docs](https://x.y/d) and https://bare.z", "");
    press(&mut a, KeyCode::Char('o'));
    press(&mut a, KeyCode::Down);
    let fx = work(press(&mut a, KeyCode::Enter));
    assert_eq!(fx, vec![Effect::OpenUrl("https://bare.z/".into())]);
}

#[test]
fn an_http_link_opens_too_but_no_other_scheme() {
    let mut a = app();
    assert_eq!(
        work(a.open_link("http://x.y")),
        vec![Effect::OpenUrl("http://x.y/".into())]
    );
    for url in ["ftp://f.g/h", "javascript:alert(1)", "file:///etc/passwd"] {
        let mut a = app();
        let scheme = url.split(':').next().unwrap();
        assert_eq!(work(a.open_link(url)), vec![], "{url}");
        assert_eq!(
            told(&a),
            Some((
                Level::Error,
                format!("not opened: a {scheme} link (only http and https links open)")
            ))
        );
    }
}

#[test]
fn a_link_that_is_no_url_is_not_opened() {
    let mut a = app();
    assert_eq!(work(a.open_link("/relative/path")), vec![]);
    assert_eq!(
        told(&a),
        Some((
            Level::Error,
            "not opened: relative URL without a base".into()
        ))
    );
}

#[test]
fn a_page_without_links_says_so() {
    let mut a = linked("plain", "<p>plain</p>");
    press(&mut a, KeyCode::Char('o'));
    assert_eq!(a.modal, None);
    assert_eq!(
        told(&a),
        Some((Level::Info, "no links on this page".into()))
    );
}

#[test]
fn a_browser_failure_is_told() {
    let mut a = app();
    a.update(Msg::Opened(
        "https://x.y/".into(),
        Err("xdg-open failed (exit status: 3)".into()),
    ));
    assert_eq!(
        told(&a),
        Some((
            Level::Error,
            "cannot open https://x.y/: xdg-open failed (exit status: 3)".into()
        ))
    );
    let mut b = app();
    b.update(Msg::Opened("https://x.y/".into(), Ok(())));
    assert_eq!(told(&b), None);
}
