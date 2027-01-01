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
/// queries sound: `events --strict` passes and leaves out what is not ordered, without a
/// warning. So it does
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
/// since is not called gone. With `write_results: false` the rows wait as well while the
/// product has no such document.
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
    assert!(r.stdout.contains("rows stay"), "{}", r.stdout);
    let written = read(&boat, "scope.md");
    assert!(written.contains("| [L-4]"), "{written}");
    tyr(&boat, &["check", "--fix"]);
    assert_eq!(read(&boat, "scope.md"), written);
}

/// <tyr-item id="0c4e7a93-5d18-4b26-9f6a-2e81c7d3b05f" type="integrationtest">
/// A selection item that is not read itself is not taken for no selection: its tag is misspelt,
/// cut short or has a broken quote, stands in an item before it that is not closed, has no type
/// or one the model has not, or its file is not UTF-8, holds a merge conflict or a code fence
/// that is never closed. `events` fails without `--strict`, at the place, and leaves nothing out;
/// `list` refuses a query by the selection, `check` gives no `no-selection`, and `check --fix`
/// leaves the rows, also of a document the product renamed meanwhile. The same mistakes in
/// another item say nothing of the selection, nor does one in a selection item that is obsolete.
/// <tyr-link type="verifies" target="eeff6881-84dc-40f4-99e1-336ee13d4cc5"></tyr-link>
/// <tyr-link type="verifies" target="1a733861-d0f6-4399-8c09-bbd3fdc0cf65"></tyr-link>
/// </tyr-item>
#[test]
fn a_selection_item_that_is_not_read() {
    type Way = (&'static str, usize, fn(&str) -> Vec<u8>);
    let ways: [Way; 11] = [
        ("misspelt", 1, |t| {
            t.replacen("<tyr-item", "<tyr-itme", 1).into()
        }),
        ("underscore", 1, |t| {
            t.replacen("<tyr-item", "<tyr_item", 1).into()
        }),
        ("cut short", 1, |t| t.replacen("\">\n", "\"\n", 1).into()),
        ("broken quote", 1, |t| {
            t.replacen("type=\"", "type=", 1).into()
        }),
        ("nested", 5, |t| {
            let open = format!(
                "<tyr-item id=\"{}\" type=\"need\">\nOpen.\n\n\n",
                id('d', 1)
            );
            (open + t).into()
        }),
        ("no such type", 1, |t| {
            t.replace("\"scope\"", "\"scpoe\"")
                .replace("\"need\"", "\"nede\"")
                .into()
        }),
        ("no type", 1, |t| {
            t.replace("type=\"scope\" ", "")
                .replace("type=\"need\" ", "typ=\"need\" ")
                .into()
        }),
        ("latin 1", 1, |t| {
            let mut b = t.as_bytes().to_vec();
            b.splice(0..0, *b"\xe5 ");
            b
        }),
        ("utf-16", 1, |t| {
            let units = std::iter::once(0xfeff).chain(t.encode_utf16());
            units.flat_map(u16::to_le_bytes).collect()
        }),
        ("conflict", 1, |t| {
            format!("<<<<<<< HEAD\nOne.\n=======\nTwo.\n>>>>>>> b\n\n{t}").into()
        }),
        ("fence", 1, |t| format!("```text\nOpen.\n\n{t}").into()),
    ];
    for (way, line, spoil) in ways {
        // Not of the selection: the same in a need.
        let (_d, lamp, boat) = pair(&[LIGHT, STORM]);
        let need = read(&boat, "needs.md");
        std::fs::write(boat.join("needs.md"), spoil(&need)).unwrap();
        let (code, _, said) = judged(&boat, &[]);
        // (Nothing says of an item without a type that it is a need.)
        let any = usize::from(way == "no type");
        assert_eq!(
            said.matches("is not known, so the rules").count(),
            any,
            "{way}: {said}"
        );
        assert_eq!(code, any as i32, "{way}: {said}");
        write_file(&boat, "needs.md", &need);

        let sound = read(&boat, "scope.md");
        let obsolete = sound.replace("type=\"scope\"", "type=\"scope\" obsolete=\"true\"");
        std::fs::write(boat.join("scope.md"), spoil(&obsolete)).unwrap();
        if !["no type", "conflict"].contains(&way) {
            let said = judged(&boat, &[]).2;
            assert!(
                !said.contains("is not known, so the rules"),
                "{way}: {said}"
            );
        }

        let spoiled = spoil(&sound);
        std::fs::write(boat.join("scope.md"), &spoiled).unwrap();
        for renamed in [false, true] {
            if renamed {
                std::fs::rename(lamp.join("storm.md"), lamp.join("storms.md")).unwrap();
            }
            let r = tyr(&boat, &["check", "--fix"]);
            assert_eq!(r.code, 1, "{way}: {}{}", r.stdout, r.stderr);
            assert!(!r.stdout.contains("no-selection"), "{way}: {}", r.stdout);
            assert!(!r.stdout.contains("[stale-"), "{way}: {}", r.stdout);
            assert_eq!(
                std::fs::read(boat.join("scope.md")).unwrap(),
                spoiled,
                "{way}"
            );
            let (code, none, said) = judged(&boat, &[]);
            assert!(code == 1 && none, "{way}: {said}");
            let at = format!("scope.md:{line}:");
            let told: Vec<&str> = (said.lines())
                .filter(|l| l.contains("error[invalid-query]"))
                .collect();
            assert!(told.len() == 1 && told[0].starts_with(&at), "{way}: {said}");
            let what = "his may be an item of type 'scope': what the project selects is not known";
            assert!(told[0].contains(what), "{way}: {said}");
            assert!(!said.contains("no-selection"), "{way}: {said}");
        }
        let query = ["--project", "demo/lamp", "-q", "!selected(\"scope\")"];
        let r = tyr(&boat, &[&["list"], &query[..]].concat());
        assert_eq!(r.code, 2, "{way}: {}", r.stdout);
        assert!(
            r.stderr
                .contains("the selection is not known (type 'scope'): "),
            "{}",
            r.stderr
        );
    }
}

/// <tyr-item id="d7b1f5e8-3a60-4c94-8b2d-96f04e5a1c7b" type="integrationtest" runs_on="linux, macos">
/// A file that may not be read may hold the selection: `events` fails and leaves nothing out.
/// One of a type that no selection stands in says nothing of it.
/// <tyr-link type="verifies" target="eeff6881-84dc-40f4-99e1-336ee13d4cc5"></tyr-link>
/// </tyr-item>
#[cfg(unix)]
#[test]
fn a_selection_in_a_file_that_may_not_be_read() {
    use std::os::unix::fs::PermissionsExt;
    let (_d, _lamp, boat) = pair(&[LIGHT, STORM]);
    let hide = |rel: &str, mode| {
        let p = std::fs::Permissions::from_mode(mode);
        std::fs::set_permissions(boat.join(rel), p).unwrap();
    };
    change(
        &boat,
        "tyr-model.yaml",
        "tags: hidden}",
        "tags: hidden}\n  - {name: python, extensions: [py], syntax: python}",
    );
    change(
        &boat,
        "tyr-model.yaml",
        "selection: true",
        "selection: true\n    files: [markdown]",
    );
    write_file(&boat, "tool.py", "# Nothing.\n");
    hide("tool.py", 0o000);
    if std::fs::read(boat.join("tool.py")).is_ok() {
        return; // As root every file is read.
    }
    let (code, none, said) = judged(&boat, &[]);
    assert!(code == 0 && none, "{said}");
    hide("scope.md", 0o000);
    let (code, none, said) = judged(&boat, &[]);
    assert!(code == 1 && none, "{said}");
    assert!(
        said.contains("scope.md:1:1: error[invalid-query]: cannot read file: "),
        "{said}"
    );
    hide("scope.md", 0o644);
}

/// <tyr-item id="92e6a0c4-7f3b-4d15-a8e1-4b5c0d7f9e26" type="integrationtest">
/// A rule that reads a selection type of which no item is in force is a `no-selection` warning
/// in `check` and in `events`, once for a type that several rules read, naming the item that is
/// obsolete: `--strict` fails in both. With a second item in force there is none, nor in a
/// project whose rules read no selection, or that has no rule.
/// <tyr-link type="verifies" target="d757a4fc-09fe-4c73-941a-ce82f29269e6"></tyr-link>
/// </tyr-item>
#[test]
fn no_selection_in_force() {
    let said = |boat: &Path| {
        let r = tyr(boat, &["check", "--strict"]);
        let (code, _, events) = judged(boat, &["--strict"]);
        ((r.code, r.stdout), (code, events))
    };
    let warned = |boat: &Path, what: &str| {
        let (check, events) = said(boat);
        for (code, out) in [check, events] {
            assert_eq!(code, 1, "{out}");
            assert_eq!(
                out.matches("tyr-model.yaml:1:1: warning[no-selection]")
                    .count(),
                1,
                "{out}"
            );
            assert!(out.contains(what), "{out}");
        }
        let (code, _, out) = judged(boat, &[]);
        assert!(code == 0 && out.contains("out of scope (a)  L-3 "), "{out}");
    };
    let (_d, _lamp, boat) = pair(&[LIGHT]);
    let scope = read(&boat, "scope.md");
    let r = tyr(&boat, &["obsolete", "SCOPE-1"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    warned(
        &boat,
        "events 'result': out_of_scope (a): no item of type 'scope' is in force (SCOPE-1 is obsolete), so selected(\"scope\") is true of nothing",
    );
    let gone = read(&boat, "scope.md");
    let two = "ordered.\n      - items: 'type == \"req\" && obsolete && !selected(\"scope\")'\n        reason: Never.";
    let model = read(&boat, "tyr-model.yaml");
    write_file(
        &boat,
        "tyr-model.yaml",
        &model.replace("not order it.", two),
    );
    warned(&boat, "out_of_scope (a) and 1 more rule: no item");
    write_file(&boat, "tyr-model.yaml", &model);

    // A second item in force.
    let second = scope
        .replace(&id('c', 1), &id('c', 3))
        .replace("SCOPE-1", "SCOPE-2");
    write_file(&boat, "more.md", &second);
    let (check, events) = said(&boat);
    assert_eq!((check.0, events.0), (0, 0), "{}{}", check.1, events.1);
    std::fs::remove_file(boat.join("more.md")).unwrap();

    std::fs::remove_file(boat.join("scope.md")).unwrap();
    warned(&boat, "is in force, so selected(");

    // Nothing reads it.
    write_file(&boat, "scope.md", &gone);
    write_file(
        &boat,
        "tyr-model.yaml",
        &model.replace(" && !selected(\"scope\")", " && obsolete"),
    );
    let (check, events) = said(&boat);
    assert_eq!(check.0, 0, "{}", check.1);
    assert!(!events.1.contains("no-selection"), "{}", events.1);
    let (head, _) = model.split_once("    out_of_scope:").unwrap();
    write_file(&boat, "tyr-model.yaml", head);
    let (check, events) = said(&boat);
    assert_eq!(check.0, 0, "{}", check.1);
    assert!(!events.1.contains("no-selection"), "{}", events.1);
}

/// <tyr-item id="b85d3f17-c9e2-46a0-9d74-1f6e8a2b5c03" type="integrationtest">
/// A selection in force whose queries are sound and find nothing is a note in `check` and
/// `events`, naming how many queries over which project, and `--strict` passes in both; not
/// where one of its queries finds something, where a query names a file that is gone or the
/// product is not there, which is told itself, in an item without a query, nor in a project
/// without a rule that reads it.
/// <tyr-link type="verifies" target="d757a4fc-09fe-4c73-941a-ce82f29269e6"></tyr-link>
/// </tyr-item>
#[test]
fn a_selection_that_finds_nothing_is_noted() {
    let note = "note: SCOPE-1 selects nothing: ";
    let (_d, lamp, boat) = pair(&[LIGHT, STORM]);
    let noted = |what: Option<&str>, codes: (i32, i32)| {
        let r = tyr(&boat, &["check", "--strict"]);
        let (code, _, events) = judged(&boat, &["--strict"]);
        assert_eq!((r.code, code), codes, "{}{events}", r.stdout);
        for out in [r.stdout, events] {
            assert_eq!(out.contains(note), what.is_some(), "{out}");
            assert!(what.is_none_or(|w| out.contains(w)), "{out}");
        }
    };
    let light = r#"q='type == "req" && doc.key == "light.md""#;
    let none = light.replace("light.md\"", "light.md\" && \"storm\" in variants");
    change(&lamp, "storm.md", " variants=\"storm\"", "");
    tyr(&boat, &["check", "--fix"]);
    noted(None, (0, 0));
    change(&boat, "scope.md", light, &none);
    tyr(&boat, &["check", "--fix"]);
    let words =
        "its 2 queries over demo/lamp find no item. Right only if this project uses nothing of it";
    noted(Some(words), (0, 0));
    let r = tyr(&boat, &["check", "needs.md"]);
    assert!(!r.stdout.contains(note), "{}", r.stdout);
    let both = read(&boat, "scope.md");
    change(&boat, "scope.md", &format!("{STORM}\n"), "");
    noted(Some("its query over demo/lamp finds no item"), (0, 0));

    // Told by itself, or nothing asked.
    write_file(&boat, "scope.md", &both.replace("storm.md", "gale.md"));
    noted(None, (1, 1));
    let (head, _) = both.split_once("\n<tyr-table").unwrap();
    write_file(
        &boat,
        "scope.md",
        &format!("{head}\nNothing of the lamp.\n</tyr-item>\n"),
    );
    noted(None, (0, 0));
    write_file(&boat, "scope.md", &both);
    std::fs::rename(&lamp, lamp.with_extension("away")).unwrap();
    noted(None, (1, 1));
    std::fs::rename(lamp.with_extension("away"), &lamp).unwrap();
    noted(Some(words), (0, 0));
    change(
        &boat,
        "tyr-model.yaml",
        " && !selected(\"scope\")",
        " && title == \"Flash.\"",
    );
    noted(None, (0, 0));
}

/// <tyr-item id="3e9c5a71-60d4-4f8b-b2a7-c4d8e1f60b95" type="integrationtest">
/// A link to an item of the product that no selection includes is told also where nothing of its
/// type is selected: a query of the selection asks for the type, or the rule that reads the
/// selection names it. A link to a type that neither names, such as a hazard or a test, is not,
/// nor one that a query only leaves out (`type != "hazard"`), nor any while the selection is
/// obsolete.
/// <tyr-link type="verifies" target="9c6bc14c-508e-48d9-9840-5c5ab0839ffe"></tyr-link>
/// </tyr-item>
#[test]
fn links_to_a_type_of_which_nothing_is_selected() {
    let (_d, lamp, boat) = pair(&[STORM]);
    change(
        &lamp,
        "tyr-model.yaml",
        "  - name: test",
        "  - name: hazard\n  - name: test",
    );
    let hazard = format!(
        "<tyr-item id=\"{}\" type=\"hazard\">\nDark.\n</tyr-item>\n",
        id('d', 1)
    );
    write_file(&lamp, "hazards.md", &hazard);
    let link = |target: String| {
        format!("<tyr-link type=\"allocates\" project=\"demo/lamp\" target=\"{target}\"/>\n")
    };
    let links = link(id('a', 1)) + &link(id('b', 1)) + &link(id('d', 1));
    change(
        &boat,
        "needs.md",
        "</tyr-item>",
        &format!("{links}</tyr-item>"),
    );
    change(&lamp, "storm.md", " variants=\"storm\"", "");
    tyr(&boat, &["check", "--fix"]);
    let told = |n: usize| {
        let r = tyr(&boat, &["check"]);
        let l1 = "warning[link-outside-selection]: N-1: link 'allocates' to demo/lamp:L-1, which no selection of this project includes (selections from demo/lamp: SCOPE-1); select it in a `scope` item";
        assert_eq!(r.stdout.matches(l1).count(), n, "{}", r.stdout);
        assert_eq!(
            r.stdout.matches("link-outside-selection").count(),
            n,
            "{}",
            r.stdout
        );
    };
    told(1);
    let (scope, model) = (read(&boat, "scope.md"), read(&boat, "tyr-model.yaml"));
    // By the query alone, by the rule alone, by neither.
    write_file(
        &boat,
        "tyr-model.yaml",
        &model.replace("type == \"req\" && !sel", "!sel"),
    );
    told(1);
    write_file(&boat, "scope.md", &scope.replace("type == \"req\" && ", ""));
    told(0);
    write_file(&boat, "tyr-model.yaml", &model);
    told(1);
    write_file(
        &boat,
        "tyr-model.yaml",
        &model.replace("type == \"req\" && !sel", "!sel"),
    );
    let not = scope.replace("type == \"req\"", "type != \"hazard\"");
    write_file(&boat, "scope.md", &not);
    told(0);
    write_file(&boat, "tyr-model.yaml", &model);
    write_file(&boat, "scope.md", &scope);
    told(1);
    tyr(&boat, &["obsolete", "SCOPE-1"]);
    told(0);
}

/// <tyr-item id="8caebdcf-e535-4cdf-8baf-bb58b9c2b2bc" type="integrationtest">
/// A write that changes what a selection item selects names the item with what came and went,
/// and counts only the other tables out of date: `tyr check --fix` would write the new rows
/// unseen. Text written to the selection item itself is told once, and a write that changes no
/// selection says nothing of it, also while one waits to be reviewed.
/// <tyr-link type="verifies" target="a1b83ea4-db0f-47f9-afb2-e1032b3038c9"></tyr-link>
/// </tyr-item>
#[test]
fn a_write_names_what_a_selection_gains_or_loses() {
    let (_d, _lamp, boat) = pair(&[STORM]);
    let model = read(&boat, "tyr-model.yaml");
    let model = model.replace(
        "links:\n",
        "  - name: order\n    fields: [{name: key, type: string, unique: true}]\nlinks:\n  - {name: asks, from: order, to: need}\n",
    );
    write_file(&boat, "tyr-model.yaml", &model);
    let asked = "<tyr-query q='type == \"need\" && linked_from(\"asks\")'/>";
    change(&boat, "scope.md", STORM, asked);
    let table = format!("<tyr-table columns=\"key\">\n{asked}\n</tyr-table>\n");
    write_file(&boat, "notes.md", &table);
    let orders = format!(
        "<tyr-item id=\"{}\" type=\"order\" key=\"ORD-1\">\nSail.\n<tyr-link type=\"asks\" target=\"{}\"/>\n</tyr-item>\n\n<tyr-item id=\"{}\" type=\"need\" key=\"N-8\">\nA mast.\n</tyr-item>\n",
        id('d', 1),
        id('d', 2),
        id('d', 2),
    );
    write_file(&boat, "orders.md", &orders);
    assert_eq!(tyr(&boat, &["check", "--fix"]).code, 0);

    let named = |change: &str| {
        format!(
            "warning[stale-table]: SCOPE-1: its selection changed since it was written ({change}); review it, then `tyr check --fix`"
        )
    };
    let other = "warning[stale-table]: 1 table is out of date (`tyr check --fix`)";
    let r = tyr(&boat, &["obsolete", "ORD-1"]);
    for want in [named("−N-8").as_str(), other] {
        assert_eq!(r.stdout.matches(want).count(), 1, "{want}\n{}", r.stdout);
    }
    // Another write: no news.
    let r = tyr(&boat, &["set", "N-8", "--title", "A tall mast."]);
    assert!(!r.stdout.contains("stale-table"), "{}", r.stdout);
    let r = tyr(&boat, &["obsolete", "--undo", "ORD-1"]);
    assert!(!r.stdout.contains("its selection"), "{}", r.stdout);
    assert_eq!(tyr(&boat, &["check", "--fix"]).code, 0);
    // A list that found nothing, and has no rows to show it.
    let list = "<tyr-item id=\"ID\" type=\"scope\" key=\"SCOPE-2\">\nAs a list.\n\n<tyr-list>\nQUERY\n</tyr-list>\n</tyr-item>\n";
    let list = list.replace("ID", &id('e', 1)).replace("QUERY", asked);
    write_file(&boat, "list.md", &list);
    tyr(&boat, &["obsolete", "ORD-1"]);
    let r = tyr(&boat, &["check", "--fix"]);
    assert!(r.code == 0 && !r.stdout.contains("[stale-"), "{}", r.stdout);
    let r = tyr(&boat, &["obsolete", "--undo", "ORD-1"]);
    let want = "warning[stale-query]: SCOPE-2: its selection changed since it was written (+N-8); review it, then `tyr check --fix`";
    assert_eq!(r.stdout.matches(want).count(), 1, "{}", r.stdout);
    assert_eq!(r.stdout.matches(&named("+N-8")).count(), 1, "{}", r.stdout);
    assert_eq!(tyr(&boat, &["check", "--fix"]).code, 0);
    // The selection item itself.
    let r = tyr(
        &boat,
        &[
            "set",
            "SCOPE-1",
            "--replace",
            "linked_from",
            "--with",
            "!linked_from",
        ],
    );
    let own = named("+N-1, −N-8").replace("SCOPE-1: ", "");
    assert_eq!(r.stdout.matches(&own).count(), 1, "{}", r.stdout);
    assert_eq!(r.stdout.matches("its selection").count(), 1, "{}", r.stdout);
}

/// <tyr-item id="8f3d6b20-4e17-4c95-a1d8-60b2e7f4c9a3" type="integrationtest">
/// `check` names what came into a selection and left it since its rows were written, once for a
/// selection item with several texts, and `check --fix` names what it wrote, also as JSON: of
/// lists as of tables, the first ten items and how many more there are, rows alone where a table
/// has no key column. A title that changed alone, and a table that is no selection's, read as
/// before, and nothing is said once the rows are written.
/// <tyr-link type="verifies" target="c8e4df6c-c4d1-46e9-9835-c02f00b10ec8"></tyr-link>
/// </tyr-item>
#[test]
fn what_came_into_a_selection_is_named() {
    let (_d, lamp, boat) = pair(&[LIGHT, STORM]);
    let list = format!("</tyr-table>\n\n<tyr-list>\n\n{STORM}\n\n</tyr-list>\n");
    change(&boat, "scope.md", "</tyr-table>\n", &list);
    let table = format!("<tyr-table columns=\"key\">\n{STORM}\n</tyr-table>\n");
    write_file(&boat, "notes.md", &table);
    let r = tyr(&boat, &["check", "--fix", "--strict"]);
    assert_eq!(r.code, 0, "{}", r.stdout);
    assert!(!r.stdout.contains("SCOPE-1:"), "{}", r.stdout);

    // A title alone.
    change(&lamp, "storm.md", "Flash.", "Flash at night.");
    let r = tyr(&boat, &["check"]);
    assert!(!r.stdout.contains("its selection"), "{}", r.stdout);
    assert!(r.stdout.contains("[stale-table]"), "{}", r.stdout);
    let r = tyr(&boat, &["check", "--fix"]);
    let said = "scope.md: rewrote the items of 1 query\nscope.md: rewrote the rows of 1 table\n";
    assert!(r.stdout.contains(said), "{}", r.stdout);

    let storm = " variants=\"storm\"";
    let four = req(4, "Withstand rain.", storm);
    write_file(&lamp, "storm.md", &(four.clone() + &req(5, "Honk.", storm)));
    let r = tyr(&boat, &["check"]);
    let said = "its selection changed since it was written (+L-5, −L-3 (no longer there)); review it, then `tyr check --fix`";
    assert_eq!(r.stdout.matches(said).count(), 1, "{}", r.stdout);
    assert_eq!(r.stdout.matches("[stale-").count(), 3, "{}", r.stdout);
    let copy = read(&boat, "scope.md");
    let r = tyr(&boat, &["check", "--fix"]);
    let said = "scope.md: rewrote the items of 1 query\nscope.md: rewrote the rows of 1 table (SCOPE-1: +L-5, −L-3 (no longer there))\n";
    assert!(r.stdout.contains(said), "{}", r.stdout);
    assert!(r.stdout.contains("notes.md: rewrote the rows of 1 table\n"));
    write_file(&boat, "scope.md", &copy);
    let r = tyr(&boat, &["check", "--fix", "--format", "json"]);
    let v: serde_json::Value = serde_json::from_str(&r.stdout).unwrap();
    assert_eq!(
        v["fixed"][0]["selections"],
        serde_json::json!([{"item": "SCOPE-1", "came": ["L-5"], "went": ["L-3 (no longer there)"]}])
    );
    let r = tyr(&boat, &["check", "--fix", "--strict"]);
    assert_eq!((r.code, r.stdout.contains("SCOPE-1:")), (0, false));

    // Many, of which what left is named all the same.
    let many: String = (10..25)
        .map(|n| {
            let id = format!("eeeeeeee-0000-4000-8000-0000000000{n}");
            req(1, "More.", storm)
                .replace(&crate::selections::id('a', 1), &id)
                .replace("L-1", &format!("L-{n}"))
        })
        .collect();
    write_file(&lamp, "storm.md", &(four.clone() + &many));
    let said = "+L-10, +L-11, +L-12, +L-13, +L-14, +L-15, +L-16, +L-17, +L-18, −L-5 (no longer there) and 6 more)";
    let (_, _, events) = judged(&boat, &["--strict"]);
    assert!(events.contains(said), "{events}");
    let r = tyr(&boat, &["check", "--fix"]);
    assert!(
        r.stdout.contains(&format!("(SCOPE-1: {said}\n")),
        "{}",
        r.stdout
    );

    // Beside a table without a key that is current.
    let written = read(&boat, "scope.md");
    let titles = format!(
        "</tyr-table>\n\n<tyr-table columns=\"title\">\n{LIGHT}\n</tyr-table>\n\n<tyr-list>"
    );
    change(&boat, "scope.md", "</tyr-table>\n\n<tyr-list>", &titles);
    tyr(&boat, &["check", "--fix"]);
    write_file(
        &lamp,
        "storm.md",
        &(four.clone() + &many + &req(6, "Hum.", storm)),
    );
    let (_, _, events) = judged(&boat, &["--strict"]);
    assert!(events.contains("written (+L-6): "), "{events}");
    let r = tyr(&boat, &["check", "--fix"]);
    assert!(r.stdout.contains("(SCOPE-1: +L-6)"), "{}", r.stdout);
    write_file(&boat, "scope.md", &written);
    write_file(&lamp, "storm.md", &(four.clone() + &many));

    // Without a key nothing names a row.
    change(
        &boat,
        "scope.md",
        "columns=\"key, title\"",
        "columns=\"title\"",
    );
    let text = read(&boat, "scope.md");
    let (head, rest) = text.split_once("<tyr-list>").unwrap();
    let (_, end) = rest.split_once("</tyr-list>").unwrap();
    write_file(&boat, "scope.md", &format!("{head}{end}"));
    tyr(&boat, &["check", "--fix"]);
    write_file(&lamp, "storm.md", &(four + &req(5, "Honk.", storm)));
    let r = tyr(&boat, &["check", "--fix"]);
    let said = "scope.md: rewrote the rows of 1 table (SCOPE-1: 1 row found that is not written, 15 rows written that are not found now)\n";
    assert!(r.stdout.contains(said), "{}", r.stdout);
}

/// <tyr-item id="1d7a4e95-b80c-4f26-93e1-5a6c2d8b7f04" type="integrationtest">
/// Nothing is said to have come into a selection that is not known, or to have left it, and
/// `check --fix` writes none of its rows, also not those of a sound query beside the one without
/// an answer: they are named together once it is mended. The rows of an ordinary table beside it
/// are written.
/// <tyr-link type="verifies" target="c8e4df6c-c4d1-46e9-9835-c02f00b10ec8"></tyr-link>
/// <tyr-link type="verifies" target="1a733861-d0f6-4399-8c09-bbd3fdc0cf65"></tyr-link>
/// </tyr-item>
#[test]
fn a_selection_not_known_names_no_change() {
    let (_d, lamp, boat) = pair(&[LIGHT]);
    let list = format!("</tyr-table>\n\n<tyr-list>\n\n{STORM}\n\n</tyr-list>\n");
    change(&boat, "scope.md", "</tyr-table>\n", &list);
    let table = format!("<tyr-table columns=\"key\">\n{LIGHT}\n</tyr-table>\n");
    write_file(&boat, "notes.md", &table);
    assert_eq!(tyr(&boat, &["check", "--fix", "--strict"]).code, 0);
    let written = read(&boat, "scope.md");
    let light = req(1, "Shine.", "") + &req(5, "Glow.", "");
    write_file(&lamp, "light.md", &light);
    rename_option(&lamp);
    for fix in [&["check"][..], &["check", "--fix"]] {
        let r = tyr(&boat, fix);
        assert_eq!(r.code, 1, "{}", r.stdout);
        assert!(!r.stdout.contains("its selection changed"), "{}", r.stdout);
        assert!(!r.stdout.contains("SCOPE-1: +"), "{}", r.stdout);
        assert_eq!(read(&boat, "scope.md"), written);
    }
    assert!(read(&boat, "notes.md").contains("| [L-5]"));
    change(&boat, "scope.md", "\"storm\" in", "\"gale\" in");
    let r = tyr(&boat, &["check", "--fix"]);
    let said = "scope.md: rewrote the rows of 1 table (SCOPE-1: +L-5, −L-2 (no longer there))\n";
    assert!(r.stdout.contains(said), "{}", r.stdout);
    assert_eq!(tyr(&boat, &["check", "--strict"]).code, 0);
}

/// <tyr-item id="c52e8f17-3a6d-4b09-8e74-d19f0b5a2c68" type="integrationtest">
/// The rows of a selection item are written whatever `write_results` says, for the model or for
/// the file type, in a table and in a list, so that `check --strict` and `events --strict` fail
/// when the product changed; those of an ordinary item and of a document stay out.
/// <tyr-link type="verifies" target="319f5f52-c081-494c-9458-8eb74bd3c9f2"></tyr-link>
/// </tyr-item>
#[test]
fn the_rows_of_a_selection_are_always_written() {
    for (from, to) in [
        ("files:", "write_results: false\nfiles:"),
        ("tags: hidden}", "tags: hidden, write_results: false}"),
    ] {
        let (_d, lamp, boat) = pair(&[LIGHT, STORM]);
        let list = format!("</tyr-table>\n\n<tyr-list>\n\n{STORM}\n\n</tyr-list>\n");
        change(&boat, "scope.md", "</tyr-table>\n", &list);
        let table = format!("<tyr-table columns=\"key\">\n{STORM}\n</tyr-table>\n");
        write_file(&boat, "notes.md", &table);
        change(
            &boat,
            "needs.md",
            "</tyr-item>",
            &format!("\n{table}</tyr-item>"),
        );
        assert_eq!(tyr(&boat, &["check", "--fix", "--strict"]).code, 0);
        let scope = read(&boat, "scope.md");
        assert!(read(&boat, "needs.md").contains("[L-3]"));
        change(&boat, "tyr-model.yaml", from, to);
        let r = tyr(&boat, &["check", "--fix", "--strict"]);
        assert_eq!(r.code, 0, "{}", r.stdout);
        assert_eq!(read(&boat, "scope.md"), scope);
        assert!(
            scope.contains("| [L-3]") && scope.contains("- [L-3: "),
            "{scope}"
        );
        for other in ["notes.md", "needs.md"] {
            assert!(!read(&boat, other).contains("[L-3]"));
        }
        change(&lamp, "storm.md", "Flash.\n", "Flash.\n\nOften.\n");
        let (_, _, said) = judged(&boat, &["--strict"]);
        assert!(!said.contains("[stale-selection]"), "{said}");
        // All of what is left passes: only the warning keeps the gate red.
        change(
            &lamp,
            "storm.md",
            " key=\"L-3\" variants=\"storm\"",
            " key=\"L-3\"",
        );
        let r = tyr(&boat, &["check", "--strict"]);
        assert_eq!(r.code, 1, "{}", r.stdout);
        assert!(r.stdout.contains("(−L-3)"), "{}", r.stdout);
        let (code, _, said) = judged(&boat, &["--strict"]);
        assert_eq!(code, 1, "{said}");
        assert!(said.contains("[stale-selection]"), "{said}");
    }
}

/// <tyr-item id="94c1e7d8-5b20-4a6f-8d39-f02b6e8a1c57" type="integrationtest">
/// `check` notes a query of a selection that leaves out items without a value though it reads as
/// if it found them, with its line and what takes them in, and no gate fails: not of `==`, nor of
/// one another query of the item finds, of the way out, of a list that is no selection's, of a
/// selection that no rule reads or that is not known. `tyr ref` gives the note with a query it
/// writes into a selection, and none elsewhere.
/// <tyr-link type="verifies" target="c8e4df6c-c4d1-46e9-9835-c02f00b10ec8"></tyr-link>
/// </tyr-item>
#[test]
fn a_query_that_drops_items_without_a_value() {
    let (_d, lamp, boat) = pair(&[LIGHT, STORM]);
    change(
        &lamp,
        "tyr-model.yaml",
        "      - {name: variants,",
        "      - {name: status, type: {type: enum, values: [open, rejected]}}\n      - {name: variants,",
    );
    change(
        &lamp,
        "light.md",
        "key=\"L-1\"",
        "key=\"L-1\" status=\"open\"",
    );
    let not = LIGHT.replace("light.md\"", "light.md\" && status != \"rejected\"");
    let way_out = LIGHT.replace(
        "light.md\"",
        "light.md\" && (!has(fields.status) || status != \"rejected\")",
    );
    let scope = read(&boat, "scope.md");
    let write = |query: &str| {
        write_file(&boat, "scope.md", &scope.replace(LIGHT, query));
        tyr(&boat, &["check", "--fix"]);
    };
    let words = "1 item without a status is not found, though status != \"rejected\" reads as if it was. To take it in: (!has(fields.status) || status != \"rejected\")\n";
    let noted = |want: bool| {
        let r = tyr(&boat, &["check", "--strict"]);
        let note = format!("note: SCOPE-1, line 5: {words}");
        assert_eq!(r.stdout.contains(&note), want, "{}", r.stdout);
        assert_eq!(r.stdout.contains("without a status"), want, "{}", r.stdout);
        r.code
    };
    write_file(
        &boat,
        "notes.md",
        &format!("<tyr-table columns=\"key\">\n{not}\n</tyr-table>\n"),
    );
    write(LIGHT);
    assert_eq!(noted(false), 0);
    write(&not);
    assert_eq!(noted(true), 0);
    let model = read(&boat, "tyr-model.yaml");
    let unread = model.replace(" && !selected(\"scope\")", " && title == \"Flash.\"");
    write_file(&boat, "tyr-model.yaml", &unread);
    assert_eq!(noted(false), 0);
    write_file(&boat, "tyr-model.yaml", &model);
    write(&way_out);
    assert_eq!(noted(false), 0);
    write(&not.replace("!=", "=="));
    assert_eq!(noted(false), 0);
    write(&format!(
        "{not}\n{}",
        LIGHT.replace("light.md\"", "light.md\" && title == \"Dim.\"")
    ));
    assert_eq!(noted(false), 0);
    // Selected by another item of the type.
    write(&not);
    let other = read(&boat, "scope.md")
        .replace(&id('c', 1), &id('c', 3))
        .replace("SCOPE-1", "SCOPE-2")
        .replace(&not, LIGHT);
    write_file(&boat, "other.md", &other);
    tyr(&boat, &["check", "--fix"]);
    assert_eq!(noted(false), 0);
    std::fs::remove_file(boat.join("other.md")).unwrap();
    change(&boat, "scope.md", "\"storm\" in", "\"strom\" in");
    assert_eq!(noted(false), 1);
    let q = not.split_once("q='").unwrap().1.trim_end_matches("'/>");
    let r = tyr(
        &boat,
        &[
            "ref",
            "SCOPE-1",
            "--table",
            "-q",
            q,
            "--query-project",
            "demo/lamp",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(!r.stdout.contains("without a status"), "{}", r.stdout);

    write_file(&boat, "scope.md", &scope.replace(&format!("{LIGHT}\n"), ""));
    let q = not.split_once("q='").unwrap().1.trim_end_matches("'/>");
    let args = |to| {
        [
            "ref",
            to,
            "--table",
            "-q",
            q,
            "--query-project",
            "demo/lamp",
        ]
    };
    let r = tyr(&boat, &args("SCOPE-1"));
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains(&format!("note: {words}")), "{}", r.stdout);
    let r = tyr(&boat, &args("N-1"));
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(!r.stdout.contains("without a status"), "{}", r.stdout);
}
