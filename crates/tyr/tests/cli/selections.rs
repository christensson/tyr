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
links:
  - {name: allocates, from: need, to: 'demo/lamp:*'}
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

/// The run judged in `dir`, with `more` arguments: its exit status, whether L-3 is `none`
/// (expected and without a result) rather than out of scope, and what it says.
fn judged(dir: &Path, more: &[&str]) -> (i32, bool, String) {
    let r = tyr(dir, &[&["events", "run.log"], more].concat());
    let l3 = (r.stdout.lines().find(|l| l.contains(" L-3 "))).unwrap_or_default();
    (r.code, l3.trim_start().starts_with("none"), r.stdout)
}

/// <tyr-item id="a3f86d27-4c1e-4b95-8e02-d95b7a06c1f4" type="integrationtest">
/// While a query of a selection cannot be answered, a rule that reads the selection excuses
/// nothing: `events` fails, also without `--strict`, with the reason at the query, and the
/// ordered requirement without a result is `none`, after `check --fix` too. It is so for a
/// value the product renamed and for a mistake in the query, in its attributes or in the name
/// of its project, which may be left out, and for a reference into a project that is not
/// listed. `list` refuses a query by that selection, over the product, naming the item;
/// `check` says it once, at the query, and nothing of the links it can't judge.
/// <tyr-link type="verifies" target="eeff6881-84dc-40f4-99e1-336ee13d4cc5"></tyr-link>
/// <tyr-link type="verifies" target="9c6bc14c-508e-48d9-9840-5c5ab0839ffe"></tyr-link>
/// </tyr-item>
#[test]
fn an_unread_selection_excuses_nothing() {
    let by_ref = format!("<tyr-ref project=\"demo/lamp\" target=\"{}\"/>", id('a', 3));
    type Way = (&'static str, usize, fn(&Path, &Path));
    let ways: [Way; 8] = [
        ("renamed", 1, |lamp, _| rename_option(lamp)),
        ("no value", 1, |_, boat| {
            change(boat, "scope.md", "\"storm\" in", "\"strom\" in");
        }),
        ("no query", 1, |_, boat| {
            change(boat, "scope.md", "\"storm\" in", "\"storm\" && in");
        }),
        ("selected", 1, |_, boat| {
            change(
                boat,
                "scope.md",
                "\"storm\" in variants",
                "selected(\"scope\")",
            );
        }),
        ("no attribute", 2, |_, boat| {
            change(boat, "scope.md", "<tyr-query project", "<tyr-query projet");
        }),
        ("no project", 3, |_, boat| {
            change(boat, "scope.md", "demo/lamp", "demo/lmap")
        }),
        ("project left out", 2, |_, boat| {
            change(
                boat,
                "scope.md",
                "<tyr-query project=\"demo/lamp\"",
                "<tyr-query",
            );
        }),
        ("reference", 1, |_, boat| {
            change(
                boat,
                "scope.md",
                "<tyr-ref project=\"demo/lamp\"",
                "<tyr-ref project=\"lamp\"",
            );
        }),
    ];
    for (way, errors, spoil) in ways {
        let (_d, lamp, boat) = pair(&[LIGHT, STORM, &by_ref]);
        let link = format!(
            "<tyr-link type=\"allocates\" project=\"demo/lamp\" target=\"{}\"/>\n</tyr-item>",
            id('a', 3)
        );
        change(&boat, "needs.md", "</tyr-item>", &link);
        // Only the reference orders it where that is what is spoiled.
        if way == "reference" {
            change(&boat, "scope.md", &format!("{STORM}\n"), "");
        } else {
            change(&boat, "scope.md", &format!("{by_ref}\n"), "");
        }
        tyr(&boat, &["check", "--fix"]);
        assert_eq!(tyr(&boat, &["check", "--strict"]).code, 0, "{way}");
        assert_eq!(judged(&boat, &["--strict"]).0, 1, "{way}");
        assert_eq!(judged(&boat, &[]).0, 0, "{way}");
        spoil(&lamp, &boat);
        for fixed in [false, true] {
            if fixed {
                tyr(&boat, &["check", "--fix"]);
            }
            let (code, none, said) = judged(&boat, &[]);
            assert!(code == 1 && none, "{way}: {said}");
            let told: Vec<&str> = (said.lines())
                .filter(|l| l.contains("error[invalid-query]: SCOPE-1: <tyr-"))
                .collect();
            assert_eq!(told.len(), errors.min(2), "{way}: {said}");
            for l in told {
                assert!(l.starts_with("scope.md:"), "{way}: {l}");
                assert!(l.contains("; what SCOPE-1 selects"), "{way}: {l}");
                let end = "is not known, so the rules that read it leave nothing out of this run";
                assert!(l.ends_with(end), "{way}: {l}");
            }
            assert!(!said.contains("stale-selection"), "{way}: {said}");
        }
        let r = tyr(
            &boat,
            &[
                "list",
                "--project",
                "demo/lamp",
                "-q",
                "!selected(\"scope\")",
            ],
        );
        assert_eq!(r.code, 2, "{way}: {}", r.stdout);
        let why = "the selection is not known (type 'scope'): SCOPE-1: <tyr-";
        assert!(r.stderr.contains(why), "{way}: {}", r.stderr);
        let r = tyr(&boat, &["check"]);
        assert_eq!(r.code, 1, "{way}: {}", r.stdout);
        assert!(!r.stdout.contains("out_of_scope"), "{way}: {}", r.stdout);
        assert!(
            !r.stdout.contains("link-outside-selection"),
            "{way}: {}",
            r.stdout
        );
    }
}

/// <tyr-item id="5e90b3c8-27da-4f16-b1c5-8a4d63f7e209" type="integrationtest">
/// A gate stays green where a project rightly orders less, or nothing, of a product, its
/// queries sound: `events --strict` passes and leaves out what is not ordered. So it does
/// while a second product, which the run is not judged by, is not there, and while a query
/// over that one has a mistake, which `check` reports.
/// <tyr-link type="verifies" target="eeff6881-84dc-40f4-99e1-336ee13d4cc5"></tyr-link>
/// </tyr-item>
#[test]
fn a_gate_stays_green_where_less_is_ordered() {
    let horn = "<tyr-query project=\"demo/horn\" q='type == \"req\" && doc.key == \"light.md\"'/>";
    let green = |boat: &Path, what: &str| {
        let (code, none, said) = judged(boat, &["--strict"]);
        assert!(code == 0 && !none, "{what}: {said}");
        assert!(said.contains("out of scope (a)  L-3 "), "{what}: {said}");
        assert!(said.contains("0 errors, 0 warnings"), "{what}: {said}");
    };
    let (_d, lamp, boat) = pair(&[LIGHT]);
    green(&boat, "one document");
    // The option exists, and no requirement needs it now.
    change(&lamp, "storm.md", " variants=\"storm\"", "");
    change(&boat, "scope.md", LIGHT, STORM);
    tyr(&boat, &["check", "--fix"]);
    assert!(!read(&boat, "scope.md").contains("| [L-"));
    green(&boat, "nothing");

    let (_d, lamp, boat) = pair(&[LIGHT]);
    let two = "readonly: true}\n  - {id: demo/horn, path: ../horn, readonly: true}";
    change(&boat, "tyr-model.yaml", "readonly: true}", two);
    change(&boat, "scope.md", LIGHT, &format!("{LIGHT}\n{horn}"));
    let other = lamp.with_file_name("horn");
    write_file(
        &other,
        "tyr-model.yaml",
        &LAMP.replace("demo/lamp", "demo/horn"),
    );
    let text = format!(
        "<tyr-item id=\"{}\" type=\"req\" key=\"H-1\">\nBlow.\n</tyr-item>\n",
        id('d', 1)
    );
    write_file(&other, "light.md", &text);
    tyr(&boat, &["check", "--fix"]);
    assert!(read(&boat, "scope.md").contains("| [H-1]"));
    green(&boat, "two products");
    let written = read(&boat, "scope.md");
    std::fs::rename(&other, other.with_extension("away")).unwrap();
    green(&boat, "the second not there");
    tyr(&boat, &["check", "--fix"]);
    assert_eq!(read(&boat, "scope.md"), written);
    std::fs::rename(other.with_extension("away"), &other).unwrap();
    change(
        &boat,
        "scope.md",
        "demo/horn\" q='type == \"req\"",
        "demo/horn\" q='type == \"rqe\"",
    );
    green(&boat, "a mistake about the second");
    assert_eq!(tyr(&boat, &["check"]).code, 1);
}

/// <tyr-item id="7c05e9a1-6f3b-4d28-a9b7-12e8d4f6c03a" type="integrationtest">
/// A query that names a file its project has no item in is a warning, in `check` for every
/// list and table and in `events` for a selection a rule reads: `--strict` fails while the
/// run is judged by what is found, also when every document was renamed. The rows of the
/// selection stay until the query names what is there; those of an ordinary list are
/// rewritten. It is so for a key too, and for a reference in the selection to an item that is
/// not there, which is an error in both. With the present path written, the rows are current.
/// <tyr-link type="verifies" target="e623cc2d-7e75-4e4a-a8fa-02f73210ff3a"></tyr-link>
/// <tyr-link type="verifies" target="1a733861-d0f6-4399-8c09-bbd3fdc0cf65"></tyr-link>
/// <tyr-link type="verifies" target="e97dbbdd-2ed5-4d08-b739-b12a33c290a2"></tyr-link>
/// </tyr-item>
#[test]
fn a_selection_that_names_something_gone() {
    let gone = "no item of project 'demo/lamp' as found here is in storm.md: was the file renamed or moved?";
    let (_d, lamp, boat) = pair(&[LIGHT, STORM]);
    let notes = format!("# Notes\n\n<tyr-list>\n\n{STORM}\n\n</tyr-list>\n");
    write_file(&boat, "notes.md", &notes);
    assert_eq!(tyr(&boat, &["check", "--fix", "--strict"]).code, 0);
    let written = read(&boat, "scope.md");
    let warned = |said: &str, at: &str, what: &str| {
        let line = said.lines().find(|l| l.starts_with(at));
        let line = line.unwrap_or_else(|| panic!("{at}: {said}"));
        assert!(line.contains(what), "{line}");
    };
    std::fs::rename(lamp.join("storm.md"), lamp.join("storms.md")).unwrap();
    for both in [false, true] {
        if both {
            std::fs::rename(lamp.join("light.md"), lamp.join("lights.md")).unwrap();
        }
        let r = tyr(&boat, &["check", "--fix"]);
        assert_eq!(r.code, 0, "{}", r.stdout);
        assert_eq!(read(&boat, "scope.md"), written);
        assert!(!read(&boat, "notes.md").contains("- [L-"));
        warned(&r.stdout, "scope.md:6:1: warning[unknown-key]", gone);
        warned(&r.stdout, "notes.md:5:1: warning[unknown-key]", gone);
        assert!(!r.stdout.contains("stale-"), "{}", r.stdout);
        let waits = "Until then its rows stay as they are written";
        assert_eq!(r.stdout.matches(waits).count(), 1 + usize::from(both));
        let (code, none, said) = judged(&boat, &["--strict"]);
        assert!(code == 1 && !none, "{said}");
        warned(&said, "scope.md:6:1: warning[unknown-key]", gone);
        assert!(!said.contains("notes.md"), "{said}");
        assert_eq!(judged(&boat, &[]).0, 0);
    }
    for (from, to) in [("storm.md", "storms.md"), ("light.md", "lights.md")] {
        change(
            &boat,
            "scope.md",
            &format!("doc.key == \"{from}\""),
            &format!("doc.key == \"{to}\""),
        );
    }
    tyr(&boat, &["check", "--fix", "scope.md"]);
    let r = tyr(&boat, &["check", "scope.md", "--strict"]);
    assert_eq!(r.code, 0, "{}", r.stdout);
    let now = read(&boat, "scope.md");
    assert!(now.contains("| [L-3](../lamp/storms.md) |"), "{now}");
    let (code, none, said) = judged(&boat, &["--strict"]);
    assert!(code == 1 && none && !said.contains("warning["), "{said}");

    // A key, and a reference.
    let by_key = STORM.replace(
        "type == \"req\" && doc.key == \"storm.md\" && \"storm\" in variants",
        "key in [\"L-3\", \"L-4\"]",
    );
    let by_ref = format!("<tyr-ref project=\"demo/lamp\" target=\"{}\"/>", id('a', 3));
    for (query, code, exit) in [
        (&by_key, "warning[unknown-key]", 0),
        (&by_ref, "error[dangling-ref]", 1),
    ] {
        let (_d, lamp, boat) = pair(&[LIGHT, query]);
        let written = read(&boat, "scope.md");
        assert!(written.contains("| [L-3]"), "{written}");
        let spoiled = match exit {
            0 => {
                change(&lamp, "storm.md", "\"L-3\"", "\"L-9\"");
                written
            }
            _ => {
                change(&boat, "scope.md", &id('a', 3), &id('a', 9));
                read(&boat, "scope.md")
            }
        };
        let r = tyr(&boat, &["check", "--fix"]);
        assert_eq!(r.code, exit, "{}", r.stdout);
        assert_eq!(read(&boat, "scope.md"), spoiled);
        let at = format!("scope.md:6:1: {code}: SCOPE-1: ");
        warned(&r.stdout, &at, "");
        assert!(!r.stdout.contains("stale-table"), "{}", r.stdout);
        let (code, _, said) = judged(&boat, &[]);
        assert_eq!(code, exit, "{said}");
        warned(&said, &at, "");
        assert_eq!(judged(&boat, &["--strict"]).0, 1);
    }
}

/// <tyr-item id="e8b41c60-95d2-4f7a-8c3e-7f06a2d9b514" type="integrationtest">
/// A written row whose item no project has any more is named by `events`: a requirement the
/// product deleted, the old key of one whose key changed, in a table and in a list, beside
/// one that is still there and left out; a table without a key column gives the number of its
/// rows that changed, and a row of a project no query asks any more has its key alone. `--strict` fails until the
/// rows are written again. Rows of a product that is not there are not called gone.
/// <tyr-link type="verifies" target="e97dbbdd-2ed5-4d08-b739-b12a33c290a2"></tyr-link>
/// </tyr-item>
#[test]
fn rows_whose_item_is_gone() {
    let changed = |boat: &Path| -> String {
        let (code, _, said) = judged(boat, &["--strict"]);
        assert_eq!(code, 1, "{said}");
        let l = (said.lines().find(|l| l.contains("[stale-selection]")))
            .unwrap_or_else(|| panic!("{said}"));
        let (_, l) = l.split_once("written (").unwrap();
        l.split_once("): ").unwrap().0.to_string()
    };
    let whole = "<tyr-query project=\"demo/lamp\" q='type == \"req\"'/>";
    let storm = " variants=\"storm\"";
    let three = req(3, "Flash.", storm);
    let four = req(4, "Withstand rain.", storm);
    for (columns, want) in [
        ("columns=\"key, title\"", "−L-3 (no longer there)"),
        (
            "columns=\"title, id\"",
            "−aaaaaaaa-0000-4000-8000-000000000003 (no longer there)",
        ),
        (
            "columns=\"type, file\"",
            "1 row written that is not found now",
        ),
        ("", "−L-3 (no longer there)"),
    ] {
        let (_d, lamp, boat) = pair(&[whole]);
        let tag = match columns {
            "" => "tyr-list".to_string(),
            c => format!("tyr-table {c}"),
        };
        let text = read(&boat, "scope.md")
            .replace("<tyr-table columns=\"key, title\"", &format!("<{tag}"));
        let text = match columns {
            "" => text
                .replace("</tyr-table>", "</tyr-list>")
                .replace("| ", "")
                .replace(" |", ""),
            _ => text,
        };
        // (Rows written by hand as text of a list are not tyr's: start without any.)
        let text = match columns {
            "" => format!(
                "{}{whole}\n</tyr-list>\n</tyr-item>\n",
                text.split_once(whole).unwrap().0
            ),
            _ => text,
        };
        write_file(&boat, "scope.md", &text);
        let r = tyr(&boat, &["check", "--fix", "--strict"]);
        assert_eq!(r.code, 0, "{columns}: {}", r.stdout);
        write_file(&lamp, "storm.md", &four);
        let got = changed(&boat);
        assert_eq!(got, want, "{columns}");
        tyr(&boat, &["check", "--fix"]);
        assert!(!judged(&boat, &["--strict"]).2.contains("stale-selection"));
    }

    // A changed key, and one left out beside it that is still there.
    let (_d, lamp, boat) = pair(&[LIGHT, STORM]);
    write_file(
        &lamp,
        "storm.md",
        &(three.replace("L-3", "L-8") + &four.replace(storm, "")),
    );
    assert_eq!(changed(&boat), "+L-8, −L-3 (no longer there), −L-4");

    // The rows of a product that is not there may be right; one no query asks is left out.
    let horn = "<tyr-query project=\"demo/horn\" q='type == \"req\"'/>";
    let (_d, lamp, boat) = pair(&[LIGHT, STORM]);
    let two = "readonly: true}\n  - {id: demo/horn, path: ../horn, readonly: true}";
    change(&boat, "tyr-model.yaml", "readonly: true}", two);
    let other = lamp.with_file_name("horn");
    write_file(
        &other,
        "tyr-model.yaml",
        &LAMP.replace("demo/lamp", "demo/horn"),
    );
    let text = req(7, "Blow.", "").replace("L-7", "H-1");
    write_file(&other, "h.md", &text);
    change(&boat, "scope.md", LIGHT, &format!("{LIGHT}\n{horn}"));
    tyr(&boat, &["check", "--fix"]);
    let written = read(&boat, "scope.md");
    assert!(written.contains("| [H-1]"), "{written}");
    write_file(
        &boat,
        "scope.md",
        &written.replace(&format!("{horn}\n"), ""),
    );
    assert_eq!(changed(&boat), "−H-1");
    write_file(&boat, "scope.md", &written);
    std::fs::rename(&other, other.with_extension("away")).unwrap();
    write_file(&lamp, "storm.md", &(three + &four.replace(storm, "")));
    assert_eq!(changed(&boat), "−L-4");
}

/// <tyr-item id="b2d60f47-8c1a-4e95-a3d7-50e9f7c8162b" type="integrationtest">
/// A tag of a selection that is not read as a query or reference is not taken for nothing: a
/// `<tyr-query>` or `<tyr-ref>` that is not closed, is misspelt or has a broken quote, a
/// `<tyr-ref>` without a target, a table without its end. `check` reports it and `check --fix`
/// leaves the rows, in an ordinary table too; `events` fails without `--strict` and leaves
/// nothing out.
/// <tyr-link type="verifies" target="eeff6881-84dc-40f4-99e1-336ee13d4cc5"></tyr-link>
/// <tyr-link type="verifies" target="1a733861-d0f6-4399-8c09-bbd3fdc0cf65"></tyr-link>
/// </tyr-item>
#[test]
fn a_tag_that_is_not_read_excuses_nothing() {
    let (_d, _lamp, boat) = pair(&[LIGHT, STORM]);
    let sound = read(&boat, "scope.md");
    let open = STORM.replace("/>", ">");
    for (from, to) in [
        (STORM, open.as_str()),
        (STORM, STORM.strip_suffix("/>").unwrap()),
        (STORM, &STORM.replace("<tyr-query", "<tyr-qurey")),
        (
            STORM,
            "<tyr-query project=\"demo/lamp\" q=\"type == \"req\"\"/>",
        ),
        (STORM, "<tyr-ref project=\"demo/lamp\" target=\"L-3\">"),
        (STORM, "<tyr-ref project=\"demo/lamp\" traget=\"L-3\"/>"),
        ("</tyr-table>\n", ""),
    ] {
        let spoiled = sound.replace(from, to);
        assert_ne!(spoiled, sound);
        write_file(&boat, "scope.md", &spoiled);
        let r = tyr(&boat, &["check", "--fix"]);
        assert_eq!(r.code, 1, "{to}: {}{}", r.stdout, r.stderr);
        assert_eq!(read(&boat, "scope.md"), spoiled, "{to}");
        assert!(!r.stdout.contains("stale-"), "{to}: {}", r.stdout);
        let (code, none, said) = judged(&boat, &[]);
        assert!(code == 1 && none, "{to}: {said}");
        assert!(said.contains("error[invalid-query]: SCOPE-1: "), "{said}");
        assert!(said.contains("is not known, so the rules"), "{said}");
    }
    write_file(&boat, "scope.md", &sound);
    let table = sound
        .split_once("part.\n\n")
        .unwrap()
        .1
        .replace("</tyr-item>\n", "");
    let notes = format!("# Notes\n\n{}", table.replace(STORM, &open));
    write_file(&boat, "notes.md", &notes);
    assert_eq!(tyr(&boat, &["check", "--fix"]).code, 1);
    assert_eq!(read(&boat, "notes.md"), notes);
    assert_eq!(tyr(&boat, &["check", "scope.md"]).code, 0);
}

/// <tyr-item id="f39a5d18-07be-4c62-9d41-6b8e2c5fa790" type="integrationtest">
/// The rows of a selection in a source comment, as a grid and as records, are read as those
/// in Markdown: a requirement the product deleted is named as no longer there and the old key
/// of one whose key changed too, beside a sound one that is not named. An item that got a key
/// since is not called gone. Rows that `write_results: false` keeps out are not promised to
/// stay.
/// <tyr-link type="verifies" target="e97dbbdd-2ed5-4d08-b739-b12a33c290a2"></tyr-link>
/// <tyr-link type="verifies" target="e623cc2d-7e75-4e4a-a8fa-02f73210ff3a"></tyr-link>
/// </tyr-item>
#[test]
fn rows_in_a_source_comment() {
    let storm = " variants=\"storm\"";
    let four = req(4, "Withstand rain.", storm);
    for wide in [false, true] {
        let title = match wide {
            true => "Flash ".repeat(20) + "now.",
            false => "Flash.".to_string(),
        };
        let three = req(3, &title, storm);
        let (_d, lamp, boat) = pair(&[LIGHT, STORM]);
        let text = read(&boat, "scope.md");
        std::fs::remove_file(boat.join("scope.md")).unwrap();
        change(
            &boat,
            "tyr-model.yaml",
            "tags: hidden}",
            "tags: hidden}\n  - {name: python, extensions: [py], syntax: python}",
        );
        let head = text.split_once("\n| Key").unwrap().0;
        let text = format!("{head}\n</tyr-table>\n</tyr-item>");
        let lines: Vec<String> = text
            .lines()
            .map(|l| format!("# {l}").trim_end().into())
            .collect();
        write_file(&boat, "scope.py", &(lines.join("\n") + "\n"));
        write_file(&lamp, "storm.md", &(three.clone() + &four));
        let r = tyr(&boat, &["check", "--fix", "--strict"]);
        assert_eq!(r.code, 0, "{}", r.stdout);
        let written = read(&boat, "scope.py");
        assert_eq!(written.contains("# Key:"), wide, "{written}");
        for (now, want) in [
            (four.clone(), "−L-3 (no longer there)"),
            (
                three.replace("L-3", "L-8") + &four,
                "+L-8, −L-3 (no longer there)",
            ),
            (three.clone(), "−L-4 (no longer there)"),
        ] {
            write_file(&lamp, "storm.md", &now);
            let (code, _, said) = judged(&boat, &["--strict"]);
            assert_eq!(code, 1, "{said}");
            assert!(said.contains(&format!("written ({want}):")), "{said}");
        }
    }

    let (_d, lamp, boat) = pair(&[LIGHT, STORM]);
    let keyed = read(&lamp, "storm.md");
    write_file(&lamp, "storm.md", &keyed.replace(" key=\"L-3\"", ""));
    tyr(&boat, &["check", "--fix"]);
    assert!(read(&boat, "scope.md").contains("| [aaaaaaaa-"));
    write_file(&lamp, "storm.md", &keyed);
    let (_, _, said) = judged(&boat, &["--strict"]);
    assert!(!said.contains("stale-selection"), "{said}");

    change(
        &boat,
        "tyr-model.yaml",
        "files:",
        "write_results: false\nfiles:",
    );
    std::fs::rename(lamp.join("storm.md"), lamp.join("storms.md")).unwrap();
    let r = tyr(&boat, &["check"]);
    assert!(r.stdout.contains("[unknown-key]"), "{}", r.stdout);
    assert!(!r.stdout.contains("rows stay"), "{}", r.stdout);
}
