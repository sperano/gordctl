use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::*;
use crate::api::model::PullRequest;
use crate::app::{Msg, Screen};
use crate::config::WebUrl;
use crate::fixtures::{app, entry, on_task, summary, task, told, work};

const PR_URL: &str = "https://github.com/sperano/gordctl/pull/4";
const OLDER_PR_URL: &str = "https://github.com/sperano/gordctl/pull/3";
const WEB: &str = "https://web.example";

fn press(a: &mut App, code: KeyCode) -> Vec<Effect> {
    work(a.key(KeyEvent::new(code, KeyModifiers::NONE)))
}

fn pr(number: u64, url: &str) -> PullRequest {
    PullRequest {
        repository: "sperano/gordctl".into(),
        number,
        url: url.into(),
    }
}

/// Task 151's page with two pull requests, a parent (12), two subtasks
/// (152, 153) and a related task (9).
fn related_page() -> App {
    let mut a = on_task(&["ASK"]);
    let t = a.task.as_mut().unwrap().task.as_mut().unwrap();
    t.pull_requests = vec![pr(4, PR_URL), pr(3, OLDER_PR_URL)];
    t.relations.parents = vec![summary("12", "Parent")];
    t.relations.subtasks = vec![summary("152", "One"), summary("153", "Two")];
    t.relations.related = vec![summary("9", "Other")];
    a
}

fn page(a: &App) -> &TaskView {
    a.task.as_ref().unwrap()
}

/// What opening task id's page as generation g asks for.
fn opens(id: &str, g: u64) -> Vec<Effect> {
    vec![
        Effect::StopFollow,
        Effect::LoadTask {
            id: id.into(),
            generation: g,
        },
    ]
}

/// Reads page a shows as task id, with nothing related.
fn read(a: &mut App, id: &str) {
    let g = page(a).generation;
    a.update(Msg::Task(
        g,
        Ok(Some((
            Box::new(task(id, &["ASK"], vec![entry("1", "c", "x", None)])),
            false,
        ))),
    ));
}

#[test]
fn links_list_the_pull_requests_then_the_relations_by_kind() {
    let mut a = related_page();
    let r = &mut a.task.as_mut().unwrap().task.as_mut().unwrap().relations;
    r.blocked_by = vec![summary("20", "Blocker")];
    r.blocking = vec![summary("30", "Blocked")];
    let links = page(&a).detail_links();
    let task = |id: &str| Link::Task(id.into());
    assert_eq!(
        links,
        vec![
            Link::PullRequest(PR_URL.into()),
            Link::PullRequest(OLDER_PR_URL.into()),
            task("12"),
            task("152"),
            task("153"),
            task("20"),
            task("30"),
            task("9"),
        ]
    );
    assert_eq!(page(&a).link_count(), 8);
    assert!(
        TaskView::new("1".into(), 1).detail_links().is_empty(),
        "not read"
    );
    assert_eq!(TaskView::new("1".into(), 1).link_count(), 0);
}

#[test]
fn tab_cycles_the_panes_and_d_jumps_to_the_details_and_back() {
    let mut a = related_page();
    press(&mut a, KeyCode::Tab);
    assert_eq!(page(&a).focus, Focus::Details, "no run: thread, details");
    press(&mut a, KeyCode::Tab);
    assert_eq!(page(&a).focus, Focus::Thread);
    press(&mut a, KeyCode::Char('d'));
    assert_eq!(page(&a).focus, Focus::Details);
    press(&mut a, KeyCode::Char('d'));
    assert_eq!(page(&a).focus, Focus::Thread);
    let t = a.task.as_mut().unwrap();
    t.focus = Focus::Run;
    t.next_focus();
    assert_eq!(t.focus, Focus::Details, "the run, then the details");
}

#[test]
fn the_scroll_keys_move_the_selection_within_the_items() {
    let mut a = related_page();
    press(&mut a, KeyCode::Char('d'));
    press(&mut a, KeyCode::Char('k'));
    assert_eq!(page(&a).details_selected, 0, "stops at the first");
    press(&mut a, KeyCode::Char('j'));
    press(&mut a, KeyCode::Down);
    assert_eq!(page(&a).details_selected, 2);
    press(&mut a, KeyCode::PageDown);
    assert_eq!(page(&a).details_selected, 5, "stops at the last");
    press(&mut a, KeyCode::PageUp);
    assert_eq!(page(&a).details_selected, 0);
    press(&mut a, KeyCode::Char('G'));
    assert_eq!(page(&a).details_selected, 5);
    assert_eq!(page(&a).thread_scroll, 0, "the thread did not move");
}

#[test]
fn a_reread_keeps_the_selection_within_the_new_items() {
    let mut a = related_page();
    a.task.as_mut().unwrap().details_selected = 5;
    read(&mut a, "151");
    assert_eq!(page(&a).details_selected, 0);
}

#[test]
fn enter_opens_related_tasks_and_esc_goes_back_through_them() {
    let mut a = app();
    a.screen = Screen::Board;
    a.open_task("151".into());
    read(&mut a, "151");
    let t = a.task.as_mut().unwrap().task.as_mut().unwrap();
    t.relations.subtasks = vec![summary("152", "One")];
    press(&mut a, KeyCode::Char('d'));
    assert_eq!(press(&mut a, KeyCode::Enter), opens("152", 2));
    assert_eq!(page(&a).id, "152");
    assert_eq!(page(&a).focus, Focus::Thread, "a fresh page");
    read(&mut a, "152");
    let t = a.task.as_mut().unwrap().task.as_mut().unwrap();
    t.relations.related = vec![summary("9", "Other")];
    press(&mut a, KeyCode::Char('d'));
    assert_eq!(press(&mut a, KeyCode::Enter), opens("9", 3));
    assert_eq!(a.visited, ["151", "152"]);
    assert_eq!(press(&mut a, KeyCode::Esc), opens("152", 4));
    assert_eq!(press(&mut a, KeyCode::Esc), opens("151", 5));
    assert_eq!(a.screen, Screen::Task);
    let fx = press(&mut a, KeyCode::Esc);
    assert_eq!(fx[0], Effect::StopFollow);
    assert_eq!(a.screen, Screen::Board, "then the list it started from");
    assert!(a.task.is_none());
}

#[test]
fn enter_in_the_thread_or_on_no_item_does_nothing() {
    let mut a = related_page();
    assert_eq!(press(&mut a, KeyCode::Enter), vec![], "thread focused");
    let mut b = on_task(&["ASK"]);
    press(&mut b, KeyCode::Char('d'));
    assert_eq!(press(&mut b, KeyCode::Enter), vec![], "nothing related");
    assert!(b.visited.is_empty());
}

#[test]
fn opening_a_task_from_a_screen_forgets_the_tasks_visited() {
    let mut a = related_page();
    a.visited = vec!["7".into()];
    a.show(Screen::Inbox);
    assert!(a.visited.is_empty(), "left for a screen");
    let mut b = related_page();
    b.visited = vec!["7".into()];
    b.screen = Screen::Inbox;
    b.open_task("8".into());
    assert!(b.visited.is_empty(), "opened from a list");
}

#[test]
fn enter_on_a_pull_request_opens_it_in_the_browser() {
    let mut a = related_page();
    press(&mut a, KeyCode::Char('d'));
    press(&mut a, KeyCode::Down);
    assert_eq!(
        press(&mut a, KeyCode::Enter),
        vec![Effect::OpenUrl(OLDER_PR_URL.into())]
    );
    assert_eq!(
        told(&a),
        Some((Level::Info, format!("opening {OLDER_PR_URL}")))
    );
    assert!(a.visited.is_empty());
}

#[test]
fn p_opens_the_selected_pull_request_else_the_newest() {
    let mut a = related_page();
    assert_eq!(
        press(&mut a, KeyCode::Char('p')),
        vec![Effect::OpenUrl(PR_URL.into())],
        "thread focused: the newest"
    );
    press(&mut a, KeyCode::Char('d'));
    press(&mut a, KeyCode::Down);
    assert_eq!(
        press(&mut a, KeyCode::Char('p')),
        vec![Effect::OpenUrl(OLDER_PR_URL.into())]
    );
    press(&mut a, KeyCode::Down);
    assert_eq!(
        press(&mut a, KeyCode::Char('p')),
        vec![Effect::OpenUrl(PR_URL.into())],
        "a task selected: the newest"
    );
}

#[test]
fn p_without_a_pull_request_says_so() {
    let mut a = on_task(&["ASK"]);
    assert_eq!(press(&mut a, KeyCode::Char('p')), vec![]);
    assert_eq!(
        told(&a),
        Some((Level::Info, "this task has no pull request".into()))
    );
    let mut b = app();
    b.open_task("151".into());
    assert_eq!(press(&mut b, KeyCode::Char('p')), vec![], "not read yet");
    assert_eq!(told(&b), None);
}

#[test]
fn w_and_y_open_and_copy_the_tasks_web_page() {
    let mut a = related_page();
    a.web = Some(WebUrl::parse(WEB).unwrap());
    let link = format!("{WEB}/tasks/151");
    assert_eq!(
        press(&mut a, KeyCode::Char('w')),
        vec![Effect::OpenUrl(link.clone())]
    );
    let mut a = related_page();
    a.web = Some(WebUrl::parse(WEB).unwrap());
    assert_eq!(
        press(&mut a, KeyCode::Char('y')),
        vec![Effect::Copy(link.clone())]
    );
    assert_eq!(told(&a), Some((Level::Success, format!("copied {link}"))));
}

#[test]
fn w_and_y_without_a_web_url_name_the_setting() {
    for key in ['w', 'y'] {
        let mut a = related_page();
        assert_eq!(press(&mut a, KeyCode::Char(key)), vec![], "{key}");
        assert_eq!(told(&a), Some((Level::Error, NO_WEB_URL.into())), "{key}");
    }
    let mut b = app();
    b.web = Some(WebUrl::parse(WEB).unwrap());
    b.open_task("151".into());
    assert_eq!(press(&mut b, KeyCode::Char('y')), vec![], "not read yet");
}

#[test]
fn a_browser_or_clipboard_failure_is_told() {
    let mut a = related_page();
    a.update(Msg::Opened(PR_URL.into(), Ok(())));
    assert_eq!(told(&a), None, "opened: nothing more to tell");
    a.update(Msg::Opened(PR_URL.into(), Err("xdg-open exited".into())));
    assert_eq!(
        told(&a),
        Some((
            Level::Error,
            format!("cannot open {PR_URL}: xdg-open exited")
        ))
    );
    let mut b = related_page();
    b.update(Msg::CopyFailed("broken pipe".into()));
    assert_eq!(
        told(&b),
        Some((Level::Error, "cannot copy the link: broken pipe".into()))
    );
}
