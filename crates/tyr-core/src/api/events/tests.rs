//! The tests of `tyr events`: outcomes, file types, other commits and runs.

use super::*;
use crate::api::Access;

const MODEL: &str = concat!(
    "files:\n  - {name: markdown, tags: hidden}\n",
    "items:\n  - name: test\n  - name: req\n",
    "links:\n  - {name: verifies, from: test, to: req}\n",
    "field_types:\n  - {name: verdict, type: enum, values: [passed, failed, skipped]}\n",
    "event_sources:\n  - name: run\n    default_event: result\n",
    "    fields: [{name: commit, type: string, role: commit}]\n",
    "events:\n  - name: result\n    label: Results\n    targets: test\n",
    "    fields: [{name: status, type: verdict}]\n",
    "    outcome: {field: status, pass: [passed], fail: [failed], through: verifies}\n",
);

/// The id of item `n`.
pub(super) fn id(n: u8) -> String {
    format!("{n:08x}-0000-4000-8000-000000000000")
}

/// A project of tests and requirements: `tests` are (number, the requirements it
/// verifies, obsolete), `reqs` the requirements' numbers.
pub(super) fn project(dir: &Path, tests: &[(u8, &[u8], bool)], reqs: &[u8]) {
    std::fs::write(dir.join("tyr-model.yaml"), MODEL).unwrap();
    let mut text = String::new();
    for r in reqs {
        text += &format!(
            "<tyr-item id=\"{}\" type=\"req\">\nR{r}\n</tyr-item>\n\n",
            id(*r)
        );
    }
    for (t, to, obsolete) in tests {
        let links: String = (to.iter())
            .map(|r| format!("<tyr-link type=\"verifies\" target=\"{}\"/>\n", id(*r)))
            .collect();
        let o = if *obsolete { " obsolete=\"true\"" } else { "" };
        text += &format!(
            "<tyr-item id=\"{}\" type=\"test\"{o}>\nT{t}\n{links}</tyr-item>\n\n",
            id(*t)
        );
    }
    std::fs::write(dir.join("r.md"), text).unwrap();
}

pub(super) fn event(t: u8, status: &str) -> String {
    format!("<tyr-event target=\"{}\" status=\"{status}\"/>\n", id(t))
}

fn run_on(dir: &Path, args: EventsArgs) -> EventsResult {
    let ws = Workspace::open(dir, Access::ReadOnly).unwrap();
    run(&ws, &args).unwrap()
}

/// <tyr-item id="4d8e2f6a-1c3b-4a5e-9f7d-2b6c8e1a3d59" type="unittest">
/// A target fails when one event fails among passes, passes when one passes beside one
/// not concluded, and is not concluded with only other values or with its pass in a
/// source never closed; through `verifies`, a requirement fails when a test failed,
/// passes only when every test passed, is partly passed when another test has no
/// event, not concluded, none, or has no link, and an obsolete test that failed
/// judges nothing; worst first, with counts; `--strict` fails unless all pass;
/// `summary` keeps the counts and the verdict and lists only what does not pass.
/// <tyr-link type="verifies" target="250ec4d5-bfdc-42d1-98c5-79ba93164237"></tyr-link>
/// <tyr-link type="verifies" target="a96df003-4b06-4a93-8c92-0d5d607a7f2d"></tyr-link>
/// <tyr-link type="verifies" target="27cbc78d-7c38-43b9-a4b2-535445d01cd7"></tyr-link>
/// <tyr-link type="verifies" target="c44b2a0b-1b50-41bf-84ab-7183ffd6b9b5"></tyr-link>
/// </tyr-item>
#[test]
fn outcomes_and_statuses() {
    let d = tempfile::tempdir().unwrap();
    let dir = crate::store::canonical(d.path()).unwrap();
    project(
        &dir,
        &[
            (0x11, &[0x01], false),
            (0x12, &[0x02, 0x03], false),
            (0x13, &[0x04], false),
            (0x14, &[0x03, 0x05], false),
            (0x15, &[0x02], true),
            (0x16, &[0x07], false),
        ],
        &[0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07],
    );
    let log = [
        "<tyr-event-source type=\"run\"/>\n".to_string(),
        event(0x11, "passed"),
        event(0x11, "failed"),
        event(0x11, "passed"),
        event(0x12, "skipped"),
        event(0x12, "passed"),
        event(0x13, "skipped"),
        event(0x15, "failed"),
        "<tyr-event-source type=\"run\">\n".to_string(),
        event(0x16, "passed"),
    ]
    .concat();
    std::fs::write(dir.join("run.log"), log).unwrap();
    let r = run_on(
        &dir,
        EventsArgs {
            paths: vec!["run.log".into()],
            ..Default::default()
        },
    );
    let t = &r.types[0];
    assert_eq!((t.label.as_str(), t.events), ("Results", 8));
    let targets: Vec<(String, Option<Verdict>)> = (t.targets.iter())
        .map(|x| (x.item.title.clone(), x.outcome))
        .collect();
    let v = |s: &str, o: Verdict| (s.to_string(), Some(o));
    assert_eq!(
        targets,
        [
            v("T17", Verdict::Fail),
            v("T21", Verdict::Fail),
            v("T19", Verdict::NotConcluded),
            v("T22", Verdict::NotConcluded),
            v("T18", Verdict::Pass),
        ]
    );
    let through = &t.through[0];
    let statuses: Vec<(String, Status)> = (through.items.iter())
        .map(|x| (x.item.title.clone(), x.status))
        .collect();
    let s = |n: &str, st: Status| (n.to_string(), st);
    assert_eq!(
        statuses,
        [
            s("R1", Status::Fail),
            s("R4", Status::NotConcluded),
            s("R7", Status::NotConcluded),
            s("R3", Status::Partly),
            s("R5", Status::None),
            s("R6", Status::NoLink),
            s("R2", Status::Pass),
        ]
    );
    assert_eq!(through.counts[&Status::NotConcluded], 2);
    let codes: Vec<Code> = r.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(
        codes,
        [Code::EventTargetObsolete, Code::EventSourceUnclosed]
    );
    assert!(!r.ok, "an unclosed source is an error");
    // With `summary`: the same counts and verdict, only what does not pass listed.
    let summed = run_on(
        &dir,
        EventsArgs {
            paths: vec!["run.log".into()],
            summary: true,
            ..Default::default()
        },
    );
    let s = &summed.types[0];
    assert_eq!((s.targets.len(), s.left_out, s.target_count()), (4, 1, 5));
    let x = &s.through[0];
    assert_eq!((x.items.len(), x.left_out, x.item_count()), (6, 1, 7));
    assert!(x.items.iter().all(|i| i.status != Status::Pass));
    assert_eq!((&s.counts, &x.counts), (&t.counts, &through.counts));
    assert_eq!(summed.ok, r.ok);
    // Only the passes: ok, and with --strict not, since a status is not pass.
    std::fs::write(
        dir.join("pass.log"),
        [
            "<tyr-event-source type=\"run\"/>\n".to_string(),
            event(0x12, "passed"),
        ]
        .concat(),
    )
    .unwrap();
    let args = |strict: bool| EventsArgs {
        paths: vec!["pass.log".into()],
        strict,
        ..Default::default()
    };
    assert!(run_on(&dir, args(false)).ok);
    assert!(!run_on(&dir, args(true)).ok);
}

/// <tyr-item id="7b3f9d2c-5e1a-4c8b-a6d4-0f2e9c7b1a38" type="unittest">
/// The files are named by path or glob from the current directory, each once, with
/// its SHA-256; a glob matching nothing, a missing file and a directory are refused,
/// as are no paths, an unknown `--type` and a model without event types; `--type`
/// leaves out other types' events with their problems.
/// <tyr-link type="verifies" target="27cbc78d-7c38-43b9-a4b2-535445d01cd7"></tyr-link>
/// </tyr-item>
#[test]
fn files_and_types() {
    let d = tempfile::tempdir().unwrap();
    let dir = crate::store::canonical(d.path()).unwrap();
    project(&dir, &[(0x11, &[0x01], false)], &[0x01]);
    std::fs::create_dir(dir.join("logs")).unwrap();
    let one = [
        "<tyr-event-source type=\"run\"/>\n".to_string(),
        event(0x11, "passed"),
    ]
    .concat();
    std::fs::write(dir.join("logs/a.log"), &one).unwrap();
    std::fs::write(dir.join("logs/b.log"), "no events\n").unwrap();
    std::fs::write(
        dir.join("logs/c.txt"),
        "<tyr-event-source type=\"run\"/>\n<tyr-event type=\"other\"/>\n",
    )
    .unwrap();
    let ws = Workspace::open(&dir, Access::ReadOnly).unwrap();
    let paths = |p: &[&str]| EventsArgs {
        paths: p.iter().map(|s| s.to_string()).collect(),
        ..Default::default()
    };
    let r = run(&ws, &paths(&["logs/*.log", "logs/a.log"])).unwrap();
    let files: Vec<&str> = r.files.iter().map(|f| f.file.as_str()).collect();
    assert_eq!(files, ["logs/a.log", "logs/b.log"]);
    assert_eq!(r.files[0].sha256, crate::model::sha256_hex(one.as_bytes()));
    let err = |a: EventsArgs| run(&ws, &a).unwrap_err().to_string();
    assert!(err(paths(&["logs/*.xml"])).contains("no file matches 'logs/*.xml'"));
    assert!(err(paths(&["nope.log"])).contains("no such file: nope.log"));
    assert!(err(paths(&["logs"])).contains("logs is a directory"));
    assert!(err(paths(&[])).contains("give the run's files"));
    let mut typed = paths(&["logs/a.log"]);
    typed.types = vec!["nope".into()];
    assert!(err(typed).contains("unknown event type 'nope'"));
    let all = run(&ws, &paths(&["logs/c.txt"])).unwrap();
    assert_eq!(all.diagnostics.len(), 1, "{:?}", all.diagnostics);
    let mut only = paths(&["logs/c.txt"]);
    only.types = vec!["result".into()];
    // An event of an unknown type may be one of those asked for, misspelt: kept.
    assert_eq!(run(&ws, &only).unwrap().diagnostics.len(), 1);
    std::fs::write(dir.join("tyr-model.yaml"), "items:\n  - name: test\n").unwrap();
    let ws = Workspace::open(&dir, Access::ReadOnly).unwrap();
    assert!(
        run(&ws, &paths(&["logs/a.log"]))
            .unwrap_err()
            .to_string()
            .contains("the model defines no event types")
    );
}

/// <tyr-item id="b3eee8e6-e791-49fa-90ab-1321d822ac22" type="unittest">
/// A glob finds the files of a run in a project whose folder has a pattern character in its
/// name, by a relative glob from the root and from below it, by an absolute one, and in the look a
/// UI takes; the files are named as in any other folder, in a report's options too. A folder
/// beside it that the name would match as a pattern gives none, and a glob that matches nothing
/// says so.
/// <tyr-link type="verifies" target="27cbc78d-7c38-43b9-a4b2-535445d01cd7"></tyr-link>
/// </tyr-item>
#[test]
fn a_project_folder_named_like_a_pattern() {
    let d = tempfile::tempdir().unwrap();
    let top = crate::store::canonical(d.path()).unwrap();
    let mut names = vec!["plain", "a[b]c", "a{b}c", "[!a]"];
    if cfg!(unix) {
        names.extend([r"a\b", "a*c", "a?c"]);
    }
    for name in ["abc", "axc", "b"].iter().chain(&names) {
        let dir = top.join(name);
        std::fs::create_dir_all(dir.join("logs")).unwrap();
        project(&dir, &[(0x11, &[0x01], false)], &[0x01]);
        let log = "<tyr-event-source type=\"run\"/>\n".to_string() + &event(0x11, "passed");
        std::fs::write(dir.join("logs").join("a.log"), &log).unwrap();
        std::fs::write(dir.join("logs").join("b.txt"), &log).unwrap();
    }
    for name in names {
        let dir = top.join(name);
        let whole = |file: &str| dir.join("logs").join(file).to_string_lossy().into_owned();
        for (from, raw) in [
            (dir.clone(), "logs/*.log".to_string()),
            (dir.clone(), "*/a.*".to_string()),
            (dir.join("logs"), "../logs/[a].log".to_string()),
            (dir.clone(), whole("*.log")),
            (dir.join("logs"), whole("*.log")),
            (dir.clone(), whole("a.log")),
        ] {
            let ws = Workspace::open(&from, Access::ReadOnly).unwrap();
            let args = |raw: &str| EventsArgs {
                paths: vec![raw.to_string()],
                ..Default::default()
            };
            let r = run(&ws, &args(&raw)).unwrap();
            let files: Vec<&str> = r.files.iter().map(|f| f.file.as_str()).collect();
            assert_eq!(files, ["logs/a.log"], "{raw} in {name}");
            let shown = results::ResultsArgs {
                paths: vec![raw.clone()],
                head: None,
            };
            let shown = results::results(&ws, &shown, &Default::default());
            let file = dir.join("logs").join("a.log");
            let found = shown.path("logs/a.log").map(crate::store::canonical);
            assert_eq!(found.unwrap().unwrap(), file, "{raw} in {name}");
            let report = crate::api::report::ReportArgs {
                events: vec![raw.clone()],
                ..Default::default()
            };
            let options = crate::api::report::report(&ws, &report).unwrap().options;
            assert!(options[0].starts_with("--events"), "{options:?}");
            assert!(!options[0].contains(name), "{options:?}");
            for none in ["logs/*.xml".to_string(), whole("*.xml")] {
                let none = match from == dir {
                    true => none,
                    false => none.replace("logs/*", "*"),
                };
                let e = run(&ws, &args(&none)).unwrap_err().to_string();
                assert!(e.contains("no file matches '"), "{none} in {name}: {e}");
            }
        }
    }
}

/// <tyr-item id="2e6a4c8f-9d1b-4f3e-b7a5-6c0d8e2f4b17" type="unittest">
/// With `vcs: git`, a source whose `role: commit` field names another commit than the
/// project's last one is an `events-other-commit` warning, at least seven characters
/// of the commit naming it; without version control the commit is only shown. (A
/// case cannot hold a repository: this test pins the code.)
/// <tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"></tyr-link>
/// </tyr-item>
#[test]
fn other_commit() {
    use crate::vcs::testing::{git, has_git};
    if !has_git() {
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let dir = crate::store::canonical(d.path()).unwrap();
    project(&dir, &[(0x11, &[0x01], false)], &[0x01]);
    let log = |commit: &str| {
        [
            format!("<tyr-event-source type=\"run\" commit=\"{commit}\"/>\n"),
            event(0x11, "passed"),
        ]
        .concat()
    };
    std::fs::write(dir.join("run.log"), log("0000000")).unwrap();
    let args = || EventsArgs {
        paths: vec!["run.log".into()],
        ..Default::default()
    };
    assert!(run_on(&dir, args()).diagnostics.is_empty(), "no vcs");
    let model = format!("vcs: git\n{MODEL}");
    std::fs::write(dir.join("tyr-model.yaml"), model).unwrap();
    git(&dir, &["init", "-q"]);
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-qm", "base"]);
    let head = git(&dir, &["rev-parse", "HEAD"]).trim().to_string();
    let r = run_on(&dir, args());
    let codes: Vec<(Code, Severity)> = r.diagnostics.iter().map(|d| (d.code, d.severity)).collect();
    assert_eq!(codes, [(Code::EventsOtherCommit, Severity::Warning)]);
    assert!(r.ok && r.types[0].targets[0].outcome == Some(Verdict::Pass));
    for same in [&head[..7], &head[..], &head.to_uppercase()[..12]] {
        std::fs::write(dir.join("run.log"), log(same)).unwrap();
        assert!(run_on(&dir, args()).diagnostics.is_empty(), "{same}");
    }
    std::fs::write(dir.join("run.log"), log(&head[..6])).unwrap();
    assert_eq!(
        run_on(&dir, args()).diagnostics.len(),
        1,
        "too short to name it"
    );
}

/// <tyr-item id="c7bea6e0-4f47-477e-95e2-c99a4b01be50" type="unittest">
/// A file that starts with `<` is read as XML whatever its name, so an event
/// commented out in a `.trx` never counts; `--strict` passes an event type without an
/// outcome that has events (it shows no outcome to fail), and fails it without them;
/// with `summary` its targets are only counted.
/// <tyr-link type="verifies" target="1fcbed7c-968e-4e8d-92be-cb7409a2aa8d"></tyr-link>
/// <tyr-link type="verifies" target="27cbc78d-7c38-43b9-a4b2-535445d01cd7"></tyr-link>
/// <tyr-link type="verifies" target="c44b2a0b-1b50-41bf-84ab-7183ffd6b9b5"></tyr-link>
/// </tyr-item>
#[test]
fn xml_by_content_and_strict_without_outcome() {
    let d = tempfile::tempdir().unwrap();
    let dir = crate::store::canonical(d.path()).unwrap();
    project(
        &dir,
        &[(0x11, &[0x01], false), (0x12, &[0x01], false)],
        &[0x01],
    );
    let model = MODEL.to_string() + "  - name: finding\n    sources: [run]\n    targets: [req]\n";
    std::fs::write(dir.join("tyr-model.yaml"), model).unwrap();
    let trx = [
        "\u{feff}<?xml version=\"1.0\"?>\n<TestRun>\n".to_string(),
        "<tyr-event-source type=\"run\">\n".into(),
        event(0x11, "passed"),
        format!("<!-- {} -->\n", event(0x12, "passed").trim()),
        "</tyr-event-source>\n</TestRun>\n".into(),
    ]
    .concat();
    std::fs::write(dir.join("run.trx"), trx).unwrap();
    let args = |paths: &[&str], types: &[&str], strict: bool| EventsArgs {
        paths: paths.iter().map(|p| p.to_string()).collect(),
        types: types.iter().map(|t| t.to_string()).collect(),
        strict,
        summary: false,
        ..Default::default()
    };
    let r = run_on(&dir, args(&["run.trx"], &[], false));
    let t = &r.types[0];
    assert_eq!(
        (t.events, t.targets.len()),
        (1, 1),
        "the comment's event is skipped"
    );
    let rows = &t.through[0].items;
    assert_eq!(rows[0].status, Status::Partly);
    let log = [
        "<tyr-event-source type=\"run\"/>\n".to_string(),
        format!("<tyr-event type=\"finding\" target=\"{}\"/>\n", id(0x01)),
    ]
    .concat();
    std::fs::write(dir.join("find.log"), log).unwrap();
    assert!(run_on(&dir, args(&["find.log"], &["finding"], true)).ok);
    // `summary` lists no target of a type without an outcome: they only count.
    let summed = run_on(
        &dir,
        EventsArgs {
            summary: true,
            ..args(&["find.log"], &["finding"], true)
        },
    );
    let t = &summed.types[0];
    assert_eq!((t.targets.len(), t.left_out), (0, 1));
    assert!(summed.ok && t.all_pass());
    assert!(
        !run_on(&dir, args(&["run.trx"], &["finding"], true)).ok,
        "no events"
    );
}

/// <tyr-item id="c00d805a-3810-47eb-989d-2a9e4aa3cacb" type="unittest">
/// Each source tells how many events it holds and on how many targets, so that a run cut
/// short shows beside the others; a type with an outcome counts the targets without an
/// event, obsolete ones aside, and names those of them that link to nothing, which no
/// status shows; without any there is no count; `all_pass` says in JSON what `ok` does
/// not without `strict`.
/// <tyr-link type="verifies" target="27cbc78d-7c38-43b9-a4b2-535445d01cd7"></tyr-link>
/// </tyr-item>
#[test]
fn what_each_run_said() {
    let d = tempfile::tempdir().unwrap();
    let dir = crate::store::canonical(d.path()).unwrap();
    project(
        &dir,
        &[
            (0x11, &[0x01], false),
            (0x12, &[0x02], false),
            (0x13, &[], false),
            (0x14, &[], true),
            (0x15, &[0x02], false),
        ],
        &[0x01, 0x02],
    );
    let source = "<tyr-event-source type=\"run\"/>\n".to_string();
    let log = [
        source.clone(),
        event(0x11, "passed"),
        event(0x11, "passed"),
        event(0x12, "passed"),
        source,
        event(0x11, "passed"),
    ]
    .concat();
    std::fs::write(dir.join("run.log"), &log).unwrap();
    let args = || EventsArgs {
        paths: vec!["run.log".into()],
        ..Default::default()
    };
    let r = run_on(&dir, args());
    let t = &r.types[0];
    let held: Vec<(usize, usize)> = t.sources.iter().map(|s| (s.events, s.targets)).collect();
    assert_eq!(held, [(3, 2), (1, 1)]);
    let without = t.without_result.as_ref().unwrap();
    let names: Vec<&str> = (without.unlinked.iter())
        .map(|i| i.title.as_str())
        .collect();
    assert_eq!((without.count, names), (2, vec!["T19"]));
    let v = serde_json::to_value(&r).unwrap();
    assert_eq!((&v["ok"], &v["all_pass"]), (&true.into(), &false.into()));
    let all = [log, event(0x13, "passed"), event(0x15, "passed")].concat();
    std::fs::write(dir.join("run.log"), all).unwrap();
    let r = run_on(&dir, args());
    assert!(r.types[0].without_result.is_none() && r.all_pass);
}
