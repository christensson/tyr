//! The tests of a run as the UIs show it (ADR 0060).

use std::path::Path;
use std::time::{Duration, SystemTime};

use super::*;
use crate::api::events::tests::{event, id, project};
use crate::api::events::{Linking, run};
use crate::api::{Access, cases};
use crate::graph::ItemRef;

const RUN: &str = "<tyr-event-source type=\"run\"/>\n";

fn opened(dir: &Path) -> Workspace {
    Workspace::open(dir, Access::ReadOnly).unwrap()
}

fn named(paths: &[&str]) -> ResultsArgs {
    ResultsArgs {
        paths: paths.iter().map(|p| p.to_string()).collect(),
        head: None,
    }
}

fn judged(ws: &Workspace, paths: &[&str]) -> Results {
    results(ws, &named(paths), &Kept::default())
}

/// Writes `text` to `path` as if `ago` ago.
fn write(path: &Path, text: &str, ago: Duration) {
    std::fs::write(path, text).unwrap();
    let f = std::fs::File::options().write(true).open(path).unwrap();
    f.set_modified(SystemTime::now() - ago).unwrap();
}

const LONG_AGO: Duration = Duration::from_secs(600);

/// A project of a passing and a failing test, and its directory.
fn two_tests() -> (tempfile::TempDir, std::path::PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let dir = crate::store::canonical(d.path()).unwrap();
    project(
        &dir,
        &[(0x11, &[0x01], false), (0x12, &[0x02], false)],
        &[1, 2],
    );
    std::fs::create_dir(dir.join("logs")).unwrap();
    (d, dir)
}

/// <tyr-item id="a4b0c0f1-5d8e-4a37-9b61-2f0d7c3e5a01" type="unittest">
/// Over every case with a run's results: the rows that a UI shows start with those of
/// `tyr events`, `failed` and the verdict are those of `--strict` but for the word `ok`, each
/// item judged, each target, each problem and each file read is in a row, and what `tyr events`
/// refuses is refused with its message and shows no row.
/// <tyr-link type="verifies" target="1316a5ad-b88a-44eb-b351-83e4d5edbe13"></tyr-link>
/// </tyr-item>
#[test]
fn a_ui_shows_all_that_events_says() {
    let (mut shown, mut passed) = (0, 0);
    for name in cases::case_names() {
        let dir = cases::cases_dir().join(&name);
        let text = std::fs::read_to_string(dir.join("expected.json")).unwrap();
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        let args: Vec<String> = serde_json::from_value(v["args"].clone()).unwrap_or_default();
        let paths = cases::event_paths(&args);
        let Ok(ws) = Workspace::open(&dir, Access::ReadOnly) else {
            continue;
        };
        if paths.is_empty() {
            continue;
        }
        let args = EventsArgs {
            paths: paths.clone(),
            strict: true,
            ..Default::default()
        };
        let ui = ResultsArgs { paths, head: None };
        let ui = results(&ws, &ui, &Kept::default());
        let r = match run(&ws, &args) {
            Ok(r) => r,
            Err(e) => {
                assert_eq!(ui.refused, Some(e.message), "{name}");
                assert!(ui.rows.is_empty() && ui.verdict.is_empty(), "{name}");
                continue;
            }
        };
        shown += 1;
        assert_eq!(ui.refused, None, "{name}");
        assert_eq!(ui.failed, !r.ok, "{name}");
        let first = if r.ok {
            passed += 1;
            "nothing open"
        } else {
            r.overall().word()
        };
        assert_eq!(
            ui.verdict,
            format!("{first}: {}", verdict_words(&r)),
            "{name}"
        );
        let rows = open(&ws, &r);
        assert_eq!(ui.rows[..rows.len()], rows, "{name}");
        // The group each row is in.
        let mut group = "";
        let rows: Vec<(&str, &OpenRow)> = (ui.rows.iter())
            .map(|r| {
                if r.level == 0 {
                    group = &r.word;
                }
                (group, r)
            })
            .collect();
        for (k, (group, row)) in rows.iter().enumerate().filter(|(_, r)| r.1.level == 0) {
            let below = rows[k + 1..].iter().take_while(|r| r.1.level > 0);
            let top = below.clone().map(|r| r.1.level).min().unwrap();
            let n = below.filter(|r| r.1.level == top).count();
            assert_eq!(row.text, n.to_string(), "{name}: {group}");
            assert_eq!(
                k < ui.open,
                open_group(group),
                "{name}: {group}: {}",
                ui.open
            );
        }
        for t in &r.types {
            for i in t.through.iter().flat_map(|x| &x.items) {
                let here = |(group, r): &&(&str, &OpenRow)| {
                    r.level == 1 && r.id == i.item.id && *group == i.status.word()
                };
                assert!(rows.iter().any(|r| here(&r)), "{name}: {}", i.item.id);
                // Beside an item that is not open, each target with its outcome.
                for l in i.targets.iter().filter(|_| i.status.accepted()) {
                    let says = |l: &Linking, r: &OpenRow| match l.out_of_scope {
                        Some(_) => r.word == Status::OutOfScope.word(),
                        None => r.word == l.outcome.word(),
                    };
                    let found = |(_, r): &(&str, &OpenRow)| r.id == l.id && says(l, r);
                    assert!(rows.iter().any(found), "{name}: {}", l.id);
                }
            }
            for t in &t.targets {
                let word = t.outcome.map_or("", Verdict::word);
                let found =
                    |(_, r): &(&str, &OpenRow)| r.level == 2 && r.id == t.item.id && r.word == word;
                assert!(rows.iter().any(found), "{name}: target {}", t.item.id);
            }
        }
        let of = |word: &str| rows.iter().filter(|r| r.0 == word && r.1.level > 0).count();
        assert_eq!(of(PROBLEMS), r.diagnostics.len(), "{name}");
        assert_eq!(of(FILES), r.files.len(), "{name}");
    }
    assert!(shown > 40 && passed > 2, "{shown} {passed}");
}

/// Whether the group `word` is one of what is open.
fn open_group(word: &str) -> bool {
    let after = [
        super::super::EXCUSED,
        PROBLEMS,
        NOTES,
        FILES,
        NOT_JUDGED,
        TARGETS_PASS,
    ];
    !after.contains(&word) && !(Status::ALL.into_iter()).any(|s| s.accepted() && s.word() == word)
}

/// <tyr-item id="a4b0c0f1-5d8e-4a37-9b61-2f0d7c3e5a02" type="unittest">
/// An answer is out of date once a file it was made of was written again (also in the same
/// length), is gone, or is back, or another one matches a glob or a name; files written a
/// moment ago are waited for, at most 15 s, and judged once more where they were read as they
/// were written; one pattern of two that finds nothing is refused, as on the command line.
/// <tyr-link type="verifies" target="1316a5ad-b88a-44eb-b351-83e4d5edbe13"></tyr-link>
/// </tyr-item>
#[test]
fn result_files_that_change_are_judged_again() {
    let (_d, dir) = two_tests();
    let ws = opened(&dir);
    let (one, both) = (named(&["logs/*.log"]), named(&["logs/*.log", "more/b.xml"]));
    let log = dir.join("logs/a.log");
    let judge = Next::Judge { changed: true };
    let look = |w: &mut Watch, walk| {
        let now = w.files().unwrap().again(&ws, &one, walk);
        (w.looked(&now), now)
    };

    write(&log, &(RUN.to_string() + &event(0x11, "passed")), LONG_AGO);
    let mut w = Watch::default();
    let now = Files::find(&ws, &one);
    assert_eq!(w.looked(&now), Next::Judge { changed: false });
    w.judged(now);
    assert_eq!(look(&mut w, false).0, Next::Stands);

    // Written again in the same length, just now: waited for, then judged.
    write(
        &log,
        &(RUN.to_string() + &event(0x11, "failed")),
        Duration::ZERO,
    );
    let (next, mut now) = look(&mut w, false);
    assert_eq!(next, Next::Wait);
    // It goes on being written: judged all the same in the end.
    now.taken += LONGEST_WAIT - Duration::from_secs(1);
    now.found.as_mut().unwrap()[0].1 = Some((now.taken, 1));
    assert_eq!(w.looked(&now), Next::Wait);
    now.taken += Duration::from_secs(1);
    now.found.as_mut().unwrap()[0].1 = Some((now.taken, 2));
    assert_eq!(w.looked(&now), judge);
    // Judged as it was written: once more when it has settled, though it looks the same.
    w.judged(now.clone());
    now.taken += Duration::from_secs(1);
    assert_eq!(w.looked(&now), Next::Stands);
    now.taken += Duration::from_secs(5);
    assert_eq!(w.looked(&now), Next::Judge { changed: false });
    w.judged(now.clone());
    now.taken += Duration::from_secs(5);
    assert_eq!(w.looked(&now), Next::Stands);

    // Another file, one gone, the last one gone, and back.
    write(&log, RUN, LONG_AGO);
    w.judged(Files::find(&ws, &one));
    let other = dir.join("logs/b.log");
    write(&other, RUN, LONG_AGO);
    let (next, now) = look(&mut w, false);
    assert_eq!(next, judge);
    w.judged(now);
    std::fs::remove_file(&other).unwrap();
    let (next, now) = look(&mut w, false);
    assert_eq!(next, judge);
    w.judged(now);
    std::fs::remove_dir_all(dir.join("logs")).unwrap();
    let (next, now) = look(&mut w, false);
    assert_eq!(next, judge);
    w.judged(now);
    let gone = judged(&ws, &["logs/*.log"]);
    assert_eq!(gone.refused.unwrap(), "no file matches 'logs/*.log'");
    assert!(gone.rows.is_empty());
    assert_eq!(look(&mut w, false).0, Next::Stands);
    std::fs::create_dir(dir.join("logs")).unwrap();
    write(&log, RUN, LONG_AGO);
    assert_eq!(look(&mut w, false).0, judge);

    // One of two names finds nothing: refused, until it is there.
    let half = Files::find(&ws, &both);
    let r = judged(&ws, &["logs/*.log", "more/b.xml"]);
    assert_eq!(r.refused.unwrap(), "no such file: more/b.xml");
    w.judged(half);
    std::fs::create_dir(dir.join("more")).unwrap();
    write(&dir.join("more/b.xml"), RUN, LONG_AGO);
    let now = w.files().unwrap().again(&ws, &both, false);
    assert_eq!(w.looked(&now), judge);
}

/// <tyr-item id="a4b0c0f1-5d8e-4a37-9b61-2f0d7c3e5a03" type="unittest">
/// The command beside the rows quotes what a shell would take apart and leaves out empty names;
/// a row's file is found wherever it was named from: the project, a folder in it or outside.
/// <tyr-link type="verifies" target="1316a5ad-b88a-44eb-b351-83e4d5edbe13"></tyr-link>
/// </tyr-item>
#[test]
fn files_named_from_anywhere_are_found() {
    let (_d, dir) = two_tests();
    let outside = tempfile::tempdir().unwrap();
    let outside = crate::store::canonical(outside.path()).unwrap();
    let failed = RUN.to_string() + &event(0x12, "failed");
    write(&dir.join("logs/a run.log"), &failed, LONG_AGO);
    write(&outside.join("o.log"), &failed, LONG_AGO);
    let o = outside.join("o.log").display().to_string();
    for (from, name) in [
        (&dir, "logs/a run.log"),
        (&dir.join("logs"), "a run.log"),
        (&dir.join("logs"), "*.log"),
        (&dir, o.as_str()),
    ] {
        let ws = opened(from);
        let r = judged(&ws, &[name, " "]);
        assert_eq!(r.refused, None);
        assert_eq!(
            r.command,
            crate::words!("tyr events {} --strict", command_word(name))
        );
        let row = r.rows.iter().find(|r| r.level == 3).unwrap();
        let path = r.path(&row.file).unwrap();
        assert_eq!(row.line, 2);
        assert!(crate::store::is_file(path), "{path:?}");
    }
    assert_eq!(command_word("a run.log"), "\"a run.log\"");
}

/// <tyr-item id="c2f8b17d-94a3-4d6e-b0c5-17e3a85d6f04" type="unittest">
/// A result file, or a pattern, has one place however it is spelled and from wherever it is
/// named: with `/` or `\` on Windows, with `.` and `..`; `..` after a link stays, since it is
/// another folder there, and so does all of a path that keeps its `\\?\`.
/// <tyr-link type="verifies" target="f661a0c5-4366-436f-a282-57280d0dbe1a"></tyr-link>
/// </tyr-item>
#[test]
fn a_file_has_one_place_however_it_is_named() {
    // `link` stands for a link, in whose place `..` is another folder.
    let spelt = |path: &str, windows| one_spelling(path, windows, |dir| !dir.ends_with("link"));
    for (path, one) in [
        (r"C:\p\test-results/run.log", r"C:\p\test-results\run.log"),
        (
            r"c:/p/.\test-results//run.log",
            r"C:\p\test-results\run.log",
        ),
        (
            r"C:\p\link\../test-results/*.log",
            r"C:\p\test-results\*.log",
        ),
        (r"C:\..\p\.", r"C:\p"),
        (r"\\host\share/../p\../a.log", r"\\host\share\a.log"),
        (r"\\?\C:\p\a/b\..\c", r"\\?\C:\p\a/b\..\c"),
    ] {
        assert_eq!(spelt(path, true), one, "{path}");
        assert_eq!(spelt(one, true), one);
    }
    for (path, one) in [
        ("/p/./logs//a.log", "/p/logs/a.log"),
        ("/p/more/../logs/*.log", "/p/logs/*.log"),
        ("/p/a/b/../../../../logs/a.log", "/logs/a.log"),
        ("/p/link/../logs/a.log", "/p/link/../logs/a.log"),
        ("/p/link/../../a.log", "/p/link/../../a.log"),
        (r"/p/a\b.log", r"/p/a\b.log"),
    ] {
        assert_eq!(spelt(path, false), one, "{path}");
        assert_eq!(spelt(one, false), one);
    }

    // As the files of a project, from its folder and from one in it.
    let (_d, dir) = two_tests();
    write(&dir.join("logs/a.log"), RUN, LONG_AGO);
    let at = |from: &Path, name: &str| places(&opened(from), &named(&[name]));
    let one = at(&dir, "logs/a.log");
    for name in ["./logs/a.log", "logs//a.log", "logs/../logs/./a.log"] {
        assert_eq!(at(&dir, name), one, "{name}");
    }
    for name in ["a.log", "./a.log", "../logs/a.log"] {
        assert_eq!(at(&dir.join("logs"), name), one, "{name}");
    }
    assert_ne!(at(&dir, "logs/b.log"), one);
    #[cfg(unix)]
    {
        // Another file with the same words: `..` of a link is not the folder it stands in.
        let other = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(other.path().join("in")).unwrap();
        std::fs::create_dir(other.path().join("logs")).unwrap();
        write(&other.path().join("logs/a.log"), RUN, LONG_AGO);
        std::os::unix::fs::symlink(other.path().join("in"), dir.join("link")).unwrap();
        assert_ne!(at(&dir, "link/../logs/a.log"), one);
    }
}

/// <tyr-item id="d1c7e0a6-3b52-4f0e-8a94-6e2b9f41c705" type="unittest">
/// A change of a file is seen, and judged, however the file or its pattern was named, with
/// either separator where the system has two.
/// <tyr-link type="verifies" target="1316a5ad-b88a-44eb-b351-83e4d5edbe13"></tyr-link>
/// </tyr-item>
#[test]
fn a_change_is_seen_however_the_file_is_named() {
    let (_d, dir) = two_tests();
    let log = dir.join("logs/a.log");
    let mut names = vec![
        "logs/a.log".to_string(),
        "./logs/../logs//a.log".into(),
        "logs/*.log".into(),
        log.display().to_string(),
    ];
    if cfg!(windows) {
        names.extend([r"logs\a.log".into(), r".\logs\*.log".into()]);
        names.push(plain(&log).replace('\\', "/"));
        names.push(plain(&log).to_lowercase());
    }
    for name in &names {
        let ws = opened(&dir);
        let args = named(&[name]);
        write(&log, &(RUN.to_string() + &event(0x12, "failed")), LONG_AGO);
        let mut watch = Watch::default();
        watch.judged(Files::find(&ws, &args));
        assert!(judged(&ws, &[name]).failed, "{name}");
        let look = |w: &Watch, walk| w.files().unwrap().again(&ws, &args, walk);
        assert_eq!(watch.looked(&look(&watch, false)), Next::Stands, "{name}");
        // Of the same length: only its time tells.
        let passed = RUN.to_string() + &event(0x12, "passed");
        write(&log, &passed, LONG_AGO / 2);
        for walk in [false, true] {
            let now = look(&watch, walk);
            let next = watch.clone().looked(&now);
            assert_eq!(next, Next::Judge { changed: true }, "{name}");
        }
    }
}

/// <tyr-item id="a4b0c0f1-5d8e-4a37-9b61-2f0d7c3e5a04" type="unittest">
/// The row selected before is found again after a run is judged anew: the same item below the
/// same one, though rows came before it, also where a test stands at two items; else none.
/// <tyr-link type="verifies" target="1316a5ad-b88a-44eb-b351-83e4d5edbe13"></tyr-link>
/// </tyr-item>
#[test]
fn the_selected_row_is_found_again() {
    let d = tempfile::tempdir().unwrap();
    let dir = crate::store::canonical(d.path()).unwrap();
    project(
        &dir,
        &[(0x11, &[0x01, 0x02], false), (0x12, &[0x00], false)],
        &[0, 1, 2],
    );
    let log = dir.join("a.log");
    let ws = opened(&dir);
    write(&log, &(RUN.to_string() + &event(0x11, "failed")), LONG_AGO);
    let was = judged(&ws, &["a.log"]);
    let more = RUN.to_string() + &event(0x12, "failed") + &event(0x11, "failed");
    write(&log, &more, LONG_AGO);
    let now = judged(&ws, &["a.log"]);
    let above = |rows: &[OpenRow], k: usize| {
        let at = rows[..k].iter().rposition(|r| r.level == 1);
        rows[at.unwrap()].id.clone()
    };
    let at: Vec<usize> = (0..was.rows.len())
        .filter(|&k| was.rows[k].level == 2 && was.rows[k].id == id(0x11))
        .collect();
    assert_eq!(at.len(), 2);
    for k in at {
        let n = now.row_again(&was.rows, k).unwrap();
        assert_eq!(now.rows[n].id, id(0x11));
        assert_eq!(above(&now.rows, n), above(&was.rows, k));
    }
    write(&log, RUN, LONG_AGO);
    let result = was.rows.iter().position(|r| r.level == 3).unwrap();
    assert_eq!(judged(&ws, &["a.log"]).row_again(&was.rows, result), None);
}

/// <tyr-item id="a4b0c0f1-5d8e-4a37-9b61-2f0d7c3e5a05" type="unittest">
/// A test that two event types judge is in a row of each, also where the second goes through no
/// link.
/// <tyr-link type="verifies" target="1316a5ad-b88a-44eb-b351-83e4d5edbe13"></tyr-link>
/// </tyr-item>
#[test]
fn a_target_of_two_types_is_in_a_row_of_each() {
    let (_d, dir) = two_tests();
    let model = dir.join("tyr-model.yaml");
    let text = std::fs::read_to_string(&model).unwrap();
    let more = concat!(
        "  - name: look\n    label: Looks\n    targets: test\n",
        "    fields: [{name: status, type: verdict}]\n",
        "    outcome: {field: status, pass: [passed], fail: [failed]}\n",
    );
    std::fs::write(&model, text + more).unwrap();
    let look = event(0x11, "passed").replace("<tyr-event ", "<tyr-event type=\"look\" ");
    let log = RUN.to_string() + &event(0x11, "passed") + &event(0x12, "passed") + &look;
    write(&dir.join("logs/a.log"), &log, LONG_AGO);
    let r = judged(&opened(&dir), &["logs/a.log"]);
    let at = (r.rows.iter()).position(|r| r.word == TARGETS_PASS && r.title == "Looks");
    let k = at.unwrap_or_else(|| panic!("{:#?}", r.rows));
    assert_eq!(r.rows[k + 1].id, id(0x11));
    assert!(!(r.rows.iter()).any(|r| r.word == TARGETS_PASS && r.title == "Results"));
}

/// <tyr-item id="6bfade4a-3407-4859-9b22-84e6092d47ad" type="unittest">
/// What the server writes of a run's results is read back whole by the browser's reader, for
/// every case with a run's results and for a refusal, each field in use somewhere; an answer
/// that lacks a field, or has one of another kind, is not read at all.
/// <tyr-link type="verifies" target="f661a0c5-4366-436f-a282-57280d0dbe1a"></tyr-link>
/// </tyr-item>
#[test]
fn a_browser_reads_what_the_server_wrote() {
    let mut used = std::collections::BTreeSet::new();
    let mut rows = 0;
    for name in cases::case_names() {
        let dir = cases::cases_dir().join(&name);
        let text = std::fs::read_to_string(dir.join("expected.json")).unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        let args: Vec<String> = serde_json::from_value(v["args"].clone()).unwrap_or_default();
        let paths = cases::event_paths(&args);
        let Ok(ws) = Workspace::open(&dir, Access::ReadOnly) else {
            continue;
        };
        if paths.is_empty() {
            continue;
        }
        let mut shown = Shown {
            none: None,
            at: 1_800_000_000,
            stale: Some(FILES_CHANGED.into()),
            results: results(&ws, &ResultsArgs { paths, head: None }, &Kept::default()),
        };
        let wire = serde_json::to_string(&shown.to_json()).unwrap();
        let wire: Value = serde_json::from_str(&wire).unwrap();
        // The counts for the first page stay in the server.
        shown.results.tested = None;
        assert_eq!(Shown::read(&wire), Some(shown), "{name}");
        rows += wire["rows"].as_array().unwrap().len();
        let row_fields = wire["rows"].as_array().into_iter().flatten().flat_map(|r| {
            let r = r.as_object().unwrap();
            r.keys().map(|k| format!("rows.{k}")).collect::<Vec<_>>()
        });
        used.extend(row_fields);
        for (field, value) in wire.as_object().unwrap() {
            if !value.is_null() {
                used.insert(field.clone());
            }
            let mut other = wire.clone();
            other.as_object_mut().unwrap().remove(field);
            assert_eq!(Shown::read(&other), None, "{name}: without {field}");
            other[field] = json!({"of": "another kind"});
            assert_eq!(Shown::read(&other), None, "{name}: another {field}");
        }
    }
    assert!(rows > 100, "{rows}");
    let all = "against alert at command counts failed files open rows stale verdict \
               rows.file rows.id rows.level rows.line rows.name rows.text rows.title rows.word";
    for field in all.split_whitespace() {
        assert!(used.contains(field), "{field}: in no case");
    }
    let of_another = Shown {
        none: Some(NONE_NAMED_WEB.into()),
        results: Results {
            refused: Some("no such file".into()),
            rows: vec![OpenRow {
                level: 1,
                project: Some("tyr/library".into()),
                ..OpenRow::default()
            }],
            ..Results::default()
        },
        ..Shown::default()
    };
    assert_eq!(Shown::read(&of_another.to_json()), Some(of_another));
    assert_eq!(Shown::read(&json!({"error": "x"})), None);
}

/// <tyr-item id="6f3add53-df64-4b9c-a815-7bb60cdfe03d" type="unittest">
/// What stands above the rows says first that results may be out of date and why, always that they
/// are not the evidence, and gives no verdict before anything was judged. A word that is no pass
/// stands out in every row, and that of a heading only where something is open.
/// <tyr-link type="verifies" target="f661a0c5-4366-436f-a282-57280d0dbe1a"></tyr-link>
/// </tyr-item>
#[test]
fn the_head_says_how_sure_the_results_are() {
    let (_d, dir) = two_tests();
    let log = "<tyr-event-source type=\"run\"/>\n";
    write(
        &dir.join("logs/a.log"),
        &format!("{log}{}", event(0x11, "passed")),
        LONG_AGO,
    );
    let r = judged(&opened(&dir), &["logs/a.log"]);
    let lines = r.head(1000, 1300, Some(FILES_CHANGED), true, false);
    let first = format!("may be out of date: {FILES_CHANGED}; judging again…");
    assert_eq!(lines[0], (Tone::Warn, first));
    assert_eq!(lines[1].1, format!("judged 5 min ago; {NOT_THE_EVIDENCE}"));
    assert_eq!(lines[2], (Tone::Failed, r.verdict.clone()));
    let last = crate::hint!("{THE_EVIDENCE} `{}`", r.command);
    assert_eq!(lines.last().unwrap(), &(Tone::Muted, last));
    // Nothing judged yet: whatever the results hold, no verdict.
    assert_eq!(
        r.head(0, 1300, None, true, false),
        [(Tone::Muted, "judging…".into())]
    );
    let unread = r.head(0, 1300, Some(PROJECT_UNREAD), false, false);
    assert_eq!(unread, [(Tone::Warn, PROJECT_UNREAD.into())]);
    for (k, row) in r.rows.iter().enumerate() {
        let tone = r.tone(k);
        match row.level {
            0 => assert!(
                k < r.open || row.word == PROBLEMS || tone == Tone::Plain,
                "{row:?}"
            ),
            _ if row.word.is_empty() || row.word.starts_with("pass") => {
                assert_eq!(tone, Tone::Plain, "{row:?}")
            }
            _ => assert_ne!(tone, Tone::Plain, "{row:?}"),
        }
    }
    assert!(
        (0..r.open).any(|k| r.rows[k].word == "none"),
        "{:?}",
        r.rows
    );
}

/// The rows of the item `id` that are its own: its status through each link, and as a target its
/// outcome.
fn own<'a>(r: &'a Results, id: &str, level: u8) -> Vec<&'a OpenRow> {
    let own = |x: &&OpenRow| x.level == level && x.id == id && x.name.is_empty();
    r.rows.iter().filter(own).collect()
}

/// <tyr-item id="b66305ca-2a05-4e55-b47e-b8ae0bdfc898" type="unittest">
/// Of every item of the brake example and of every case with a run, the item pane says what
/// `tyr events` says of the whole run: the status through each link, each test that gives it with
/// its outcome for that item, each result of a test once with its line of the log, passes too, and
/// for a test its own outcome and the status of each item it counts for. An item that the run does
/// not name has one row that says so. Each status and outcome is met in some item.
/// <tyr-link type="verifies" target="efd732e5-ed21-4543-94f5-3d03e3e86611"></tyr-link>
/// </tyr-item>
#[test]
fn an_item_has_the_status_that_events_gives_it() {
    let brake = cases::cases_dir().join("../../examples/brake");
    let mut all = vec![(brake, vec!["test-results/*".to_string()])];
    for name in cases::case_names() {
        let dir = cases::cases_dir().join(&name);
        let text = std::fs::read_to_string(dir.join("expected.json")).unwrap();
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        let args: Vec<String> = serde_json::from_value(v["args"].clone()).unwrap_or_default();
        all.push((dir, cases::event_paths(&args)));
    }
    let mut met = std::collections::BTreeSet::new();
    let mut silent = 0;
    for (dir, paths) in all {
        let Ok(ws) = Workspace::open(&dir, Access::ReadOnly) else {
            continue;
        };
        let args = EventsArgs {
            paths: paths.clone(),
            strict: true,
            ..Default::default()
        };
        let Some(r) = Some(&paths)
            .filter(|p| !p.is_empty())
            .and_then(|_| run(&ws, &args).ok())
        else {
            continue;
        };
        let at = ResultsArgs { paths, head: None };
        let (shown, by_item) = super::judged(&ws, &at, &Kept::default());
        let world = ws.snapshot().world();
        let items = (world.members.iter().enumerate()).flat_map(|(k, m)| {
            let n = m.as_ref().map_or(0, |m| m.project.items.len());
            (0..n).map(move |item| ItemRef { project: k, item })
        });
        for i in items {
            let of = ws.summary_ref(i);
            let pane = by_item.item(&shown, of.project.as_deref(), &of.id);
            let name = format!("{}: {}", dir.display(), qualified(&of));
            assert_eq!((&pane.refused, &pane.against), (&None, &shown.against));
            let is = |x: &crate::api::ItemSummary| x.id == of.id && x.project == of.project;
            // Its status, and what gives it.
            let through = || {
                r.types
                    .iter()
                    .flat_map(|t| t.through.iter().map(move |x| (t, x)))
            };
            let want: Vec<_> = through()
                .flat_map(|(t, x)| x.items.iter().map(move |i| (t, i)))
                .filter(|(_, i)| is(&i.item))
                .collect();
            let rows = own(&pane, &of.id, 1);
            let said: Vec<&str> = rows.iter().map(|r| r.word.as_str()).collect();
            let statuses: Vec<&str> = want.iter().map(|(_, i)| i.status.word()).collect();
            assert_eq!(said, statuses, "{name}");
            met.extend(statuses);
            for (row, (t, i)) in rows.iter().zip(&want) {
                let at = pane
                    .rows
                    .iter()
                    .position(|r| std::ptr::eq(r, *row))
                    .unwrap();
                let below = || pane.rows[at + 1..].iter().take_while(|r| r.level > 1);
                let targets: Vec<(&str, &str)> = below()
                    .filter(|r| r.level == 2)
                    .map(|r| (r.id.as_str(), r.word.as_str()))
                    .collect();
                let want: Vec<(&str, &str)> = (i.targets.iter())
                    .map(|l| match l.out_of_scope {
                        Some(_) => (l.id.as_str(), Status::OutOfScope.word()),
                        None => (l.id.as_str(), l.outcome.word()),
                    })
                    .collect();
                assert_eq!(targets, want, "{name}");
                let results = below().filter(|r| r.level == 3).count();
                let names: Vec<&String> = i.targets.iter().map(|l| &l.name).collect();
                let of_them =
                    |t: &&crate::api::events::TargetRow| names.contains(&&qualified(&t.item));
                let events: usize = (t.targets.iter())
                    .filter(of_them)
                    .map(|t| t.events.len())
                    .sum();
                assert_eq!(results, events, "{name}");
            }
            // As a target.
            let targets = r
                .types
                .iter()
                .flat_map(|t| &t.targets)
                .filter(|t| is(&t.item));
            let rows = own(&pane, &of.id, 2);
            for t in targets {
                let word = t.outcome.map_or("", Verdict::word);
                assert!(rows.iter().any(|r| r.word == word), "{name}: {rows:?}");
                for e in &t.events {
                    let place = |r: &&OpenRow| (&r.file, r.line) == (&e.file, e.line);
                    let found: Vec<_> = pane.rows.iter().filter(place).collect();
                    assert_eq!(found.len(), 1, "{name}: {}:{}", e.file, e.line);
                    let word = e.outcome.map_or("", Verdict::word);
                    assert!(found[0].word.starts_with(word), "{name}: {:?}", found[0]);
                }
            }
            // Without an event, out of scope only where no item needs it.
            let needed = |l: &crate::api::events::Linking| {
                l.out_of_scope.is_none() && ws.summary_ref(l.at) == of
            };
            let mut all = through()
                .flat_map(|(_, x)| &x.items)
                .flat_map(|i| &i.targets);
            if all.any(needed) {
                let out = Status::OutOfScope.word();
                assert!(rows.iter().any(|r| r.word != out), "{name}: {rows:?}");
            }
            let links = |i: &&crate::api::events::StatusRow| {
                i.targets.iter().any(|l| ws.summary_ref(l.at) == of)
            };
            for i in through().flat_map(|(_, x)| &x.items).filter(links) {
                assert!(!rows.is_empty(), "{name}");
                let says = |r: &OpenRow| {
                    (r.level, &r.id, r.word.as_str()) == (1, &i.item.id, i.status.word())
                };
                assert!(pane.rows.iter().any(says), "{name}: {}", i.item.id);
            }
            if pane.rows.iter().any(|r| r.text == NOTHING_OF_IT) {
                assert_eq!(pane.rows.len(), 1, "{name}");
                silent += 1;
            } else {
                assert!(rows.len() + want.len() > 0, "{name}: {:?}", pane.rows);
            }
        }
    }
    assert_eq!(met.len(), Status::ALL.len(), "{met:?}");
    assert!(silent > 0);
}

/// <tyr-item id="56c13c71-5ac8-4856-816e-65c3d7fb8217" type="unittest">
/// What is said of an item says how sure it is: a run on another commit and problems in the
/// events, whether or not the item has a part in them; the version it was judged at when that is
/// not the project of now; and of files that `tyr events` refuses that refusal and no row. The
/// other results of the run stay out of it, and it is read back in the browser as it was made.
/// <tyr-link type="verifies" target="efd732e5-ed21-4543-94f5-3d03e3e86611"></tyr-link>
/// </tyr-item>
#[test]
fn an_item_says_how_sure_its_results_are() {
    let (_d, dir) = two_tests();
    let log = dir.join("logs/a.log");
    let text = format!(
        "{RUN}{}{}{}",
        event(0x11, "passed"),
        event(0x12, "failed"),
        event(0x77, "passed")
    );
    write(&log, &text, LONG_AGO);
    let ws = opened(&dir);
    let at = named(&["logs/a.log"]);
    let (all, by_item) = super::judged(&ws, &at, &Kept::default());
    let pane = by_item.item(&all, None, &id(0x11));
    let said = |r: &Results, doubt: Option<&str>| -> Vec<String> {
        let lines = r.brief(100, 100, doubt, true);
        lines.into_iter().map(|(_, l)| l).collect()
    };
    let lines = said(&pane, None);
    assert_eq!(lines[0], format!("judged now; {NOT_THE_EVIDENCE}"));
    assert!(lines[1].contains("problem"), "{lines:?}");
    assert!(lines[1].ends_with("in Check's Results"), "{lines:?}");
    assert_eq!(lines.len(), 2, "{lines:?}");
    let doubted = said(&pane, Some(FILES_CHANGED));
    let first = "may be out of date: the result files changed; judging again…";
    assert_eq!(doubted[0], first);
    assert!(
        pane.rows.iter().all(|r| r.word != "fail"),
        "{:?}",
        pane.rows
    );
    let old = Results {
        against: "at v0.9: its requirements".into(),
        ..pane.clone()
    };
    assert!(said(&old, None).contains(&"judged at v0.9: its requirements".to_string()));
    let shown = Shown {
        at: 100,
        results: pane,
        ..Shown::default()
    };
    assert_eq!(Shown::read(&shown.to_json()), Some(shown));

    let (all, by_item) = super::judged(&ws, &named(&["gone.log"]), &Kept::default());
    let pane = by_item.item(&all, None, &id(0x11));
    assert_eq!(said(&pane, None)[1..], ["no such file: gone.log"]);
    assert!(pane.rows.is_empty());
}

/// <tyr-item id="8909c3ad-bfad-473b-a27b-103500514ae3" type="unittest">
/// A server without result files at its start looks up those a browser names later as the command
/// that started it would: in the directory it was started in, in the project or one with an index
/// that leads to it, after the one it was told to run in, and for the project that opened it.
/// <tyr-link type="verifies" target="47ecdaa5-499a-43c2-af3a-85ff444abc71"></tyr-link>
/// </tyr-item>
#[test]
fn a_server_opens_as_its_command_does() {
    let d = tempfile::tempdir().unwrap();
    let above = crate::store::canonical(d.path()).unwrap();
    let dir = above.join("reqs");
    std::fs::create_dir(&dir).unwrap();
    project(&dir, &[(0x11, &[0x01], false)], &[1]);
    let index = "projects: [reqs]\n";
    write(
        &above.join(crate::model::index::INDEX_NAME),
        index,
        LONG_AGO,
    );
    let home = crate::api::Home {
        dir: above.clone(),
        vcs: None,
        id: "demo/home".into(),
        read_only: None,
    };
    for start in [&dir, &dir.join("logs"), &above] {
        std::fs::create_dir_all(start).unwrap();
        for (shell, home) in [(start, None), (&above, Some(&home))] {
            let ws = Workspace::open(start, Access::ReadOnly).unwrap();
            let ws = ws.with_shell_dir(shell.clone()).with_home(home.cloned());
            let model = crate::model::Model::discover(start).unwrap();
            let of = crate::api::AsOpened::of(&model, start, shell, home);
            assert_eq!(of, ws.as_opened(), "{start:?} {shell:?}");
        }
    }
}

/// <tyr-item id="4271d10a-bff6-4846-8855-5ce20134b244" type="unittest">
/// Of an item that read otherwise at the version judged, its text or a field a review is about,
/// what is said stands right after the version: that the verdict is for another text, with the
/// command that shows the change; of another project's item without the command. Nothing of an
/// item of which only the status or a link changed, of one the run does not name, and of one
/// judged by the project as it is now, with version control or without.
/// <tyr-link type="verifies" target="efd732e5-ed21-4543-94f5-3d03e3e86611"></tyr-link>
/// </tyr-item>
#[test]
fn an_item_says_when_its_verdict_is_for_another_text() {
    use crate::vcs::testing::{git, has_git};
    let d = tempfile::tempdir().unwrap();
    let top = crate::store::canonical(d.path()).unwrap();
    let dir = top.join("main");
    for p in ["main", "lib"] {
        std::fs::create_dir(top.join(p)).unwrap();
    }
    let fields = "fields: [{name: key, type: string, unique: true}, {name: status, type: string}, {name: load, type: string}]";
    let files = "files:\n  - {name: markdown, tags: hidden}\n";
    std::fs::write(
        top.join("lib/tyr-model.yaml"),
        format!("id: demo/lib\n{files}items:\n  - {{name: req, {fields}}}\n"),
    )
    .unwrap();
    let model = format!(
        "id: demo/main\nexternals:\n  - {{id: demo/lib, path: ../lib}}\n{files}items:\n  - {{name: req, {fields}}}\n  - {{name: test, {fields}}}\nlinks:\n  - {{name: verifies, from: test, to: [req, 'demo/lib:req'], direction: up}}\n{}",
        concat!(
            "field_types:\n  - {name: verdict, type: enum, values: [passed, failed]}\n",
            "event_sources:\n  - {name: run, default_event: result}\n",
            "events:\n  - name: result\n    label: Results\n    targets: test\n",
            "    fields: [{name: status, type: verdict}]\n",
            "    outcome: {field: status, pass: [passed], fail: [failed], through: verifies}\n",
        )
    );
    let item = |n: u8, ty: &str, attrs: &str, text: &str, links: &[(&str, u8)]| {
        let links: String = (links.iter())
            .map(|(p, to)| format!("<tyr-link type=\"verifies\"{p} target=\"{}\"/>\n", id(*to)))
            .collect();
        format!(
            "<tyr-item id=\"{}\" type=\"{ty}\" {attrs}>\n{text}\n<tyr-field name=\"key\">K-{n}</tyr-field>\n{links}</tyr-item>\n\n",
            id(n)
        )
    };
    let lib = " project=\"demo/lib\"";
    // (the number, its attributes and its text, at the version and now)
    let reqs = |now: bool| {
        let of = |a: &'static str, b: &'static str| if now { b } else { a };
        let mut text = item(1, "req", "", of("100 lux", "900 lux"), &[]);
        text += &item(
            2,
            "req",
            of("status=\"draft\"", "status=\"done\""),
            "Same",
            &[],
        );
        text += &item(3, "req", of("load=\"1\"", "load=\"2\""), "Same too", &[]);
        text += &item(4, "req", "", of("Not tested", "Still not tested"), &[]);
        let more: &[(&str, u8)] = if now { &[("", 1), ("", 2)] } else { &[("", 1)] };
        text += &item(0x11, "test", "", "T", more);
        text += &item(0x12, "test", "", "U", &[("", 2), ("", 3), (lib, 0x21)]);
        text
    };
    let of_lib = |text: &str| item(0x21, "req", "", text, &[]);
    let log = [event(0x11, "passed"), event(0x12, "passed")].concat();
    std::fs::write(dir.join("run.log"), format!("{RUN}{log}")).unwrap();
    std::fs::write(dir.join("tyr-model.yaml"), &model).unwrap();
    std::fs::write(dir.join("r.md"), reqs(true)).unwrap();
    std::fs::write(top.join("lib/r.md"), of_lib("New")).unwrap();
    let says = |head: Option<&str>, project: Option<&str>, n: u8| {
        let args = ResultsArgs {
            head: head.map(str::to_string),
            ..named(&["run.log"])
        };
        let (all, by_item) = super::judged(&opened(&dir), &args, &Kept::default());
        assert_eq!(all.refused, None);
        let pane = by_item.item(&all, project, &id(n));
        let lines = pane.brief(100, 100, None, false);
        let at = lines.iter().position(|(_, l)| l.starts_with("judged at"));
        let next = at.and_then(|k| lines.get(k + 1).cloned());
        assert_eq!(next.clone().map(|(_, l)| l), pane.other_text);
        assert!(next.is_none_or(|(tone, _)| tone == Tone::Warn));
        let shown = Shown {
            at: 100,
            results: Results {
                other_text: pane.other_text.clone(),
                ..Results::default()
            },
            ..Shown::default()
        };
        assert_eq!(Shown::read(&shown.to_json()), Some(shown));
        pane.other_text
    };
    let all = [
        (None, 1),
        (None, 2),
        (None, 3),
        (None, 4),
        (None, 0x11),
        (None, 0x12),
    ];
    for (project, n) in all.into_iter().chain([(Some("demo/lib"), 0x21)]) {
        assert_eq!(says(None, project, n), None, "{n}");
    }
    if !has_git() {
        return;
    }

    std::fs::write(dir.join("tyr-model.yaml"), format!("vcs: git\n{model}")).unwrap();
    std::fs::write(dir.join("r.md"), reqs(false)).unwrap();
    std::fs::write(top.join("lib/r.md"), of_lib("Old")).unwrap();
    git(&top, &["init", "-q"]);
    git(&top, &["add", "-A"]);
    git(&top, &["commit", "-qm", "base"]);
    git(&top, &["tag", "v0.9"]);
    std::fs::write(dir.join("r.md"), reqs(true)).unwrap();
    std::fs::write(top.join("lib/r.md"), of_lib("New")).unwrap();
    for (n, other) in [
        (1, true),
        (2, false),
        (3, true),
        (4, true),
        (0x11, false),
        (0x12, false),
    ] {
        let line = format!(
            "this verdict is for another text of K-{n} than the one shown here: `tyr diff K-{n} --base v0.9` shows what changed"
        );
        assert_eq!(says(Some("v0.9"), None, n), other.then_some(line), "{n}");
        assert_eq!(says(None, None, n), None, "{n}");
    }
    let of_lib = says(Some("v0.9"), Some("demo/lib"), 0x21).unwrap();
    assert_eq!(
        of_lib,
        "this verdict is for another text of demo/lib:K-33 than the one shown here"
    );
}

/// <tyr-item id="5f0c6a3e-9d0f-4b0c-8a61-2c8f0f7b9e14" type="unittest">
/// A run in which no test of a passing requirement was expected stands in both UIs among the
/// notes, in the words of `tyr events`, and at the requirement in the item pane, and at no other.
/// <tyr-link type="verifies" target="30416584-546b-4777-94a3-f03c79d294b1"></tyr-link>
/// </tyr-item>
#[test]
fn a_run_without_a_test_stands_in_the_uis() {
    let ws = Workspace::open(
        &cases::cases_dir().join("events-runs-untested"),
        Access::ReadOnly,
    )
    .unwrap();
    let at = ResultsArgs {
        paths: vec!["*.log".into()],
        head: None,
    };
    let (shown, by_item) = super::judged(&ws, &at, &Kept::default());
    assert!(!shown.failed && shown.open == 0);
    let line = "no test in a: R-1 (T-1 is out of scope there by rule (a)); if it holds for a, it is not verified there by these results";
    assert_eq!(shown.rows.iter().filter(|r| r.text == line).count(), 1);
    for (n, text) in [
        (1, "1 target; no test in a"),
        (2, "1 target"),
        (3, "2 targets"),
    ] {
        let id = format!("aaaaaaaa-0000-4000-8000-00000000000{n}");
        let pane = by_item.item(&shown, None, &id);
        assert_eq!(own(&pane, &id, 1)[0].text, text);
    }
}

/// <tyr-item id="e2b41c0d-7f5a-4b7e-9a53-0a9f5f7c2d68" type="unittest">
/// What stands beside a pass is said by both UIs at the requirement, in the list of what is not
/// open and in the item pane, in the words of `tyr events`; a test without a `verifies` link and
/// without a result says so in its own pane.
/// <tyr-link type="verifies" target="4300d3e3-59ad-4dc7-8ad8-dee6dc1cf063"></tyr-link>
/// </tyr-item>
#[test]
fn what_stands_beside_a_pass_is_in_the_uis() {
    let args = ResultsArgs {
        paths: vec!["run.log".into()],
        head: None,
    };
    let judged = |case: &str| {
        let ws = Workspace::open(&cases::cases_dir().join(case), Access::ReadOnly).unwrap();
        super::judged(&ws, &args, &Kept::default())
    };
    for (case, n, said) in [
        ("events-part-failed", 1, "T-2 fail (verifies_part)"),
        (
            "events-out-of-scope-judged",
            2,
            "out of scope (a), judged by its result",
        ),
    ] {
        let id = format!("aaaaaaaa-0000-4000-8000-00000000000{n}");
        let (shown, by_item) = judged(case);
        let row = shown.rows.iter().find(|r| r.level == 1 && r.id == id);
        assert_eq!(row.unwrap().text, said);
        let pane = by_item.item(&shown, None, &id);
        assert_eq!(own(&pane, &id, 1)[0].text, format!("1 target; {said}"));
    }
    let (shown, by_item) = judged("events-part-failed");
    let t4 = "aaaaaaaa-0000-4000-8000-000000000014";
    let pane = by_item.item(&shown, None, t4);
    assert_eq!(
        (pane.rows[0].word.as_str(), pane.rows[0].text.as_str()),
        ("none", "no verifies link")
    );
}
