use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::{cpu, memory};
use crate::app::{App, Msg};
use crate::fixtures::{app, drawn, pods};

const WIDTH: u16 = 140;
const HEIGHT: u16 = crate::ui::MIN_HEIGHT;

fn has(rows: &[String], want: &str) -> bool {
    rows.iter().any(|r| r.contains(want))
}

fn on_pods(p: Option<crate::api::infra::model::Pods>) -> App {
    let mut a = app();
    a.key(KeyEvent::new(KeyCode::Char('6'), KeyModifiers::NONE));
    if let Some(p) = p {
        a.update(Msg::Pods(2, Ok(p)));
    }
    a
}

#[test]
fn each_pod_shows_what_it_is_for_and_its_use_against_its_limits() {
    let rows = drawn(&on_pods(Some(pods())), WIDTH, HEIGHT);
    assert!(has(&rows, "┌ Pods · agents · 2 live ─"), "{rows:#?}");
    assert!(
        has(
            &rows,
            "│task-151-run                 run     Running  1/1 ↻0 cpu 250m/2 mem 512Mi/4Gi  node-a · implementation of Rust TUI with claude-opus"
        ),
        "{rows:#?}"
    );
    assert!(
        has(
            &rows,
            "│other-pod                    other   Pending  0/2 ↻3 cpu -/- mem -/-"
        ),
        "{rows:#?}"
    );
}

#[test]
fn the_title_says_when_metrics_are_off_or_the_list_is_cut() {
    let mut p = pods();
    p.metrics = false;
    p.truncated = true;
    let rows = drawn(&on_pods(Some(p)), WIDTH, HEIGHT);
    assert!(
        has(
            &rows,
            "┌ Pods · agents · 2 live · no metrics · more pods than listed ─"
        ),
        "{rows:#?}"
    );
}

#[test]
fn reading_down_and_empty_each_say_so() {
    let rows = drawn(&on_pods(None), WIDTH, HEIGHT);
    assert!(has(&rows, "│Reading the pods…"), "{rows:#?}");
    let mut down = pods();
    down.status = "DOWN".into();
    down.pods.clear();
    let rows = drawn(&on_pods(Some(down)), WIDTH, HEIGHT);
    assert!(
        has(
            &rows,
            "│Kubernetes or the database did not answer: no pod is listed."
        ),
        "{rows:#?}"
    );
    let mut none = pods();
    none.pods.clear();
    let rows = drawn(&on_pods(Some(none)), WIDTH, HEIGHT);
    assert!(has(&rows, "│No live pod."), "{rows:#?}");
}

#[test]
fn the_pods_tab_shows_only_while_offered() {
    let mut a = app();
    assert!(drawn(&a, WIDTH, HEIGHT)[0].contains("[6] Pods"));
    a.update(Msg::PodsStatus(Ok("OFF".into())));
    assert!(
        drawn(&a, WIDTH, HEIGHT)[0].ends_with("[/] Search [5] Builds [7] Limits"),
        "{}",
        drawn(&a, WIDTH, HEIGHT)[0]
    );
}

#[test]
fn cpu_and_memory_read_as_kubernetes_writes_them() {
    assert_eq!(cpu(0), "0m");
    assert_eq!(cpu(999), "999m");
    assert_eq!(cpu(1000), "1");
    assert_eq!(cpu(1500), "1.5");
    assert_eq!(cpu(1949), "1.9");
    assert_eq!(cpu(1950), "2", "rounded, not floored");
    assert_eq!(cpu(1999), "2");
    assert_eq!(memory(0), "0Mi");
    assert_eq!(memory(512 << 20), "512Mi");
    assert_eq!(memory(1 << 30), "1Gi");
    assert_eq!(memory(3 << 29), "1.5Gi");
    assert_eq!(memory((2 << 30) - (1 << 20)), "2Gi");
}
