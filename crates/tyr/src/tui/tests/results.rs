//! Results, the view of Check that shows a test run (`tyr events --tui`, `z e`).

use super::*;
use std::time::{Duration, Instant, SystemTime};
use tyr_core::api::events::results::{
    FILES_CHANGED, JUDGED_AGAIN, NONE_NAMED, PROJECT_CHANGED, ResultsArgs,
};

const RUN: &str = "test-results/run.log";

/// Writes `text` to `path` as if ten minutes ago, so that no look waits for more of it.
fn write_settled(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap();
    let f = std::fs::File::options().write(true).open(path).unwrap();
    f.set_modified(SystemTime::now() - Duration::from_secs(600))
        .unwrap();
}

fn settle(dir: &Path) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        write_settled(&p, &std::fs::read_to_string(&p).unwrap());
    }
}

fn args(path: &str) -> ResultsArgs {
    ResultsArgs {
        paths: vec![path.into()],
        head: None,
    }
}

/// The example, opened as `tyr events 'test-results/*' --tui` does.
fn shown() -> (Example, App) {
    let (d, mut app) = example();
    settle(&d.path().join("test-results"));
    app.name_results(args("test-results/*"));
    app.open_results();
    (d, app)
}

/// Goes through the event loop's part for the results until `done`, looking at the files at
/// once instead of every 2 s.
fn until(app: &mut App, what: &str, done: impl Fn(&App) -> bool) {
    let start = Instant::now();
    while !done(app) {
        assert!(start.elapsed() < Duration::from_secs(60), "never: {what}");
        if app.results.job.is_none() {
            app.results.look_soon();
        }
        app.follow_results();
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Goes on until the files were looked at anew, judged where need be, and nothing is left.
fn quiet(app: &mut App) {
    app.results.look_soon();
    app.follow_results();
    let start = Instant::now();
    while app.results.job.is_some() || app.results.due {
        assert!(start.elapsed() < Duration::from_secs(60));
        app.follow_results();
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn selected(app: &App) -> (u8, String) {
    let r = app.results.row(app.results.sel).unwrap();
    (r.level, r.word.clone())
}

fn has(app: &App, text: &str) -> bool {
    screen(app, 200, 45).contains(text)
}

/// <tyr-item id="b7d1e2a0-93c4-4f0e-8a55-6c1d2e3f4a01" type="unittest">
/// The example's run at 160, 100 and 70 columns: the verdict, the counts, by what it was judged,
/// that it is not the evidence, and the failing requirement with its test and results; the keys
/// go from the requirement to its test and the log's line, the item of each row focused, `e`
/// opens the log at that line, Enter goes to the item's links, `z e` to the problems and back.
/// <tyr-link type="verifies" target="c279272f-3a3e-4d95-8de9-47e47ffba99a"></tyr-link>
/// </tyr-item>
#[test]
fn a_run_is_read_from_the_requirement_to_the_line() {
    let (d, mut app) = shown();
    for (w, h) in [(160, 45), (100, 32), (70, 24)] {
        let s = screen(&app, w, h);
        for said in [
            "Results: what tyr events finds",
            "failed: 5 events in 2 files",
            "3 targets: 1 fail, 2 pass; 4 items through verifies: 1 fail, 3 pass",
            "judged now; this view is not the evidence",
            "against the project as it is now",
            "the evidence is what this gives: `tyr events",
            "▶  SW-BRK-2  Brake light output",
            "4a31d54d  fail",
            "test-results/run.log:11",
        ] {
            assert!(s.contains(said), "{w}: {said}\n{s}");
        }
        assert!(!s.lines().skip(1).any(|l| l.contains('✓')), "{s}");
    }
    assert_eq!(app.focused_id().unwrap(), {
        let i = app.ws.resolve("SW-BRK-2").unwrap();
        app.ws.item(i).id.clone()
    });
    app.handle_key(key(KeyCode::Down));
    let test = app.focused_id().unwrap();
    assert!(test.starts_with("4a31d54d"));
    app.handle_key(key(KeyCode::Down));
    assert_eq!(selected(&app), (3, "fail (failed)".into()));
    assert_eq!(app.focused_id().unwrap(), test);
    let root = tyr_core::store::canonical(d.path()).unwrap();
    let log = Action::Edit(root.join(RUN), 11, 1);
    assert_eq!(app.handle_key(key(KeyCode::Char('e'))), log);
    app.handle_key(key(KeyCode::Up));
    let Action::Edit(path, _, _) = app.handle_key(key(KeyCode::Char('e'))) else {
        panic!("{}", app.status);
    };
    assert!(path.ends_with("tests/test_light.py"), "{path:?}");
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(app.pane, Pane::Lists);
    assert!(screen(&app, 70, 24).contains("Upstream"));
    app.pane = Pane::Tree;
    view(&mut app, 'e');
    assert!(!app.results_shown());
    assert!(has(&app, "Check: what tyr check finds"));
    view(&mut app, 'e');
    assert!(app.results_shown());
    view(&mut app, 'c');
    assert!(!app.results_shown());
    assert!(has(&app, "Coverage: what tyr coverage finds"));
}

/// <tyr-item id="b7d1e2a0-93c4-4f0e-8a55-6c1d2e3f4a02" type="unittest">
/// A result file written again is said to have changed before it is judged again, by itself, the
/// selected row kept; while a dialog is open the rows stay and say that they may be out of date;
/// gone, the view says so and shows no row and no verdict of before; back, it is judged again.
/// <tyr-link type="verifies" target="c279272f-3a3e-4d95-8de9-47e47ffba99a"></tyr-link>
/// </tyr-item>
#[test]
fn results_follow_their_files() {
    let (d, mut app) = shown();
    let log = d.path().join(RUN);
    let text = std::fs::read_to_string(&log).unwrap();
    app.handle_key(key(KeyCode::Down));
    let was = app.focused_id();
    quiet(&mut app);
    assert_eq!(app.results.doubt(), None);

    // Under a dialog.
    app.handle_key(key(KeyCode::Char('z')));
    let first = "status=\"passed\" note=\"worst";
    let worse = text.replace(first, "status=\"failed\" note=\"worst");
    assert!(text != worse && text.contains(first));
    write_settled(&log, &worse);
    until(&mut app, "the change seen", |a| {
        a.results.stale == Some(FILES_CHANGED)
    });
    for _ in 0..20 {
        app.follow_results();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(has(&app, "may be out of date: the result files changed"));
    assert!(has(&app, "1 fail, 2 pass; 4 items"));
    app.handle_key(key(KeyCode::Esc));
    until(&mut app, "judged again", |a| a.results.doubt().is_none());
    assert_eq!(app.status, JUDGED_AGAIN);
    assert!(has(&app, "2 fail, 1 pass; 4 items"));
    assert_eq!(app.focused_id(), was);
    assert_eq!(selected(&app), (2, "fail".into()));

    // A judgement that ends under a dialog does not keep the files from being looked at.
    app.results.due = true;
    app.follow_results();
    assert!(app.results.job.as_ref().is_some_and(|j| j.judges));
    app.handle_key(key(KeyCode::Char('z')));
    write_settled(&log, &text);
    until(&mut app, "seen under the dialog", |a| {
        a.results.stale == Some(FILES_CHANGED)
    });
    app.handle_key(key(KeyCode::Esc));
    until(&mut app, "judged after it", |a| a.results.doubt().is_none());
    assert!(has(&app, "1 fail, 2 pass; 4 items"));

    // Written just now: waited for, and said meanwhile.
    std::fs::write(&log, &text).unwrap();
    until(&mut app, "the write seen", |a| a.results.stale.is_some());
    assert!(has(&app, "may be out of date"));
    write_settled(&log, &text);
    until(&mut app, "the log as it was", |a| {
        a.results.doubt().is_none()
    });
    assert!(has(&app, "1 fail, 2 pass; 4 items"));

    // Gone, and back.
    let away = d.path().join("away");
    std::fs::rename(d.path().join("test-results"), &away).unwrap();
    until(&mut app, "gone", |a| a.results.shown.refused.is_some());
    let s = screen(&app, 160, 45);
    assert!(s.contains("no file matches 'test-results/*'"), "{s}");
    assert!(!s.contains("fail"), "{s}");
    for k in ['j', 'G', 'e'] {
        assert_eq!(app.handle_key(key(KeyCode::Char(k))), Action::None);
    }
    std::fs::rename(&away, d.path().join("test-results")).unwrap();
    until(&mut app, "back", |a| a.results.shown.refused.is_none());
    assert!(has(&app, "1 fail, 2 pass; 4 items"));
}

/// <tyr-item id="b7d1e2a0-93c4-4f0e-8a55-6c1d2e3f4a03" type="unittest">
/// A project that changes under a run shown (a requirement added, the model's outcome) is said to
/// have changed at the next draw, and the run judged again by it, but not while it cannot be read,
/// which is said; a view left and shown again
/// says that the files are looked at before what it showed stands.
/// <tyr-link type="verifies" target="c279272f-3a3e-4d95-8de9-47e47ffba99a"></tyr-link>
/// </tyr-item>
#[test]
fn results_follow_the_project() {
    let (d, mut app) = shown();
    quiet(&mut app);
    let model = d.path().join("tyr-model.yaml");
    let text = std::fs::read_to_string(&model).unwrap();
    let (was, now) = ("pass: [passed]", "pass: [passed, failed]");
    assert!(text.contains(was));
    std::fs::write(
        &model,
        text.replace(was, now)
            .replace("fail: [failed, error]", "fail: [error]"),
    )
    .unwrap();
    app.reload().unwrap();
    app.follow_results();
    assert_eq!(app.results.stale, Some(PROJECT_CHANGED));
    assert!(has(
        &app,
        "may be out of date: the project changed; judging"
    ));
    until(&mut app, "judged again", |a| a.results.doubt().is_none());
    let s = screen(&app, 160, 45);
    assert!(s.contains("3 targets: 3 pass"), "{s}");
    assert!(s.contains("nothing open: 5 events in 2 files"), "{s}");

    // A model that does not load: nothing is judged by the one before, also with a new result.
    let good = std::fs::read_to_string(&model).unwrap();
    let log = d.path().join(RUN);
    let text = std::fs::read_to_string(&log).unwrap();
    std::fs::write(&model, "items: [\n").unwrap();
    assert!(app.reload().is_err());
    write_settled(&log, &(text.clone() + "\n"));
    app.follow_results();
    app.results.look_soon();
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(300) {
        app.follow_results();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(has(&app, "may be out of date: the project cannot be read"));
    assert!(!app.results.job.as_ref().is_some_and(|j| j.judges));
    std::fs::write(&model, good).unwrap();
    app.reload().unwrap();
    until(&mut app, "read again", |a| a.results.doubt().is_none());
    write_settled(&log, &text);
    until(&mut app, "the log as before", |a| a.results.stale.is_some());
    until(&mut app, "judged", |a| a.results.doubt().is_none());

    app.handle_key(key(KeyCode::Char('1')));
    app.follow_results();
    let log = d.path().join(RUN);
    let text = std::fs::read_to_string(&log).unwrap();
    write_settled(&log, &text.replace("status=\"failed\"", "status=\"error\""));
    app.handle_key(key(KeyCode::Char('4')));
    assert!(has(&app, "may be out of date: looking whether"));
    until(&mut app, "looked at", |a| a.results.doubt().is_none());
    assert!(has(&app, "3 targets: 1 fail, 2 pass"));
}

/// <tyr-item id="b7d1e2a0-93c4-4f0e-8a55-6c1d2e3f4a04" type="unittest">
/// Every other view, the check, its marks and the header are drawn the same with result files
/// named, shown and left as without; without files `z e` says how to name them; without event
/// types it is not offered, and a start with files named is refused as `tyr events` refuses it.
/// <tyr-link type="verifies" target="c279272f-3a3e-4d95-8de9-47e47ffba99a"></tyr-link>
/// </tyr-item>
#[test]
fn results_change_nothing_outside_their_view() {
    let (d, mut plain) = example();
    press(&mut plain, KeyCode::Char('4'));
    view(&mut plain, 'e');
    assert_eq!(plain.status, NONE_NAMED);
    assert!(!plain.results_shown());
    press(&mut plain, KeyCode::Esc);
    settle(&d.path().join("test-results"));
    let mut named = opened(d.path());
    named.name_results(args("test-results/*"));
    named.open_results();
    quiet(&mut named);
    assert!(has(&named, "Results:"));
    view(&mut named, 'e');
    named.focus_key_for_test("SW-BRK-2");
    plain.focus_key_for_test("SW-BRK-2");
    for c in ['4', '2', '1', '8', '3'] {
        for app in [&mut plain, &mut named] {
            press(app, KeyCode::Char(c));
            app.status.clear();
        }
        assert_eq!(screen(&plain, 160, 45), screen(&named, 160, 45), "{c}");
    }

    let bare = tempfile::tempdir().unwrap();
    std::fs::write(
        bare.path().join("tyr-model.yaml"),
        "files:\n  - {name: markdown, tags: hidden}\nitems:\n  - name: req\n",
    )
    .unwrap();
    let mut app = opened(bare.path());
    assert_eq!(app.results_refused(), None);
    press(&mut app, KeyCode::Char('4'));
    press(&mut app, KeyCode::Char('z'));
    assert!(!has(&app, "results of a test run"));
    app.name_results(args("a.log"));
    let ws = app.ws.clone();
    let said = tyr_core::api::events::run(
        &ws,
        &tyr_core::api::events::EventsArgs {
            paths: vec!["a.log".into()],
            ..Default::default()
        },
    );
    assert_eq!(app.results_refused().unwrap(), said.unwrap_err().message);
}

fn opened(root: &Path) -> App {
    let ws = Workspace::open(root, tyr_core::api::Access::ReadWrite).unwrap();
    App::new(ws, None).unwrap()
}

/// <tyr-item id="b7d1e2a0-93c4-4f0e-8a55-6c1d2e3f4a05" type="unittest">
/// With `--head REV` the run is judged as that version has the project, which the view names,
/// whatever changed since; a row of an item deleted since says that it is not in the project now,
/// and `e` opens nothing in its place. A tag that moves is followed. On a terminal of 60 by 12 the
/// view still says when it was judged, and that it is not the evidence.
/// <tyr-link type="verifies" target="c279272f-3a3e-4d95-8de9-47e47ffba99a"></tyr-link>
/// </tyr-item>
#[test]
fn a_run_at_a_version() {
    let (d, app) = example();
    drop(app);
    let root = d.path();
    settle(&root.join("test-results"));
    let model = root.join("tyr-model.yaml");
    let text = std::fs::read_to_string(&model).unwrap();
    std::fs::write(&model, format!("vcs: git\n{text}")).unwrap();
    for a in [
        &["init", "-q"][..],
        &["add", "-A"],
        &["commit", "-qm", "v1"],
        &["tag", "v1"],
    ] {
        assert!(git(root, a));
    }
    std::fs::remove_file(root.join("tests/test_light.py")).unwrap();
    let mut app = opened(root);
    let at = ResultsArgs {
        head: Some("v1".into()),
        ..args("test-results/*")
    };
    app.name_results(at);
    app.open_results();
    let s = screen(&app, 160, 45);
    assert!(s.contains("│at v1 ("), "{s}");
    let command = "tyr events \"test-results/*\" --head v1 --strict";
    assert_eq!(app.results.shown.command, command);
    assert!(s.contains("3 targets: 1 fail, 2 pass"), "{s}");
    app.handle_key(key(KeyCode::Down));
    assert!(has(&app, "not in the project now: 4a31d54d"));
    assert_eq!(app.handle_key(key(KeyCode::Char('e'))), Action::None);
    assert_eq!(app.status, "this item is not in the project now");
    for (w, h) in [(60, 12), (70, 16)] {
        let s = screen(&app, w, h);
        assert!(
            s.contains("judged now; this view is not the evidence"),
            "{s}"
        );
    }

    let was = app.results.shown.against.clone();
    for a in [&["commit", "-qam", "v2"][..], &["tag", "-f", "v1"]] {
        assert!(git(root, a));
    }
    until(&mut app, "the tag moved", |a| {
        a.results.shown.against != was
    });
    assert!(has(&app, "2 targets: 2 pass"), "{}", screen(&app, 160, 45));
}
