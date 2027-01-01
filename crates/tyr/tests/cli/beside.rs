//! What stands beside a result, and what does not (ADR 0073).

use super::*;

/// The validation case `name`, copied.
fn case(name: &str) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    let cases = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../validation/cases");
    common::copy_dir(&cases.join(name), &real_path(d.path()));
    d
}

/// <tyr-item id="161c27bf-7fa8-4f6c-b6e9-479969e04cbe" type="integrationtest">
/// With a tester in two sources and in their events, no text of `tyr events` and `tyr report
/// --events` holds the name, filtered, in short or whole; each list of sources says how many
/// more fields the file has, the day, the sheet and the measured value stand beside the result
/// of the type whose model names them and not of the other, and JSON keeps every field.
/// <tyr-link type="verifies" target="5cc9024c-fa22-4a1a-a242-9629c6a7538c"></tyr-link>
/// </tyr-item>
#[test]
fn no_tester_in_any_text() {
    let d = case("events-fields-beside");
    let p = &real_path(d.path());
    let all: &[&[&str]] = &[
        &["events", "run.log"],
        &["events", "run.log", "--strict"],
        &["events", "run.log", "--summary"],
        &["events", "run.log", "--query", "type == \"req\""],
        &["events", "run.log", "--group-by", "key"],
        &["report", "--events", "run.log"],
        &["report", "--events", "run.log", "--summary"],
        &["info", "--events", "run.log"],
    ];
    for args in all {
        let r = tyr(p, args);
        assert!(!r.stdout.is_empty(), "{args:?}: {}", r.stderr);
        for text in [&r.stdout, &r.stderr] {
            assert!(!text.contains("Example"), "{args:?}: {text}");
            assert!(!text.contains("19.9 mm"), "{args:?}: {text}");
        }
    }
    let beside = "2026-12-20, sheet 27, Measured 20.4 mm";
    for (args, more) in [
        (
            all[0],
            [
                "sheet 27, 1 more field in the file",
                "bench  3 fields in the file",
            ],
        ),
        (
            all[5],
            [
                "sheet 27, 1 more field in the file",
                "| bench | 3 fields in the file |",
            ],
        ),
    ] {
        let text = tyr(p, args).stdout;
        for want in more.into_iter().chain([beside]) {
            assert!(text.contains(want), "{want}: {text}");
        }
    }
    let json = tyr(p, &["events", "run.log", "--format", "json"]).stdout;
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(
        v["types"][1]["sources"][0]["fields"]["tester"],
        "Maria Example"
    );
    assert_eq!(
        v["types"][0]["targets"][0]["events"][0]["fields"]["by"],
        "Maria Example"
    );
}

/// <tyr-item id="04ee4c79-1a5b-4edf-b876-581787ca57cf" type="integrationtest">
/// Of a query, the counts of what matches and of what is not shown each say how many of their
/// own passing tests are outdated, and nothing where there are none.
/// <tyr-link type="verifies" target="6da6b174-017f-439c-ba38-9b5de7eec5a1"></tyr-link>
/// </tyr-item>
#[test]
fn a_query_says_what_is_outdated_on_both_sides() {
    let d = case("events-outdated");
    let p = &real_path(d.path());
    for (query, matching, not_shown) in [
        (
            "key == \"R-1\"",
            "2 targets: 2 pass, 1 of them outdated; 1 item",
            "4 targets: 1 fail, 3 pass, 1 of them outdated; 4 items",
        ),
        (
            "key == \"R-2\"",
            "1 target: 1 pass; 1 item",
            "5 targets: 1 fail, 4 pass, 2 of them outdated; 4 items",
        ),
        (
            "type == \"req\"",
            "6 targets: 1 fail, 5 pass, 2 of them outdated; 5 items",
            "0 targets; 0 items",
        ),
    ] {
        let text = tyr(p, &["events", "run.log", "--query", query]).stdout;
        for want in [
            format!("  matching: {matching} "),
            format!("  not shown: {not_shown} "),
        ] {
            assert!(text.contains(&want), "{query}: {want}\n{text}");
        }
        assert!(!text.contains("0 of them"), "{text}");
    }
}
