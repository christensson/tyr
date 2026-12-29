//! Queries over another project that cannot be answered now, and what follows of it: the rows
//! written from them, and what a selection excuses (ADR 0047).

use super::*;
use std::path::{Path, PathBuf};

fn id(c: char, n: usize) -> String {
    format!("{0}{0}{0}{0}{0}{0}{0}{0}-0000-4000-8000-00000000000{n}", c)
}

const LAMP: &str = "\
id: demo/lamp
files:
  - {name: markdown, tags: hidden}
field_types:
  - {name: variant, type: enum, values: [basic, storm]}
items:
  - name: req
    fields:
      - {name: key, type: string, unique: true}
      - {name: variants, type: variant, multiple: true}
  - name: test
    fields: [{name: key, type: string, unique: true}]
links:
  - {name: verifies, from: test, to: req}
";

const BOAT: &str = "\
id: demo/boat
externals:
  - {id: demo/lamp, path: ../lamp, readonly: true}
files:
  - {name: markdown, tags: hidden}
items:
  - name: scope
    selection: true
    fields: [{name: key, type: string, unique: true}]
  - name: need
    fields: [{name: key, type: string, unique: true}]
event_sources:
  - {name: rig, default_event: result}
events:
  - name: result
    sources: [rig]
    targets: ['demo/lamp:test']
    fields:
      - {name: status, type: {type: enum, values: [passed, failed]}, required: true}
    outcome: {field: status, pass: [passed], fail: [failed], through: ['demo/lamp:verifies']}
    out_of_scope:
      - items: 'type == \"req\" && !selected(\"scope\")'
        reason: The boat does not order it.
";

/// The query that orders the light, and the one that orders the storm option.
const LIGHT: &str =
    r#"<tyr-query project="demo/lamp" q='type == "req" && doc.key == "light.md"'/>"#;
const STORM: &str = r#"<tyr-query project="demo/lamp" q='type == "req" && doc.key == "storm.md" && "storm" in variants'/>"#;

fn req(n: usize, title: &str, more: &str) -> String {
    format!(
        "<tyr-item id=\"{}\" type=\"req\" key=\"L-{n}\"{more}>\n{title}\n</tyr-item>\n\n",
        id('a', n)
    )
}

/// A product, `lamp` (L-1 and L-2 in light.md, L-3 and L-4 in storm.md, a test each), and
/// `boat`, whose SCOPE-1 orders `queries` of it, rows written; N-1 is the boat's own. A run
/// of the lamp's tests, `boat/run.log`, has no result of L-3's.
fn pair(queries: &[&str]) -> (tempfile::TempDir, PathBuf, PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let top = common::real_path(d.path());
    let (lamp, boat) = (top.join("lamp"), top.join("boat"));
    write_file(&lamp, "tyr-model.yaml", LAMP);
    write_file(
        &lamp,
        "light.md",
        &(req(1, "Shine.", "") + &req(2, "Dim.", "")),
    );
    let storm = " variants=\"storm\"";
    let text = req(3, "Flash.", storm) + &req(4, "Withstand rain.", storm);
    write_file(&lamp, "storm.md", &text);
    let tests: String = (1..=4)
        .map(|n| {
            format!(
                "<tyr-item id=\"{}\" type=\"test\" key=\"T-{n}\">\nTry {n}.\n<tyr-link type=\"verifies\" target=\"{}\"/>\n</tyr-item>\n\n",
                id('b', n),
                id('a', n)
            )
        })
        .collect();
    write_file(&lamp, "tests.md", &tests);
    write_file(&boat, "tyr-model.yaml", BOAT);
    let scope = format!(
        "<tyr-item id=\"{}\" type=\"scope\" key=\"SCOPE-1\">\nThe boat's part.\n\n<tyr-table columns=\"key, title\">\n{}\n</tyr-table>\n</tyr-item>\n",
        id('c', 1),
        queries.join("\n")
    );
    write_file(&boat, "scope.md", &scope);
    let need = format!(
        "<tyr-item id=\"{}\" type=\"need\" key=\"N-1\">\nBe seen.\n</tyr-item>\n",
        id('c', 2)
    );
    write_file(&boat, "needs.md", &need);
    let mut run = String::from("<tyr-event-source type=\"rig\"/>\n");
    for n in [1, 2, 4] {
        run += &format!("<tyr-event target=\"{}\" status=\"passed\"/>\n", id('b', n));
    }
    write_file(&boat, "run.log", &run);
    let r = tyr(&boat, &["check", "--fix", "--strict"]);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
    (d, lamp, boat)
}

/// `from` made `to` in `rel` of `dir`, which has it.
fn change(dir: &Path, rel: &str, from: &str, to: &str) {
    let text = read(dir, rel);
    assert!(text.contains(from), "{from}: {text}");
    write_file(dir, rel, &text.replace(from, to));
}

/// The storm option renamed in the product, in its model and its requirements.
fn rename_option(lamp: &Path) {
    change(lamp, "tyr-model.yaml", "storm]", "gale]");
    change(lamp, "storm.md", "\"storm\"", "\"gale\"");
}

/// <tyr-item id="6d1f0a52-93c7-4e18-b5a4-7c2e90d8f311" type="integrationtest">
/// While a query cannot be answered, `check --fix` leaves every byte of the table and the list
/// it is in, whatever the reason: the product is not there or cannot be read, it renamed the
/// value asked for, the query has a mistake, a value, a field or a type the product lacks, an
/// unknown attribute, or a project that is not listed; `check` tells the reason and calls
/// neither text stale. The row of a reference into a product that is not there stays too. With
/// the reason mended, both are written as the product is now.
/// <tyr-link type="verifies" target="6ac45fa9-55eb-469c-aa85-c1b31141df1e"></tyr-link>
/// <tyr-link type="verifies" target="1a733861-d0f6-4399-8c09-bbd3fdc0cf65"></tyr-link>
/// </tyr-item>
#[test]
fn rows_wait_for_an_answer() {
    type Way = (&'static str, &'static str, i32, fn(&Path, &Path));
    let ways: [Way; 9] = [
        ("not there", "external-unavailable", 0, |lamp, _| {
            std::fs::rename(lamp, lamp.with_extension("away")).unwrap();
        }),
        ("not readable", "external-unavailable", 0, |lamp, _| {
            write_file(lamp, "tyr-model.yaml", "id: demo/lamp\nitems: 7\n");
        }),
        ("renamed", "invalid-query", 1, |lamp, _| rename_option(lamp)),
        ("no value", "invalid-query", 1, |_, boat| {
            in_both(boat, "\"storm\" in", "\"strom\" in");
        }),
        ("no field", "invalid-query", 1, |_, boat| {
            in_both(boat, "\"storm\" in variants", "option == \"storm\"");
        }),
        ("no type", "invalid-query", 1, |_, boat| {
            in_both(boat, "type == \"req\"", "type == \"rqe\"");
        }),
        ("no query", "invalid-query", 1, |_, boat| {
            in_both(boat, "\"storm\" in", "\"storm\" && in");
        }),
        ("no project", "unknown-project", 1, |_, boat| {
            in_both(boat, "demo/lamp\" q", "demo/lmap\" q");
        }),
        ("no attribute", "malformed-tag", 1, |_, boat| {
            in_both(boat, "<tyr-query project", "<tyr-query projet");
        }),
    ];
    fn in_both(boat: &Path, from: &str, to: &str) {
        change(boat, "scope.md", from, to);
        change(boat, "notes.md", from, to);
    }
    for (way, code, exit, spoil) in ways {
        let (_d, lamp, boat) = pair(&[LIGHT, STORM]);
        let notes = format!(
            "# Notes\n\n<tyr-list>\n\n{STORM}\n\n</tyr-list>\n\n<tyr-table columns=\"key, title\">\n<tyr-query q='type == \"need\"'/>\n<tyr-ref target=\"{}\" project=\"demo/lamp\"/>\n{STORM}\n</tyr-table>\n",
            id('a', 1)
        );
        write_file(&boat, "notes.md", &notes);
        assert_eq!(tyr(&boat, &["check", "--fix", "--strict"]).code, 0);
        let good = (read(&boat, "scope.md"), read(&boat, "notes.md"));
        assert_eq!(good.0.matches("| [L-").count(), 4, "{}", good.0);
        assert_eq!(good.1.matches("- [L-").count(), 2, "{}", good.1);
        assert_eq!(good.1.matches("| [L-").count(), 3, "{}", good.1);
        spoil(&lamp, &boat);
        let spoiled = (read(&boat, "scope.md"), read(&boat, "notes.md"));
        let r = tyr(&boat, &["check", "--fix"]);
        assert_eq!(r.code, exit, "{way}: {}", r.stdout);
        assert_eq!(read(&boat, "scope.md"), spoiled.0, "{way}");
        assert_eq!(read(&boat, "notes.md"), spoiled.1, "{way}");
        assert!(
            r.stdout.contains(&format!("[{code}]")),
            "{way}: {}",
            r.stdout
        );
        assert!(!r.stdout.contains("[stale-"), "{way}: {}", r.stdout);
        let info = tyr(&boat, &["info", "--format", "json"]).json();
        for stale in ["stale_tables", "stale_queries"] {
            assert_eq!(
                info["refs"][stale].as_u64().unwrap_or(0),
                0,
                "{way}: {info}"
            );
        }
        // Mended, with a title changed meanwhile.
        if !lamp.exists() {
            std::fs::rename(lamp.with_extension("away"), &lamp).unwrap();
        }
        write_file(&lamp, "tyr-model.yaml", LAMP);
        let storm = " variants=\"storm\"";
        write_file(&lamp, "storm.md", &req(3, "Flash red.", storm));
        write_file(&boat, "scope.md", &good.0);
        write_file(&boat, "notes.md", &good.1);
        let r = tyr(&boat, &["check", "--fix", "--strict"]);
        assert_eq!(r.code, 0, "{way}: {}", r.stdout);
        let now = read(&boat, "scope.md");
        assert!(
            now.contains("| Flash red. |") && !now.contains("L-4"),
            "{now}"
        );
        let now = read(&boat, "notes.md");
        assert_eq!(now.matches("Flash red.").count(), 2, "{now}");
        assert!(!now.contains("L-4"), "{now}");
    }
}

/// <tyr-item id="0b7c4e19-58ad-4d62-9f03-e1a6d27b8c40" type="integrationtest">
/// What a table lost by a write that is not `check --fix` waits too: with the product not
/// there, neither a new key, which is written in the list that can be answered, nor a
/// reference added to the table or removed from it takes the product's rows out.
/// <tyr-link type="verifies" target="1a733861-d0f6-4399-8c09-bbd3fdc0cf65"></tyr-link>
/// </tyr-item>
#[test]
fn other_writes_leave_the_rows_too() {
    let (_d, lamp, boat) = pair(&[LIGHT, STORM]);
    let notes = format!(
        "# Notes\n\n<tyr-list>\n\n<tyr-query q='type == \"need\"'/>\n\n</tyr-list>\n\n<tyr-table columns=\"key, title\">\n<tyr-query q='type == \"need\"'/>\n{STORM}\n</tyr-table>\n"
    );
    write_file(&boat, "notes.md", &notes);
    assert_eq!(tyr(&boat, &["check", "--fix", "--strict"]).code, 0);
    std::fs::rename(&lamp, lamp.with_extension("away")).unwrap();
    let rows = |text: &str| -> Vec<String> {
        (text.lines().filter(|l| l.starts_with("| ")))
            .map(str::to_string)
            .collect()
    };
    let before = rows(&read(&boat, "notes.md"));
    assert_eq!(before.len(), 5, "{before:?}");
    for args in [
        &["set", "N-1", "key=N-7"][..],
        &["ref", "notes.md", "SCOPE-1", "--table"],
        &["ref", "notes.md", "SCOPE-1", "--remove"],
    ] {
        let r = tyr(&boat, args);
        assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
        let now = read(&boat, "notes.md");
        assert_eq!(rows(&now), before, "{args:?}: {now}");
        assert!(now.contains("- [N-7"), "{args:?}: {now}");
    }
}
