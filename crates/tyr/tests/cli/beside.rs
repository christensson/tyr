//! What stands beside a result, and what does not (ADR 0073).

use super::*;

/// <tyr-item id="161c27bf-7fa8-4f6c-b6e9-479969e04cbe" type="integrationtest">
/// With a tester in two sources and in their events, no text of `tyr events` and `tyr report
/// --events` holds the name, filtered, in short or whole; each list of sources says how many
/// more fields the file has, the day, the sheet and the measured value stand beside the result
/// of the type whose model names them and not of the other, and JSON keeps every field.
/// <tyr-link type="verifies" target="5cc9024c-fa22-4a1a-a242-9629c6a7538c"></tyr-link>
/// </tyr-item>
#[test]
fn no_tester_in_any_text() {
    let case = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../validation/cases/events-fields-beside");
    let d = tempfile::tempdir().unwrap();
    let p = &real_path(d.path());
    common::copy_dir(&case, p);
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
