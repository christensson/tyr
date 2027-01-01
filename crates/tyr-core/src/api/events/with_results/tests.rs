//! What texts say of a run's fields, and what runs are called.

use super::super::results::{Kept, ResultsArgs, Shown, judged};
use super::super::words::section_counts;
use super::super::{EventsArgs, EventsResult, run};
use crate::api::{Access, Workspace};

/// The model of these tests, its sources' fields `fields`.
fn model(fields: &str) -> String {
    format!(
        concat!(
            "files:\n  - {{name: markdown, tags: hidden}}\n",
            "field_types:\n  - {{name: verdict, type: enum, values: [passed, failed]}}\n",
            "  - {{name: who, type: enum, values: [maria, jonas]}}\n",
            "items:\n  - name: test\n",
            "event_sources:\n  - name: run\n    default_event: result\n    fields:\n{}",
            "events:\n  - name: result\n    targets: test\n",
            "    fields: [{{name: status, type: verdict}}]\n",
            "    outcome: {{field: status, pass: [passed], fail: [failed]}}\n",
        ),
        fields
    )
}

const T1: &str = "bbbbbbbb-0000-4000-8000-000000000001";

/// The files, each its name and the attributes of its sources, with a failure in each.
fn judge(fields: &str, files: &[(&str, &[&str])]) -> EventsResult {
    let d = tempfile::tempdir().unwrap();
    let dir = crate::store::canonical(d.path()).unwrap();
    std::fs::write(dir.join("tyr-model.yaml"), model(fields)).unwrap();
    let item = format!("<tyr-item id=\"{T1}\" type=\"test\">\nT\n</tyr-item>\n");
    std::fs::write(dir.join("t.md"), item).unwrap();
    for (file, sources) in files {
        let path = dir.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let text: String = (sources.iter())
            .map(|s| {
                format!(
                    "<tyr-event-source type=\"run\" {s}/>\n<tyr-event target=\"{T1}\" status=\"failed\"/>\n"
                )
            })
            .collect();
        std::fs::write(path, text).unwrap();
    }
    let ws = Workspace::open(&dir, Access::ReadOnly).unwrap();
    let paths = files.iter().map(|(f, _)| f.to_string()).collect();
    let args = EventsArgs {
        paths,
        ..EventsArgs::default()
    };
    let r = run(&ws, &args).unwrap();
    assert_eq!(r.errors, 0, "{:?}", r.diagnostics);
    r
}

fn names(r: &EventsResult) -> Vec<&str> {
    (r.types[0].sources.iter())
        .map(|s| s.said.name.as_str())
        .collect()
}

/// <tyr-item id="54498e90-59b7-4aa6-b557-aa2db6e6e092" type="unittest">
/// Two runs never have one name: fields with `with_results`, and where these don't a number and a
/// `bool` tell them apart, in words, a value that is cut there whole beside the result; a text or an enum without the key, which may say who tested, does not, and
/// then the file does, the line in one file, and the whole path where two files have one name.
/// A single run has no name.
/// <tyr-link type="verifies" target="5cc9024c-fa22-4a1a-a242-9629c6a7538c"></tyr-link>
/// </tyr-item>
#[test]
fn two_runs_never_have_one_name() {
    let fields = concat!(
        "      - {name: tester, type: who}\n",
        "      - {name: rig, type: string, with_results: true}\n",
        "      - {name: shard, type: int, label: Shard}\n",
        "      - {name: full, type: bool}\n",
    );
    let maria = "tester=\"maria\" rig=\"b\"";
    let jonas = "tester=\"jonas\" rig=\"b\"";
    let r = judge(fields, &[("a.log", &[maria])]);
    assert_eq!(names(&r), [""]);
    let r = judge(fields, &[("a.log", &[maria]), ("b.log", &[jonas])]);
    assert_eq!(names(&r), ["a.log", "b.log"]);
    let r = judge(fields, &[("a.log", &[maria, jonas]), ("b.log", &[maria])]);
    assert_eq!(names(&r), ["a.log, line 1", "a.log, line 3", "b.log"]);
    let r = judge(fields, &[("x/a.log", &[maria]), ("y/a.log", &[jonas])]);
    assert_eq!(names(&r), ["x/a.log", "y/a.log"]);
    let a = "rig=\"b\" shard=\"1\"";
    let b = "rig=\"b\" shard=\"2\" full=\"true\"";
    let c = "rig=\"b\" shard=\"2\"";
    let r = judge(fields, &[("a.log", &[a, b, c])]);
    let want = ["Shard 1", "Shard 2, full true", "Shard 2"];
    assert_eq!(names(&r), want);
    // Equal where they are cut.
    let long = |end: &str| format!("rig=\"{}{end}\"", "r".repeat(50));
    let r = judge(
        fields,
        &[("a.log", &[&long("1")]), ("b.log", &[&long("2")])],
    );
    assert_eq!(names(&r), ["a.log", "b.log"]);
    // The start in the name, so the whole value beside the result.
    let (one, two) = (long("1"), "rig=\"b\"");
    let r = judge(fields, &[("a.log", &[&one, two])]);
    let said = &r.types[0].sources[0].said;
    assert!(said.name.ends_with('…'), "{said:?}");
    assert!(said.rest.ends_with("r1"), "{said:?}");
    assert_eq!(r.types[0].sources[1].said.rest, "rig b");
    // A tester's number, given first in the model, only where nothing else parts the runs.
    let fields = concat!(
        "      - {name: tester, type: int}\n",
        "      - {name: date, type: string, with_results: true}\n",
    );
    let a = "tester=\"4711\" date=\"2026-12-20\"";
    let b = "tester=\"4712\" date=\"2026-12-21\"";
    let r = judge(fields, &[("a.log", &[a, b])]);
    assert_eq!(names(&r), ["2026-12-20", "2026-12-21"]);
}

/// <tyr-item id="27093e26-eaf0-4689-a864-2982990692db" type="unittest">
/// Of a source stand in the list the fields with the key, the commit and those that name it, a
/// day without its field's name, and how many others its tag has, an empty one not among them;
/// what its name says already is not said again beside a result.
/// <tyr-link type="verifies" target="5cc9024c-fa22-4a1a-a242-9629c6a7538c"></tyr-link>
/// </tyr-item>
#[test]
fn the_other_fields_are_counted() {
    let fields = concat!(
        "      - {name: sha, type: string, role: commit}\n",
        "      - {name: tester, type: string}\n",
        "      - {name: tool, type: string}\n",
        "      - {name: date, type: string, with_results: true}\n",
        "      - {name: sheet, type: string, with_results: true}\n",
        "      - {name: shard, type: int}\n",
    );
    let one = "sha=\"1234567\" tester=\"Maria Example\" tool=\"x\" date=\"2026-12-20\" sheet=\"27\" shard=\"1\"";
    let two = "tester=\"Maria Example\" tool=\"\" date=\"2026-12-21T10:00Z\" sheet=\"27\"";
    let said = |r: &EventsResult, k: usize| {
        let s = r.types[0].sources[k].said.clone();
        [
            s.name.clone(),
            s.listed.clone(),
            s.more_words(),
            s.beside,
            s.rest,
        ]
    };
    let r = judge(fields, &[("a.log", &[one])]);
    let day = "2026-12-20, sheet 27";
    let want = [
        "",
        "sha 1234567, 2026-12-20, sheet 27",
        "3 more fields in the file",
        day,
        day,
    ];
    assert_eq!(said(&r, 0), want);
    let r = judge(fields, &[("a.log", &[one, two])]);
    assert_eq!(said(&r, 0)[0], "2026-12-20");
    assert_eq!(said(&r, 0)[4], "sheet 27");
    let want = [
        "2026-12-21T10:00Z",
        "2026-12-21T10:00Z, sheet 27",
        "1 more field in the file",
        "2026-12-21T10:00Z, sheet 27",
        "sheet 27",
    ];
    assert_eq!(said(&r, 1), want);
}

/// <tyr-item id="aacc7b53-a8cc-46fc-bbbc-874725ea9a18" type="unittest">
/// What both UIs get of a run, its rows with all they say, its counts and what it says of one
/// item, holds no tester of the source or of an event, nor calls a run by one; the day, the
/// sheet and the measured value stand in the rows, of the type whose model names them.
/// <tyr-link type="verifies" target="5cc9024c-fa22-4a1a-a242-9629c6a7538c"></tyr-link>
/// </tyr-item>
#[test]
fn no_tester_in_the_rows_of_the_uis() {
    let case = crate::api::cases::cases_dir().join("events-fields-beside");
    let ws = Workspace::open(&case, Access::ReadOnly).unwrap();
    let args = ResultsArgs {
        paths: vec!["run.log".into()],
        head: None,
    };
    let (results, by_item) = judged(&ws, &args, &Kept::default());
    let mut rows: Vec<String> = results.rows.iter().map(|r| r.whole()).collect();
    assert!(
        rows.iter().any(|r| r.contains("run.log, line 1")
            && r.contains("2026-12-20, sheet 27, Measured 20.4 mm")),
        "{rows:#?}"
    );
    for id in [T1, "aaaaaaaa-0000-4000-8000-000000000001"] {
        let of = by_item.item(&results, None, id);
        assert!(!of.rows.is_empty());
        rows.extend(of.rows.iter().map(|r| r.whole()));
    }
    let shown = Shown {
        results,
        ..Shown::default()
    };
    rows.push(shown.to_json().to_string());
    for r in &rows {
        assert!(!r.contains("Example"), "{r}");
        // Of `bench`, whose model names no field.
        assert!(!r.contains("19.9") && !r.contains("2026-12-21"), "{r}");
    }
}

/// <tyr-item id="899961f0-c2c3-430c-87f4-b3b7bed42b65" type="unittest">
/// A pass is counted as outdated once, however many of its links are suspect; a failed target
/// over a suspect link is not, and without one nothing is said.
/// <tyr-link type="verifies" target="6da6b174-017f-439c-ba38-9b5de7eec5a1"></tyr-link>
/// </tyr-item>
#[test]
fn an_outdated_target_counts_once() {
    let case = crate::api::cases::cases_dir().join("events-outdated");
    let d = tempfile::tempdir().unwrap();
    let dir = crate::store::canonical(d.path()).unwrap();
    for f in ["tyr-model.yaml", "r.md", "run.log"] {
        std::fs::copy(case.join(f), dir.join(f)).unwrap();
    }
    let judge = || {
        let ws = Workspace::open(&dir, Access::ReadOnly).unwrap();
        let args = EventsArgs {
            paths: vec!["run.log".into()],
            ..EventsArgs::default()
        };
        run(&ws, &args).unwrap()
    };
    let r = judge();
    let t = &r.types[0];
    let of = |k: &str| t.targets.iter().find(|t| t.item.name() == k).unwrap();
    assert!(!of("T-5").outdated() && of("T-5").outdated_for.is_empty());
    assert_eq!(of("T-2").outdated_for, ["R-1"]);
    let before = t.pass_outdated;
    assert!(section_counts(t).contains(&format!("{before} of them outdated")));
    // A second suspect link of T-2.
    let text = std::fs::read_to_string(dir.join("r.md")).unwrap();
    let link = text
        .lines()
        .find(|l| l.contains("43e1eab04f1d6761"))
        .unwrap();
    let more = link.replace("8000-000000000001", "8000-000000000003");
    assert_ne!(more, link);
    std::fs::write(
        dir.join("r.md"),
        text.replace(link, &format!("{link}\n{more}")),
    )
    .unwrap();
    let r = judge();
    let t = &r.types[0];
    let two = t.targets.iter().find(|t| t.item.name() == "T-2").unwrap();
    assert_eq!(two.outdated_for, ["R-1", "R-3"]);
    assert_eq!(t.pass_outdated, before);
    assert!(!section_counts(t).contains("0 outdated"));
}
