//! The tests of definitions taken from other projects' models (ADR 0048).

use std::path::Path;

use super::sources::two_checkouts;
use super::*;
use crate::model::Model;

mod events;
mod links;
mod shown;
mod types;

fn project(dir: &Path, text: &str) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("tyr-model.yaml"), text).unwrap();
}

fn load(dir: &Path) -> crate::Result<Model> {
    Model::load(&dir.join("tyr-model.yaml"))
}

/// The platform of the tests: field types, an event source using one, an event type with
/// a rule, naming its own item types and links.
const PLATFORM: &str = "id: tyr/p
externals:
  - {id: tyr/a, path: ../a}
field_types:
  - {name: verdict, type: enum, values: [passed, failed]}
  - {name: feature, type: enum, values: [rain, heat]}
items:
  - name: req
  - name: test
links:
  - {name: verifies, from: test, to: req}
event_sources:
  - name: run
    default_event: testrun
    fields:
      - {name: features, type: feature, multiple: true}
events:
  - name: testrun
    sources: [run]
    targets: [test, tyr/a:check]
    fields:
      - {name: status, type: verdict, required: true}
    outcome: {field: status, pass: [passed], fail: [failed], through: [verifies]}
    out_of_scope:
      - {items: 'type == \"req\"', sources: '!(\"rain\" in features)', reason: No rain here.}
";

/// <tyr-item id="5b0e9f4a-6c1d-4e8b-9a37-2f6d1c8e4b05" type="unittest">
/// A model takes field types and event sources as they are under an external's `uses:`
/// and an event type with `from:`, adding a rule to the source's; the field types they use
/// come with them, the item types and links the event names become the source's, the
/// opened project's own plain, the added rule comes first, and `taken` says how each came.
/// <tyr-link type="verifies" target="aa2b1098-5df3-4228-b41f-551d53f8c603"></tyr-link>
/// </tyr-item>
#[test]
fn uses_and_from_take_definitions() {
    let d = tempfile::tempdir().unwrap();
    project(&d.path().join("p"), PLATFORM);
    let a = d.path().join("a");
    project(
        &a,
        "id: tyr/a
externals:
  - id: tyr/p
    path: ../p
    uses: {field_types: [verdict], event_sources: [run]}
items:
  - name: check
events:
  - name: testrun
    from: tyr/p
    out_of_scope:
      - {items: 'type == \"check\"', reason: Not ours.}
",
    );
    let m = load(&a).unwrap();
    let ev = m.event_type("testrun").unwrap();
    assert_eq!(ev.targets, ["tyr/p:test", "check"]);
    assert_eq!(ev.outcome.as_ref().unwrap().through, ["tyr/p:verifies"]);
    assert_eq!(ev.out_of_scope.len(), 2);
    assert_eq!(ev.out_of_scope[0].reason, "Not ours.");
    let src = m.event_source("run").unwrap();
    assert!(
        matches!(&src.field("features").unwrap().kind, crate::model::FieldKind::Enum(v) if v == &["rain", "heat"])
    );
    let took: Vec<(Kind, &str, &str, &How)> = (m.taken.iter())
        .map(|t| (t.kind, t.name.as_str(), t.home.as_str(), &t.how))
        .collect();
    assert_eq!(
        took,
        [
            (
                Kind::FieldType,
                "feature",
                "tyr/p",
                &How::With("event source 'run'".into())
            ),
            (Kind::FieldType, "verdict", "tyr/p", &How::Uses),
            (Kind::EventSource, "run", "tyr/p", &How::Uses),
            (Kind::Event, "testrun", "tyr/p", &How::From),
        ]
    );
    assert!(m.taken.iter().all(|t| t.from == "tyr/p"));
}

/// <tyr-item id="0c7a3e61-4f2b-4d95-8e1a-6b9c3d7f2a48" type="unittest">
/// Every problem with what a model takes is refused in one message: a project not among
/// its externals, a definition the source lacks (with those it has), a name defined here
/// and taken, one named in both `uses:` and `from:`, keys a `from:` entry may not give,
/// and a link type none of whose rules starts at an item type of this model.
/// <tyr-link type="verifies" target="aa2b1098-5df3-4228-b41f-551d53f8c603"></tyr-link>
/// </tyr-item>
#[test]
fn what_cannot_be_taken_is_refused() {
    let d = tempfile::tempdir().unwrap();
    project(&d.path().join("p"), PLATFORM);
    let a = d.path().join("a");
    project(
        &a,
        "id: tyr/a
externals:
  - id: tyr/p
    path: ../p
    uses: {field_types: [verdict, verdikt], events: [testrun], links: [verifies]}
field_types:
  - {name: verdict, type: enum, values: [x]}
  - {name: feature, from: tyr/p, values: [x]}
  - {name: grade, from: tyr/q}
events:
  - {name: testrun, from: tyr/p}
",
    );
    let e = load(&a).unwrap_err().message;
    for want in [
        "link type 'verifies' taken from tyr/p: its rules start at test, which this model does not take; take one too (`uses: {items: [test]}` under externals 'tyr/p')",
        "field_types 'feature': taken from tyr/p: give only name and from",
        "events 'testrun': taken with `from: tyr/p` and under externals 'tyr/p': uses; keep one of them",
        "field_types 'grade': from: 'tyr/q' is not among externals",
        "tyr/p has no field type 'verdikt' (it has: feature, verdict)",
        "field_types 'verdict' is defined here and taken from tyr/p; remove one of them",
    ] {
        assert!(e.contains(want), "{want}\n{e}");
    }
}

/// <tyr-item id="9e4d2b17-3a6f-4c80-b5e9-1d7a8c2f6e30" type="unittest">
/// A root project with two projects that list it as an external and take its types, and
/// that it lists in turn, reads in each of the three; a definition the source takes from a
/// third project is followed there; one whose way leads back to itself is refused, naming
/// each project on the way.
/// <tyr-link type="verifies" target="d18bf9cf-3314-4778-bde1-c2cf9b3e1a5b"></tyr-link>
/// </tyr-item>
#[test]
fn projects_that_take_from_each_other() {
    let d = tempfile::tempdir().unwrap();
    let (p, a, b, q) = (
        d.path().join("p"),
        d.path().join("a"),
        d.path().join("b"),
        d.path().join("q"),
    );
    project(
        &p,
        "id: tyr/p
externals:
  - {id: tyr/a, path: ../a}
  - {id: tyr/b, path: ../b}
  - {id: tyr/q, path: ../q, uses: {field_types: [grade]}}
field_types:
  - {name: verdict, type: enum, values: [passed, failed]}
items:
  - name: req
",
    );
    project(
        &q,
        "id: tyr/q\nfield_types:\n  - {name: grade, type: enum, values: [a, b]}\n",
    );
    for (dir, id) in [(&a, "tyr/a"), (&b, "tyr/b")] {
        project(
            dir,
            &format!(
                "id: {id}
externals:
  - {{id: tyr/p, path: ../p, uses: {{field_types: [verdict, grade]}}}}
items:
  - name: r
    fields:
      - {{name: v, type: verdict}}
      - {{name: g, type: grade}}
"
            ),
        );
    }
    for dir in [&p, &a, &b] {
        load(dir).unwrap();
    }
    let m = load(&a).unwrap();
    let grade = m.taken.iter().find(|t| t.name == "grade").unwrap();
    assert_eq!(
        (grade.from.as_str(), grade.home.as_str()),
        ("tyr/p", "tyr/q")
    );

    // A circle: a takes verdict from p, which takes it from a.
    project(
        &p,
        "id: tyr/p
externals:
  - {id: tyr/a, path: ../a, uses: {field_types: [verdict]}}
",
    );
    project(
        &a,
        "id: tyr/a
externals:
  - {id: tyr/p, path: ../p, uses: {field_types: [verdict]}}
",
    );
    let e = load(&a).unwrap_err().message;
    assert!(
        e.contains("field type 'verdict' leads back to itself: tyr/a takes it from tyr/p, which takes it from tyr/a; define it in one of them"),
        "{e}"
    );
}

/// <tyr-item id="4a8f1c3e-7d2b-4e65-9c0a-3b5e8d1f7a29" type="unittest">
/// A project the model takes definitions from that cannot be found is an error naming the
/// project first, then the command that says where it is and where tyr looked, one that is looked at
/// before what is wrong now: `--local` in the directory of the project whose model gives a
/// path, with `--force` over a wrong entry there; one that holds another
/// project is named too, and a file of places or a model that does not parse is to be
/// repaired; an external the model takes nothing from is no error.
/// <tyr-link type="verifies" target="86a46f4a-aeaf-48f8-ac70-07b9ceb656c9"></tyr-link>
/// </tyr-item>
#[test]
fn a_source_that_cannot_be_found() {
    let d = tempfile::tempdir().unwrap();
    let a = d.path().join("a");
    project(
        &a,
        "id: tyr/a\nexternals:\n  - {id: tyr/p, uses: {field_types: [verdict]}}\n",
    );
    let e = load(&a).unwrap_err().message;
    let lines: Vec<&str> = e.lines().collect();
    assert_eq!(
        lines[..2],
        [
            "this project needs the project tyr/p, which tyr can't find on this machine",
            "Get a copy of it, then say where it is: `tyr projects add tyr/p PATH`",
        ],
        "{e}"
    );
    assert_eq!(
        lines[2],
        format!(
            "For one run: `--project-path tyr/p=PATH`. Needed because {} takes definitions from \
             it: field types verdict",
            a.join("tyr-model.yaml").display()
        ),
        "{e}"
    );
    assert!(
        lines[3].starts_with("Looked for it: not given for this run")
            && lines[3].contains("the model gives no `path:`"),
        "{e}"
    );
    assert_eq!(lines.len(), 4, "{e}");
    assert_eq!(super::sources::without_hint(&e), lines[0]);

    project(&d.path().join("p"), "id: tyr/other\n");
    project(
        &a,
        "id: tyr/a\nexternals:\n  - {id: tyr/p, path: ../p, uses: {field_types: [verdict]}}\n",
    );
    let e = load(&a).unwrap_err();
    assert_eq!(e.kind, crate::ErrorKind::Unavailable);
    assert_eq!(e.missing[0].id, "tyr/p");
    let e = e.message;
    // A place that is there but wrong: the first line says what is wrong with it.
    let first = e.lines().next().unwrap();
    assert!(
        first.starts_with("this project needs the project tyr/p, which tyr can't read: ")
            && first.ends_with("holds project 'tyr/other', not 'tyr/p'"),
        "{e}"
    );
    // The model's own `path:` comes before the user's file, so only a file of the project helps.
    let hint = |e: &str, dir: &Path, command: &'static str| {
        let there = crate::api::projects::in_own_directory(dir, &command.into()).or_why();
        let line = e.lines().nth(1).unwrap();
        assert_eq!(line, format!("Say where a copy of it is: `{there}`"), "{e}");
    };
    hint(&e, &a, "projects add --local tyr/p PATH");
    assert_eq!(super::sources::without_hint(&e), first);
    // A path the source's model gives: looked for before it from the source's directory.
    project(
        &d.path().join("p"),
        "id: tyr/p\nexternals:\n  - {id: tyr/q, path: ../q, uses: {field_types: [verdict]}}\n",
    );
    let e = load(&a).unwrap_err().message;
    hint(&e, &d.path().join("p"), "projects add --local tyr/q PATH");
    // A wrong entry in a file of the project is replaced.
    let entry = "projects:\n  tyr/p: ../gone\n";
    std::fs::write(a.join("tyr-projects.yml"), entry).unwrap();
    let e = load(&a).unwrap_err().message;
    hint(&e, &a, "projects add --local --force tyr/p PATH");
    // A file of places that cannot be read is what to repair: no command gets past it.
    std::fs::write(a.join("tyr-projects.yml"), "projects: [\n").unwrap();
    let e = load(&a).unwrap_err();
    assert_eq!(e.kind, crate::ErrorKind::Unavailable);
    assert!(
        e.message.contains("which tyr can't read: invalid ")
            && e.message.contains("\nRepair that file\n")
            && !e.message.contains("projects add"),
        "{e}"
    );
    std::fs::remove_file(a.join("tyr-projects.yml")).unwrap();
    // One that is there, with a model that does not parse, is where it should be.
    project(&d.path().join("p"), "id: tyr/p\nitems: [\n");
    let e = load(&a).unwrap_err().message;
    assert!(
        e.contains(" is not valid: ")
            && e.contains("\nRepair that model, or get a copy of the project that is right\n")
            && !e.contains("projects add"),
        "{e}"
    );

    project(
        &a,
        "id: tyr/a\nexternals:\n  - {id: tyr/p}\nitems:\n  - name: r\n",
    );
    load(&a).unwrap();

    // Two checkouts, where Windows has no command for the folder of the first.
    let decl = crate::model::ExternalDecl {
        id: "tyr/p".into(),
        path: None,
        url: None,
        version: None,
        readonly: false,
    };
    for (first, windows) in [("/x/p", false), ("/x/p", true), ("/x/“a && b”", true)] {
        let (first, by) = (Path::new(first), ("tyr/a", Path::new("/x/a")));
        let found = || two_checkouts(&decl, first, by, Path::new("/y/p"), None);
        let e = match windows {
            true => crate::shell::as_on_windows(found),
            false => found(),
        };
        assert!(super::needs_location(&e), "{e}");
        assert!(
            super::sources::without_hint(&e.message).ends_with("must be the same one."),
            "{e}"
        );
    }
}

/// <tyr-item id="3e7b1d95-8c4a-4f26-a0d3-6b2e9f5c1a84" type="unittest">
/// What a definition taken in turn names must be in the model: a taken event type whose
/// item types and links are of a project the model does not list, or whose event source it
/// lacks, is refused with what to add, and so is two takes through two externals that
/// differ. A field type that comes back home with a definition taken from a project that
/// took it from here is no clash. A source that cannot be read gives that one error, not
/// errors about the names it would have brought.
/// <tyr-link type="verifies" target="aa2b1098-5df3-4228-b41f-551d53f8c603"></tyr-link>
/// <tyr-link type="verifies" target="d18bf9cf-3314-4778-bde1-c2cf9b3e1a5b"></tyr-link>
/// </tyr-item>
#[test]
fn what_a_taken_definition_names() {
    let d = tempfile::tempdir().unwrap();
    project(&d.path().join("p"), PLATFORM);
    project(
        &d.path().join("q"),
        "id: tyr/q
externals:
  - {id: tyr/p, path: ../p, uses: {events: [testrun], event_sources: [run]}}
items:
  - name: r
",
    );
    project(
        &d.path().join("c"),
        "id: tyr/c
externals:
  - {id: tyr/p, path: ../p}
items:
  - name: r
events:
  - name: testrun
    from: tyr/p
    out_of_scope:
      - {items: 'true', reason: All.}
",
    );
    let root = d.path().join("root");
    project(
        &root,
        "id: tyr/root
externals:
  - {id: tyr/q, path: ../q, uses: {events: [testrun]}}
  - {id: tyr/c, path: ../c, uses: {events: [testrun]}}
items:
  - name: r
",
    );
    let e = load(&root).unwrap_err().message;
    let want =
        "event type 'testrun' is taken twice, through tyr/q and through tyr/c, and they differ";
    assert!(e.contains(want), "{want}\n{e}");
    project(
        &root,
        "id: tyr/root
externals:
  - {id: tyr/q, path: ../q, uses: {events: [testrun]}}
items:
  - name: r
",
    );
    let e = load(&root).unwrap_err().message;
    for want in [
        "event type 'testrun' taken from tyr/q names tyr/p:test, of project 'tyr/p', which this model does not list; add it under externals",
        "event type 'testrun' taken from tyr/q is made by event source 'run', which this model does not have; take it too (`uses: {event_sources: [run]}` under externals 'tyr/q')",
    ] {
        assert!(e.contains(want), "{want}\n{e}");
    }

    // Back home: b's event source uses a field type b takes from a.
    let a = d.path().join("a");
    project(
        &a,
        "id: tyr/a
externals:
  - {id: tyr/b, path: ../b, uses: {event_sources: [x]}}
field_types:
  - {name: y, type: enum, values: [u, v]}
items:
  - name: r
",
    );
    project(
        &d.path().join("b"),
        "id: tyr/b
externals:
  - {id: tyr/a, path: ../a, uses: {field_types: [y]}}
items:
  - name: t
event_sources:
  - {name: x, fields: [{name: f, type: y}]}
",
    );
    let m = load(&a).unwrap();
    assert!(m.taken(Kind::FieldType, "y").is_none());
    assert!(m.taken(Kind::EventSource, "x").is_some());

    // A source that cannot be read: one error.
    project(
        &a,
        "id: tyr/a
externals:
  - {id: tyr/gone, path: ../gone, uses: {event_sources: [rig], events: [ev]}}
items:
  - name: r
    fields:
      - {name: v, type: verdict}
events:
  - {name: local, sources: [rig], targets: [r]}
",
    );
    let e = load(&a).unwrap_err().message;
    assert!(e.contains("needs the project tyr/gone"), "{e}");
    assert!(!e.contains("of its own"), "{e}");
}

/// <tyr-item id="5b02eeab-402f-4be2-b4cc-eb7ce802fb45" type="unittest">
/// Without the project a model takes a field type from, the event types and event sources
/// that use it are no problem of their own, nor is what names them (`default_event`,
/// `sources`, a rule reading a source's field); a second fault is still reported.
/// <tyr-link type="verifies" target="86a46f4a-aeaf-48f8-ac70-07b9ceb656c9"></tyr-link>
/// </tyr-item>
#[test]
fn a_missing_project_hides_no_other_fault() {
    let d = tempfile::tempdir().unwrap();
    let a = d.path().join("a");
    let model = "id: tyr/a
externals:
  - {id: tyr/gone, path: ../gone, uses: {field_types: [verdict]}}
field_types:
  - {name: own, type: enum, values: [good, bad]}
items:
  - {name: r}
event_sources:
  - {name: rig, default_event: ran, fields: [{name: lane, type: string}]}
  - {name: bench, fields: [{name: v, type: verdict}]}
events:
  - {name: ran, sources: [rig], targets: [r], fields: [{name: v, type: verdict}]}
  - name: seen
    sources: [bench]
    targets: [r]
    fields: [{name: v, type: own}]
    outcome: {field: v, pass: [good]}
    out_of_scope:
      - {items: 'true', sources: 'v == \"good\"', reason: Not on the bench.}
";
    project(&a, model);
    let e = load(&a).unwrap_err();
    assert_eq!(e.kind, crate::ErrorKind::Unavailable);
    assert!(e.message.contains("needs the project tyr/gone"), "{e}");
    assert!(!e.message.contains("of its own"), "{e}");

    project(
        &a,
        &model.replace("default_event: ran", "default_event: rann"),
    );
    let e = load(&a).unwrap_err();
    // The model has to be repaired too, so that is its kind.
    assert_eq!(e.kind, crate::ErrorKind::Model);
    let e = e.message;
    assert!(
        e.starts_with("this project needs the project tyr/gone, "),
        "{e}"
    );
    let (_, own) = e.split_once(" has a problem of its own:\n").unwrap();
    assert_eq!(own.lines().count(), 1, "{e}");
    assert!(
        own.contains("default_event: 'rann' is not an event type"),
        "{e}"
    );
    assert!(super::sources::without_hint(&e).ends_with(own), "{e}");

    // A rule on a source that is read is checked, whatever became of another.
    let read = model
        .replace("sources: [bench]", "sources: [rig]")
        .replace("sources: 'v ==", "sources: 'lnae ==");
    project(&a, &read);
    let e = load(&a).unwrap_err().message;
    assert!(e.contains("'lnae' is no field of event source rig"), "{e}");
}

/// <tyr-item id="e30c1fb6-8011-4e93-a5b7-c9f53e534e6d" type="unittest">
/// Of many missing projects the error names the first five with what is wrong with each,
/// counts the rest and gives the command of the first: ten lines however many there are. A
/// project two others take from is one of them, once, and the model's own fault still
/// shows. Where a model there or the file of places does not parse, the error says to repair
/// that, the file once, and gives a command only for a project whose place is wanted.
/// <tyr-link type="verifies" target="86a46f4a-aeaf-48f8-ac70-07b9ceb656c9"></tyr-link>
/// </tyr-item>
#[test]
fn many_missing_projects_stay_short() {
    let d = tempfile::tempdir().unwrap();
    let a = d.path().join("a");
    let mut model = "id: tyr/a\nitems:\n  - name: r\nexternals:\n".to_string();
    for i in 1..=20 {
        model += &format!("  - {{id: tyr/v{i}, uses: {{field_types: [t{i}], items: [i{i}]}}}}\n");
    }
    project(&a, &model);
    let e = load(&a).unwrap_err();
    assert_eq!(e.kind, crate::ErrorKind::Unavailable);
    assert_eq!(e.missing.len(), 20);
    assert_eq!(
        e.message,
        concat!(
            "this project needs 20 projects that tyr can't find or read on this machine:\n",
            "- tyr/v1: not found\n",
            "- tyr/v2: not found\n",
            "- tyr/v3: not found\n",
            "- tyr/v4: not found\n",
            "- tyr/v5: not found\n",
            "- and 15 more\n",
            "Say where each of them is, the first with `tyr projects add tyr/v1 PATH`; ",
            "`tyr projects` lists them all, with what to run"
        )
    );
    project(
        &a,
        &format!("{model}links:\n  - {{name: l, from: r, to: rr}}\n"),
    );
    let e = load(&a).unwrap_err();
    assert_eq!(e.kind, crate::ErrorKind::Model);
    assert!(
        e.message.starts_with("this project needs 20 projects"),
        "{e}"
    );
    assert!(e.message.contains("'rr'"), "{e}");

    let taking = "externals:\n  - {id: tyr/gone, uses: {field_types: [y]}}\n";
    project(
        &a,
        &format!(
            "id: tyr/a\nitems:\n  - name: r\n{taking}  - {{id: tyr/b, path: ../b, uses: {{field_types: [y2, y]}}}}\n"
        ),
    );
    project(
        &d.path().join("b"),
        &format!("id: tyr/b\nitems:\n  - name: r\n{taking}"),
    );
    let e = load(&a).unwrap_err();
    let ids: Vec<_> = e.missing.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, ["tyr/gone"], "{e}");

    let two = |paths: [&str; 2]| {
        format!(
            "id: tyr/a\nitems:\n  - name: r\nexternals:\n  \
             - {{id: tyr/bad{}, uses: {{field_types: [x]}}}}\n  \
             - {{id: tyr/gone{}, uses: {{field_types: [y]}}}}\n",
            paths[0], paths[1]
        )
    };
    let bad = d.path().join("bad");
    std::fs::create_dir_all(&bad).unwrap();
    std::fs::write(bad.join("tyr-model.yaml"), "id: tyr/bad\nitems: [\n").unwrap();
    project(&a, &two([", path: ../bad", ""]));
    let e = load(&a).unwrap_err().message;
    let todo: Vec<&str> = e.lines().skip(3).collect();
    assert_eq!(
        todo,
        [
            "Repair each model that does not parse, or get a copy that is right, first of tyr/bad",
            "Say where each of the others is, the first with `tyr projects add tyr/gone PATH`; \
             `tyr projects` lists them all, with what to run",
        ],
        "{e}"
    );
    project(&a, &two(["", ""]));
    std::fs::write(a.join("tyr-projects.yml"), "projects: [\n").unwrap();
    let e = load(&a).unwrap_err().message;
    let lines: Vec<&str> = e.lines().collect();
    assert_eq!(lines.len(), 4, "{e}");
    assert!(lines[3].starts_with("Repair that file: "), "{e}");
    assert_eq!(e.matches("tyr-projects.yml").count(), 1, "{e}");
    assert!(!e.contains("projects add"), "{e}");
}

/// <tyr-item id="068b7b71-1c28-4921-8a40-e60ff8cba14b" type="unittest">
/// A definition that comes through two externals, which both take it from a third
/// project, is shown with both in `tyr model`, text and JSON: an event source and the
/// field type it uses, also when one of the two externals gives that field type by
/// itself.
/// <tyr-link type="verifies" target="830654e5-01c7-44c0-a363-bee8c1f79da4"></tyr-link>
/// </tyr-item>
#[test]
fn a_definition_through_two_externals() {
    let d = tempfile::tempdir().unwrap();
    project(
        &d.path().join("d"),
        "id: tyr/d
field_types:
  - {name: verdict, type: enum, values: [passed]}
items:
  - name: r
event_sources:
  - {name: rig, fields: [{name: v, type: verdict}]}
",
    );
    for x in ["b", "c"] {
        project(
            &d.path().join(x),
            &format!(
                "id: tyr/{x}
externals:
  - {{id: tyr/d, path: ../d, uses: {{field_types: [verdict], event_sources: [rig]}}}}
items:
  - name: r
"
            ),
        );
    }
    let a = d.path().join("a");
    for (from_c, first) in [
        ("event_sources: [rig]", "tyr/b"),
        ("field_types: [verdict], event_sources: [rig]", "tyr/c"),
    ] {
        project(
            &a,
            &format!(
                "id: tyr/a
externals:
  - {{id: tyr/b, path: ../b, uses: {{event_sources: [rig]}}}}
  - {{id: tyr/c, path: ../c, uses: {{{from_c}}}}}
items:
  - name: r
"
            ),
        );
        let m = load(&a).unwrap();
        for id in ["tyr/b", "tyr/c"] {
            assert_eq!(
                m.takes_words(id),
                "field types verdict; event sources rig",
                "{id}"
            );
        }
        // The one that names the field type itself comes first.
        let verdict = m.taken(Kind::FieldType, "verdict").unwrap();
        assert_eq!(verdict.through()[0], first);
        assert_eq!(verdict.through().len(), 2);
        let text = m.describe();
        assert!(text.contains("  rig  taken from tyr/b, tyr/c\n"), "{text}");
        let j = m.to_json();
        assert_eq!(
            j["event_sources"][0]["taken_from"],
            serde_json::json!(["tyr/b", "tyr/c"])
        );
        assert_eq!(j["externals"][0]["takes"], j["externals"][1]["takes"]);
    }
}

/// <tyr-item id="d801a68c-17c5-4066-81d7-54d68d77a9de" type="unittest">
/// Loading a project with its externals reads each model file once: the opened project's,
/// and that of a project taken from, also through another external, which is then loaded
/// as an external itself. The next load reads them again, as they are then.
/// <tyr-link type="verifies" target="aa2b1098-5df3-4228-b41f-551d53f8c603"></tyr-link>
/// </tyr-item>
#[test]
fn a_load_reads_each_model_once() {
    let d = tempfile::tempdir().unwrap();
    let top = d.path();
    let types = |v: &str| {
        format!(
            "id: tyr/d\nfield_types:\n  - {{name: verdict, type: enum, values: [{v}]}}\nitems:\n  - name: r\n"
        )
    };
    project(&top.join("d"), &types("passed"));
    for (name, from) in [("b", "d"), ("a", "b")] {
        project(
            &top.join(name),
            &format!(
                "id: tyr/{name}
externals:
  - {{id: tyr/{from}, path: ../{from}, uses: {{field_types: [verdict]}}}}
items:
  - name: r
    fields:
      - {{name: v, type: verdict}}
"
            ),
        );
    }
    let load = || {
        READ.take();
        let snap = crate::api::Snapshot::load(&top.join("a")).unwrap();
        assert_eq!(snap.externals.len(), 2);
        assert!(snap.externals.iter().all(|e| e.loaded().is_some()));
        let mut read: Vec<String> = (READ.take().iter())
            .map(|p| {
                let dir = p.parent().unwrap().file_name().unwrap();
                dir.to_string_lossy().into_owned()
            })
            .collect();
        read.sort();
        (read, snap)
    };
    assert_eq!(load().0, ["a", "b", "d"]);
    project(&top.join("d"), &types("passed, failed"));
    let (read, snap) = load();
    assert_eq!(read, ["a", "b", "d"]);
    let v = &snap
        .project
        .model
        .taken(Kind::FieldType, "verdict")
        .unwrap();
    assert_eq!(v.value["values"], serde_json::json!(["passed", "failed"]));
}

/// <tyr-item id="68ca149f-cf9d-4a14-97aa-eee33618e05b" type="unittest">
/// The changes of a taken event type leave out the rules the model itself adds to it, also
/// where only one version adds any; a rule of the source's is still its change, and so is
/// one that a project on the way adds.
/// <tyr-link type="verifies" target="2b24334e-5292-435f-bc1c-038830948c1d"></tyr-link>
/// </tyr-item>
#[test]
fn own_rules_are_not_the_source_s_change() {
    let d = tempfile::tempdir().unwrap();
    let top = d.path();
    let rule = |reason: &str| format!("      - {{items: 'type == \"req\"', reason: {reason}}}\n");
    // Take `testrun` in `name` from `from`, adding a rule for each reason.
    let taker = |name: &str, from: &str, reasons: &[&str]| {
        let mut text = format!(
            "id: tyr/{name}
externals:
  - {{id: tyr/p, path: ../p, uses: {{event_sources: [run]}}}}
  - {{id: tyr/b, path: ../b}}
  - {{id: tyr/a, path: ../a}}
items:
  - name: req
  - name: check
events:
  - name: testrun
    from: tyr/{from}
"
        )
        .replace(&format!("  - {{id: tyr/{name}, path: ../{name}}}\n"), "");
        if !reasons.is_empty() {
            text += "    out_of_scope:\n";
        }
        text.extend(reasons.iter().map(|r| rule(r)));
        project(&top.join(name), &text);
    };
    let taken = || load(&top.join("a")).unwrap().taken;
    project(&top.join("p"), PLATFORM);
    taker("b", "p", &[]);
    taker("a", "b", &[]);
    let none = taken();
    taker("a", "b", &["Ours.", "Ours too."]);
    let two = taken();
    let event = two.iter().find(|t| t.kind == Kind::Event).unwrap();
    let rules = |v: &Value| v["out_of_scope"].as_array().unwrap().len();
    assert_eq!(rules(&event.value), rules(&event.theirs) + 2);
    taker("a", "b", &["Other."]);
    let one = taken();
    for (old, new) in [(&none, &two), (&two, &one), (&one, &none)] {
        assert_eq!(taken_changes(old, new), Vec::<String>::new());
    }

    // The source's own rule, and one of the project on the way.
    project(&top.join("p"), &PLATFORM.replace("No rain here.", "Dry."));
    let theirs = taken_changes(&one, &taken());
    assert_eq!(theirs.len(), 1, "{theirs:?}");
    assert!(
        theirs[0].starts_with("events[testrun] (from tyr/p).out_of_scope: ")
            && !theirs[0].contains("Other."),
        "{theirs:?}"
    );
    project(&top.join("p"), PLATFORM);
    taker("b", "p", &["On the way."]);
    let way = taken_changes(&one, &taken());
    assert!(
        matches!(&way[..], [l] if l.contains("On the way.") && !l.contains("Other.")),
        "{way:?}"
    );
}
