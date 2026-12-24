use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::*;
use crate::api::model::{Board, BoardColumn, BoardLane, TaskSummary};
use crate::app::Msg;
use crate::fixtures::{app, project, projects, summary, told, work};

fn press(a: &mut App, code: KeyCode) -> Vec<Effect> {
    a.key(KeyEvent::new(code, KeyModifiers::NONE))
}

fn ctrl(a: &mut App, c: char) -> Vec<Effect> {
    work(a.key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL)))
}

fn column(status: &str, tasks: Vec<TaskSummary>) -> BoardColumn {
    BoardColumn {
        status: status.into(),
        total: u32::try_from(tasks.len()).unwrap(),
        tasks,
    }
}

/// A board of backlog (1, 2) and running (3).
fn board(backlog: &[&str], running: &[&str]) -> Board {
    let tasks = |ids: &[&str]| ids.iter().map(|i| summary(i, "t")).collect();
    Board {
        project: None,
        columns: vec![
            column("BACKLOG", tasks(backlog)),
            column("RUNNING", tasks(running)),
        ],
        needs_approval: BoardLane {
            total: 0,
            tasks: vec![],
        },
    }
}

/// app on the board, read (its read was number 2), columns drawn as told.
fn on_board(columns: bool) -> App {
    let mut a = app();
    press(&mut a, KeyCode::Char('2'));
    a.update(Msg::Board(2, Ok(board(&["1", "2"], &["3"]))));
    a.board.columns.set(columns);
    a
}

fn selected(a: &App) -> Option<&str> {
    a.board.rows.task().map(|t| t.id.as_str())
}

#[test]
fn h_and_l_move_between_columns_and_j_k_within_one() {
    let mut a = on_board(true);
    press(&mut a, KeyCode::Char('j'));
    assert_eq!(selected(&a), Some("2"));
    press(&mut a, KeyCode::Char('j'));
    assert_eq!(selected(&a), Some("2"), "j stops at the column's end");
    press(&mut a, KeyCode::Char('l'));
    assert_eq!(selected(&a), Some("3"));
    press(&mut a, KeyCode::Right);
    assert_eq!(selected(&a), Some("3"), "the last column");
    press(&mut a, KeyCode::Char('h'));
    assert_eq!(selected(&a), Some("1"), "the place running had");
    press(&mut a, KeyCode::Char('G'));
    press(&mut a, KeyCode::Char('g'));
    assert_eq!(selected(&a), Some("1"));
    press(&mut a, KeyCode::PageDown);
    assert_eq!(selected(&a), Some("2"));
    press(&mut a, KeyCode::PageUp);
    assert_eq!(selected(&a), Some("1"));
    press(&mut a, KeyCode::Char('G'));
    assert_eq!(selected(&a), Some("2"), "G: the column's last");
    press(&mut a, KeyCode::Left);
    press(&mut a, KeyCode::Char('k'));
    assert_eq!(selected(&a), Some("1"));
}

#[test]
fn as_one_list_j_crosses_sections_and_h_l_do_nothing() {
    let mut a = on_board(false);
    for k in [
        KeyCode::Char('l'),
        KeyCode::Right,
        KeyCode::Char('h'),
        KeyCode::Left,
    ] {
        press(&mut a, k);
        assert_eq!(selected(&a), Some("1"), "{k:?}");
    }
    press(&mut a, KeyCode::Char('j'));
    press(&mut a, KeyCode::Char('j'));
    assert_eq!(selected(&a), Some("3"));
    press(&mut a, KeyCode::Char('g'));
    press(&mut a, KeyCode::Char('G'));
    assert_eq!(selected(&a), Some("3"), "G: the list's last");
}

#[test]
fn the_periodic_reload_keeps_the_selection_on_the_same_task() {
    let mut a = on_board(true);
    press(&mut a, KeyCode::Char('l'));
    assert_eq!(selected(&a), Some("3"));
    let fx = a.update(Msg::Refresh);
    assert_eq!(
        fx,
        vec![
            Effect::LoadProjects(2),
            Effect::LoadBoard(None, 3),
            Effect::LoadNotifications(2)
        ]
    );
    a.update(Msg::Board(3, Ok(board(&["0", "3", "1"], &["2"]))));
    assert_eq!(selected(&a), Some("3"), "followed into its new column");
    assert_eq!(a.board.rows.selected_place(), Some((0, 1)));
}

#[test]
fn projects_are_listed_favourites_first_and_archived_last() {
    let mut a = on_board(false);
    a.update(Msg::Projects(
        1,
        Ok(vec![
            project("zeta", false, false),
            project("old", true, true),
            project("alpha", false, true),
            project("puckdb", true, false),
            project("gordon", false, false),
        ]),
    ));
    let names: Vec<_> = a.board.projects.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["puckdb", "gordon", "zeta", "alpha", "old"]);
}

fn picker(a: &App) -> &Picker {
    match &a.modal {
        Some(Modal::Picker(p)) => p,
        other => panic!("{other:?}"),
    }
}

/// app on the board of gordon, the picker open on it.
fn picking() -> App {
    let mut a = on_board(false);
    a.update(Msg::Projects(
        1,
        Ok(vec![
            project("puckdb", true, false),
            project("gordon", false, false),
            project("attic", false, true),
            project("old", true, true),
        ]),
    ));
    a.board.project = Some("gordon".into());
    press(&mut a, KeyCode::Char('p'));
    a
}

#[test]
fn the_picker_notes_each_projects_marks() {
    let a = picking();
    let p = picker(&a);
    assert_eq!(
        p.items,
        ["every project", "puckdb", "gordon", "attic", "old"]
    );
    assert_eq!(p.notes, ["", "★", "", "archived", "★ archived"]);
    assert_eq!(p.highlighted(), Some(2));
}

#[test]
fn ctrl_f_and_ctrl_a_set_the_highlighted_projects_mark_to_its_opposite() {
    let mut a = picking();
    assert_eq!(
        ctrl(&mut a, 'f'),
        vec![Effect::MarkProject {
            project: "gordon".into(),
            mark: ProjectMark::Favorite,
            on: true
        }]
    );
    assert_eq!(
        ctrl(&mut a, 'a'),
        vec![Effect::MarkProject {
            project: "gordon".into(),
            mark: ProjectMark::Archived,
            on: true
        }]
    );
    press(&mut a, KeyCode::Down);
    assert_eq!(
        ctrl(&mut a, 'a'),
        vec![Effect::MarkProject {
            project: "attic".into(),
            mark: ProjectMark::Archived,
            on: false
        }],
        "an archived project is brought back"
    );
    assert_eq!(
        ctrl(&mut a, 'f'),
        vec![Effect::MarkProject {
            project: "attic".into(),
            mark: ProjectMark::Favorite,
            on: true
        }]
    );
    assert!(a.modal.is_some(), "the picker stays open");
}

#[test]
fn every_project_takes_no_mark_and_no_match_marks_nothing() {
    let mut a = picking();
    press(&mut a, KeyCode::Up);
    press(&mut a, KeyCode::Up);
    assert_eq!(ctrl(&mut a, 'f'), vec![]);
    assert_eq!(
        told(&a),
        Some((Level::Info, "every project takes no mark".into()))
    );
    for c in "zz".chars() {
        press(&mut a, KeyCode::Char(c));
    }
    assert_eq!(ctrl(&mut a, 'a'), vec![]);
}

#[test]
fn a_mark_answered_redraws_the_picker_on_the_same_project() {
    let mut a = picking();
    let fx = work(a.update(Msg::Marked(
        ProjectMark::Favorite,
        Ok(project("gordon", true, false)),
    )));
    assert_eq!(fx, vec![], "a favourite changes no board");
    let p = picker(&a);
    assert_eq!(
        p.items,
        ["every project", "gordon", "puckdb", "attic", "old"]
    );
    assert_eq!(p.notes[1], "★");
    assert_eq!(p.highlighted(), Some(1), "still on gordon");
    assert_eq!(
        told(&a),
        Some((Level::Success, "gordon is a favourite".into()))
    );
}

#[test]
fn a_redrawn_picker_keeps_its_filter() {
    let mut a = picking();
    for c in "o".chars() {
        press(&mut a, KeyCode::Char(c));
    }
    press(&mut a, KeyCode::Down);
    assert_eq!(picker(&a).highlighted(), Some(2), "gordon");
    a.update(Msg::Projects(
        1,
        Ok(vec![
            project("old", false, false),
            project("gordon", false, false),
        ]),
    ));
    let p = picker(&a);
    assert_eq!((p.filter.as_str(), p.highlighted()), ("o", Some(1)));
    assert_eq!(p.items, ["every project", "gordon", "old"]);
    a.update(Msg::Projects(1, Ok(vec![project("old", false, false)])));
    assert_eq!(
        picker(&a).highlighted(),
        Some(0),
        "gordon gone: the first kept, every project"
    );
}

#[test]
fn the_mark_notices_name_the_project_and_what_changed() {
    let cases = [
        (
            ProjectMark::Favorite,
            project("g", true, false),
            "g is a favourite",
        ),
        (
            ProjectMark::Favorite,
            project("g", false, false),
            "g is no longer a favourite",
        ),
        (
            ProjectMark::Archived,
            project("g", false, true),
            "g archived",
        ),
        (
            ProjectMark::Archived,
            project("g", true, false),
            "g brought back",
        ),
    ];
    for (mark, entry, want) in cases {
        let mut a = app();
        a.update(Msg::Marked(mark, Ok(entry.clone())));
        assert_eq!(told(&a), Some((Level::Success, want.into())));
        assert_eq!(
            a.board.projects,
            vec![entry],
            "a project new to the list is added"
        );
    }
}

#[test]
fn an_archive_reads_the_every_project_board_again() {
    let mut a = on_board(false);
    let archived = Ok(project("gordon", false, true));
    assert_eq!(
        work(a.update(Msg::Marked(ProjectMark::Archived, archived.clone()))),
        vec![Effect::LoadBoard(None, 3)]
    );
    a.board.project = Some("puckdb".into());
    assert_eq!(
        work(a.update(Msg::Marked(ProjectMark::Archived, archived.clone()))),
        vec![],
        "one project's board does not change"
    );
    let mut inbox = app();
    assert_eq!(
        work(inbox.update(Msg::Marked(ProjectMark::Archived, archived))),
        vec![],
        "no board shown"
    );
}

#[test]
fn a_favourite_does_not_read_the_every_project_board_again() {
    let mut a = on_board(false);
    let fx = a.update(Msg::Marked(
        ProjectMark::Favorite,
        Ok(project("gordon", true, false)),
    ));
    assert_eq!(work(fx), vec![]);
}

#[test]
fn a_projects_read_sent_before_a_mark_or_a_newer_read_is_dropped() {
    let mut a = picking();
    ctrl(&mut a, 'f');
    a.update(Msg::Marked(
        ProjectMark::Favorite,
        Ok(project("gordon", true, false)),
    ));
    a.update(Msg::Projects(1, Ok(projects(&["gordon"]))));
    assert!(
        a.board
            .projects
            .iter()
            .any(|p| p.name == "gordon" && p.favorite)
    );
    assert_eq!(
        a.board.projects.len(),
        4,
        "the read before the mark dropped"
    );
    let fx = a.update(Msg::Refresh);
    assert_eq!(fx[0], Effect::LoadProjects(4));
    a.update(Msg::Refresh);
    a.update(Msg::Projects(4, Ok(projects(&["old"]))));
    assert_eq!(a.board.projects.len(), 4, "superseded by read 5");
    a.update(Msg::Projects(5, Ok(projects(&["new"]))));
    assert_eq!(a.board.projects, projects(&["new"]));
}

#[test]
fn a_projects_read_sent_while_a_mark_was_on_its_way_is_dropped() {
    let mut a = picking();
    ctrl(&mut a, 'f');
    let fx = a.update(Msg::Refresh);
    assert_eq!(fx[0], Effect::LoadProjects(3));
    a.update(Msg::Marked(
        ProjectMark::Favorite,
        Ok(project("gordon", true, false)),
    ));
    a.update(Msg::Projects(3, Ok(projects(&["gordon"]))));
    assert!(
        a.board
            .projects
            .iter()
            .any(|p| p.name == "gordon" && p.favorite),
        "the mark is kept"
    );
    assert_eq!(
        a.board.projects.len(),
        4,
        "the read before the answer dropped"
    );
}

#[test]
fn a_refused_mark_is_told_and_changes_nothing() {
    let mut a = picking();
    let before = a.board.projects.clone();
    a.update(Msg::Marked(
        ProjectMark::Favorite,
        Err(ApiError::GraphQL(vec!["no such project".into()])),
    ));
    assert_eq!(told(&a), Some((Level::Error, "no such project".into())));
    assert_eq!(a.board.projects, before);
}

#[test]
fn the_brackets_follow_the_projects_order() {
    let mut a = on_board(false);
    a.update(Msg::Projects(
        1,
        Ok(vec![
            project("gordon", false, false),
            project("puckdb", true, false),
        ]),
    ));
    assert_eq!(
        work(press(&mut a, KeyCode::Char(']'))),
        vec![
            Effect::LoadBoard(Some("puckdb".into()), 3),
            Effect::SaveProject(Some("puckdb".into()))
        ]
    );
}

#[test]
fn showing_the_project_shown_again_remembers_nothing_new() {
    let mut a = on_board(false);
    a.board.projects = projects(&["gordon"]);
    a.board.project = Some("gordon".into());
    press(&mut a, KeyCode::Char('p'));
    assert_eq!(
        work(press(&mut a, KeyCode::Enter)),
        vec![Effect::LoadBoard(Some("gordon".into()), 3)]
    );
}

#[test]
fn the_remembered_project_is_the_boards_first() {
    let mut a = app();
    assert_eq!(a.restore_project(Ok(Some("puckdb".into()))), vec![]);
    assert_eq!(
        work(press(&mut a, KeyCode::Char('2'))),
        vec![
            Effect::LoadProjects(1),
            Effect::LoadBoard(Some("puckdb".into()), 2)
        ]
    );
}

#[test]
fn a_project_that_cannot_be_read_or_saved_is_told() {
    let mut a = app();
    let fx = a.restore_project(Err("/s/project: denied".into()));
    assert!(matches!(fx[..], [Effect::NoticeTimer { .. }]), "{fx:?}");
    assert_eq!(a.board.project, None);
    assert_eq!(
        told(&a),
        Some((
            Level::Error,
            "cannot read the last project: /s/project: denied".into()
        ))
    );
    let mut a = app();
    a.update(Msg::ProjectSaved(Ok(())));
    assert_eq!(told(&a), None);
    a.update(Msg::ProjectSaved(Err("/s/project: read-only".into())));
    assert_eq!(
        told(&a),
        Some((
            Level::Error,
            "cannot remember the project: /s/project: read-only".into()
        ))
    );
}
