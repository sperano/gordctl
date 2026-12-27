use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::api::infra::model::{
    AccountLimit, AccountUsage, GitHubRateLimit, LimitWindow, UsageWindow,
};
use crate::app::{App, Msg};
use crate::fixtures::{app, drawn, los_angeles};

const WIDTH: u16 = 120;
const HEIGHT: u16 = crate::ui::MIN_HEIGHT;

fn has(rows: &[String], want: &str) -> bool {
    rows.iter().any(|r| r.contains(want))
}

fn on_limits() -> App {
    let mut a = app();
    a.zone = los_angeles();
    a.key(KeyEvent::new(KeyCode::Char('7'), KeyModifiers::NONE));
    a
}

fn limited() -> AccountLimit {
    AccountLimit {
        credential: "claude-oauth-primary".into(),
        runner: "claude-code".into(),
        account: Some("primary".into()),
        default: true,
        state: "LIMITED".into(),
        windows: vec![
            LimitWindow {
                kind: "five_hour".into(),
                resets_at: "2026-12-23T15:00:00Z".into(),
                reset_known: true,
                active: true,
            },
            LimitWindow {
                kind: String::new(),
                resets_at: "2026-12-23T11:00:00Z".into(),
                reset_known: false,
                active: false,
            },
        ],
        last_success_at: Some("2026-12-23T09:30:00Z".into()),
        usage: Some(AccountUsage {
            state: "WARNING".into(),
            plan: "max".into(),
            windows: vec![
                UsageWindow {
                    kind: "weekly".into(),
                    used_percent: 82.4,
                    resets_at: Some("2026-12-28T08:00:00Z".into()),
                },
                UsageWindow {
                    kind: String::new(),
                    used_percent: 10.0,
                    resets_at: None,
                },
            ],
            read_at: "2026-12-23T10:00:00Z".into(),
            error: String::new(),
        }),
    }
}

fn plain(credential: &str, account: Option<&str>, default: bool) -> AccountLimit {
    AccountLimit {
        credential: credential.into(),
        runner: "codex".into(),
        account: account.map(str::to_owned),
        default,
        state: "UNKNOWN".into(),
        windows: vec![],
        last_success_at: None,
        usage: Some(AccountUsage {
            state: "ERROR".into(),
            plan: String::new(),
            windows: vec![],
            read_at: "2026-12-23T10:00:00Z".into(),
            error: "token unreadable".into(),
        }),
    }
}

fn github(remaining: i64) -> GitHubRateLimit {
    GitHubRateLimit {
        resource: "core".into(),
        limit: 5000,
        remaining,
        used: 5000 - remaining,
        resets_at: "2026-12-23T11:00:00Z".into(),
        read_at: "2026-12-23T10:00:00Z".into(),
    }
}

#[test]
fn each_account_and_budget_is_shown_with_its_resets_in_local_time() {
    let mut a = on_limits();
    let accounts = vec![
        limited(),
        plain("codex-oauth", None, false),
        plain("codex-oauth-b", Some("b"), false),
        plain("codex-oauth-c", None, true),
    ];
    a.update(Msg::Limits(2, Ok(accounts), Ok(vec![github(4000)])));
    let rows = drawn(&a, WIDTH, HEIGHT);
    let want = [
        "│Accounts",
        "│  claude-oauth-primary (primary, default) · claude-code · limited · last success 2026-12-23 01:30 PST",
        "│    usage warning · plan max · read 2026-12-23 02:00 PST",
        "│      weekly 82% used · resets 2026-12-28 00:00 PST",
        "│      window 10% used · reset not given",
        "│    stop five_hour · resets 2026-12-23 07:00 PST · stopped runs",
        "│    stop limit · resets about 2026-12-23 03:00 PST (not reported) · a run succeeded since",
        "│  codex-oauth · codex · unknown · no success in 8 days",
        "│    usage error · read 2026-12-23 02:00 PST · token unreadable",
        "│  codex-oauth-b (b) · codex",
        "│  codex-oauth-c (default) · codex",
        "│GitHub",
        "│  core     1000/5000 used · 4000 left · resets 2026-12-23 03:00 PST · read 2026-12-23 02:00 PST",
    ];
    for w in want {
        assert!(has(&rows, w), "{w}: {rows:#?}");
    }
}

#[test]
fn reading_and_empty_answers_each_say_so() {
    let mut a = on_limits();
    let rows = drawn(&a, WIDTH, HEIGHT);
    assert_eq!(
        rows.iter().filter(|r| r.contains("│  reading…")).count(),
        2,
        "{rows:#?}"
    );
    a.update(Msg::Limits(2, Ok(vec![]), Ok(vec![])));
    let rows = drawn(&a, WIDTH, HEIGHT);
    assert!(has(&rows, "│  No subscription account."), "{rows:#?}");
    assert!(
        has(&rows, "│  Not read yet (or the worker's reads are off)."),
        "{rows:#?}"
    );
}

#[test]
fn the_view_writes_how_far_it_scrolls_and_shows_the_lines_scrolled_to() {
    let mut a = on_limits();
    let accounts = (0..30)
        .map(|i| plain(&format!("acc-{i:02}"), None, false))
        .collect();
    a.update(Msg::Limits(2, Ok(accounts), Ok(vec![github(0)])));
    let rows = drawn(&a, WIDTH, HEIGHT);
    let lines = 1 + 30 * 2 + 1 + 1 + 1;
    let height = usize::from(HEIGHT) - 4;
    assert_eq!(a.ops.limits.max.get(), lines - height);
    assert!(has(&rows, "│Accounts"), "{rows:#?}");
    a.key(KeyEvent::new(KeyCode::Char('G'), KeyModifiers::NONE));
    let rows = drawn(&a, WIDTH, HEIGHT);
    assert!(!has(&rows, "│Accounts"), "{rows:#?}");
    assert!(
        has(&rows, "│  core     5000/5000 used · 0 left"),
        "{rows:#?}"
    );
}
