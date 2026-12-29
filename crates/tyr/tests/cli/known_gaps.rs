//! `tyr known-gaps`, and the known gaps in the text of the other commands (ADR 0065).

use super::*;

const FILE: &str = "tyr-known-gaps.yaml";

/// The id of item `n`.
fn id(n: usize) -> String {
    format!("{n:08}-0000-4000-8000-000000000000")
}

fn verifies(n: usize) -> String {
    format!("<tyr-link type=\"verifies\" target=\"{}\"/>\n", id(n))
}

fn item(n: usize, ty: &str, inside: &str) -> String {
    format!(
        "<tyr-item id=\"{}\" type=\"{ty}\">\n\n### Lamp {n}\n\nText.\n\n{inside}</tyr-item>\n\n",
        id(n)
    )
}

/// Three requirements of which the first has a test, and the second no owner.
fn project() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    let model = concat!(
        "id: t/lamp\nfiles:\n  - {name: markdown, tags: hidden}\nitems:\n  - name: req\n    fields:\n",
        "      - {name: key, type: string, unique: true}\n",
        "      - {name: owner, type: string, required: true}\n  - name: test\n",
        "links:\n  - {name: verifies, from: test, to: req, require_incoming: warn}\n",
    );
    write_file(d.path(), "tyr-model.yaml", model);
    let field = |name: &str, v: &str| format!("<tyr-field name=\"{name}\">{v}</tyr-field>\n");
    let owned = |n: usize| field("key", &format!("L-{n}")) + &field("owner", "ann");
    let a = item(1, "req", &owned(1)) + &item(2, "req", &field("key", "L-2"));
    write_file(d.path(), "a.md", &a);
    write_file(d.path(), "b.md", &item(3, "req", &owned(3)));
    write_file(d.path(), "t.md", &item(11, "test", &verifies(1)));
    d
}

fn list(d: &tempfile::TempDir) -> String {
    std::fs::read_to_string(d.path().join(FILE)).unwrap()
}

fn last(r: &Run) -> &str {
    r.stdout.trim_end().lines().last().unwrap()
}

/// <tyr-item id="1ab06a1c-9e1d-4c55-8f7e-3d1f7a2b6c12" type="integrationtest">
/// `known-gaps --add` takes today's gaps of the rules and fields it names, those of the items
/// and paths given, writes them with their reason and tells how many; without a name it
/// lists what there is, without a reason, with an unknown one or on a list with a mistake it
/// writes nothing, and `--check` neither. What is listed already stays as it is and is
/// counted, and the same reason joins its entry. Every other byte stays.
/// <tyr-link type="verifies" target="e901bcb1-be1e-4b07-93c9-62fe693cefc2"></tyr-link>
/// </tyr-item>
#[test]
fn gaps_are_accepted_by_name() {
    let d = project();
    let run = |args: &[&str]| tyr(d.path(), args);
    let refused = |args: &[&str], says: &[&str]| {
        let r = run(args);
        assert_eq!(r.code, 2, "{}", r.stdout);
        for s in says {
            assert!(r.stderr.contains(s), "{s}: {}", r.stderr);
        }
    };
    let rule = "'incoming verifies from test'";
    let all = [
        "`--rule verifies`: 2 without 'incoming verifies from test'",
        "`--field owner`: 1 without",
    ];
    refused(&["known-gaps", "--add", "--reason", "x"], &all);
    refused(
        &["known-gaps", "--add", "--rule", "verifies"],
        &["--reason TEXT"],
    );
    refused(
        &[
            "known-gaps",
            "--add",
            "--rule",
            "verifies",
            "--reason",
            "a\nb",
        ],
        &["one line"],
    );
    refused(
        &["known-gaps", "--add", "--rule", "covers", "--reason", "x"],
        &["covers", "verifies"],
    );
    refused(
        &["known-gaps", "--add", "--field", "key", "--reason", "x"],
        &["'key'", "requires: owner"],
    );
    refused(&["known-gaps", "--reason", "x"], &["--add"]);
    let look = run(&[
        "known-gaps",
        "--add",
        "--rule",
        "verifies",
        "--reason",
        "Later.",
        "--check",
    ]);
    assert!(
        look.stdout
            .contains(&format!("would add: 2 known gaps of {rule} to {FILE}")),
        "{}",
        look.stdout
    );
    refused(
        &[
            "--readonly",
            "known-gaps",
            "--add",
            "--rule",
            "verifies",
            "--reason",
            "x",
        ],
        &["readonly"],
    );
    assert!(!d.path().join(FILE).exists());

    let r = run(&[
        "known-gaps",
        "--add",
        "--rule",
        "verifies",
        "--reason",
        "Later: soon",
        "b.md",
    ]);
    assert_eq!(last(&r), format!("added: 1 known gap of {rule} to {FILE}"));
    let head = "# Known gaps: accepted with a reason, counted by `tyr coverage`. Any other gap fails the check.\n\
                # Add with `tyr known-gaps --add`; `tyr check --fix` takes out those that are closed.\n";
    let three = format!(
        "{head}gaps:\n  - missing: incoming verifies from test\n    reason: \"Later: soon\"\n    items:\n      - {}  # L-3\n",
        id(3)
    );
    assert_eq!(list(&d), three);
    // By hand since: kept as written.
    let mine = three
        .replace("  # L-3", " # mine")
        .replace("gaps:\n", "gaps: # ours\n\n")
        + "\n# End.\n";
    write_file(d.path(), FILE, &mine);
    let r = run(&[
        "known-gaps",
        "--add",
        "--rule",
        "verifies",
        "--reason",
        "Later: soon",
    ]);
    assert!(r.stdout.contains("added: 1 known gap of"), "{}", r.stdout);
    assert!(r.stdout.contains("on the list already: 1"), "{}", r.stdout);
    let joined = mine.replace(" # mine\n", &format!(" # mine\n      - {}  # L-2\n", id(2)));
    assert_eq!(list(&d), joined);
    let r = run(&[
        "known-gaps",
        "--add",
        "--field",
        "owner",
        "--reason",
        "Asked since 1.2.",
        "L-2",
        "L-3",
    ]);
    assert_eq!(
        last(&r),
        format!("added: 1 known gap of 'field owner' to {FILE}")
    );
    let owner = format!(
        "  - missing: field owner\n    reason: Asked since 1.2.\n    items:\n      - {}  # L-2\n",
        id(2)
    );
    assert_eq!(list(&d), joined + &owner);
    let r = run(&[
        "known-gaps",
        "--add",
        "--field",
        "owner",
        "--rule",
        "verifies",
        "--reason",
        "Other.",
    ]);
    assert!(
        r.stdout.contains("nothing to add") && r.stdout.contains("already: 3"),
        "{}",
        r.stdout
    );
    let r = run(&["check", "--strict"]);
    assert_eq!(r.code, 0, "{}", r.stdout);

    // An item without an id cannot be listed; nor is a list with a mistake added to.
    write_file(
        d.path(),
        "c.md",
        "<tyr-item type=\"req\" key=\"L-9\">\nText.\n</tyr-item>\n",
    );
    refused(
        &["known-gaps", "--add", "--rule", "verifies", "--reason", "x"],
        &["c.md:1 has no id", "`tyr check --fix`"],
    );
    let bad = list(&d) + "  - x\n";
    write_file(d.path(), FILE, &bad);
    refused(
        &[
            "known-gaps",
            "--add",
            "--rule",
            "verifies",
            "--reason",
            "x",
            "L-3",
        ],
        &[FILE, "is right"],
    );
    refused(&["known-gaps", "--strict"], &[FILE, "is right"]);
    assert_eq!(list(&d), bad);
}

/// <tyr-item id="2bc06a1c-9e1d-4c55-8f7e-3d1f7a2b6c13" type="integrationtest">
/// `known-gaps` lists the gaps by reason, narrowed by rule, field, item and path, and with
/// `--strict` exits with 1 while the list names any of them, also one that is no open gap.
/// `check`, `coverage` and `info` count them, `coverage` never says covered of them, and
/// `check --fix` takes the closed ones off; the write that closes one says so.
/// <tyr-link type="verifies" target="e901bcb1-be1e-4b07-93c9-62fe693cefc2"></tyr-link>
/// <tyr-link type="verifies" target="af833a13-8d86-4f46-9dfc-3b8752711e00"></tyr-link>
/// <tyr-link type="verifies" target="dcc7d53c-fd02-4c70-8100-3e1dfedd5f04"></tyr-link>
/// </tyr-item>
#[test]
fn known_gaps_are_counted_in_every_text() {
    let d = project();
    let run = |args: &[&str]| tyr(d.path(), args);
    let r = run(&["known-gaps", "--strict"]);
    assert_eq!((r.code, r.stdout.as_str()), (0, "no known gaps\n"));
    let r = run(&[
        "known-gaps",
        "--add",
        "--rule",
        "verifies",
        "--reason",
        "Tests follow.",
        "L-2",
    ]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let one = run(&["coverage"]);
    assert!(
        one.stdout
            .contains("needs a verifies link from test: 1/3 (33%), 1 known gap (wanted)"),
        "{}",
        one.stdout
    );
    assert!(one.stdout.contains("    missing: L-3 "), "{}", one.stdout);
    assert!(!one.stdout.contains("    missing: L-2 "), "{}", one.stdout);
    assert!(
        one.stdout
            .contains("    known gaps, 1 item: Tests follow.\n      L-2\n"),
        "{}",
        one.stdout
    );
    assert_eq!(
        last(&one),
        "gaps: 1 rule, 0 met; 2 missing links, 1 of them known"
    );
    assert_eq!(run(&["coverage", "--strict"]).code, 1);
    assert_eq!(run(&["check", "--strict"]).code, 1);

    run(&[
        "known-gaps",
        "--add",
        "--rule",
        "verifies",
        "--reason",
        "Never.",
    ]);
    run(&[
        "known-gaps",
        "--add",
        "--field",
        "owner",
        "--reason",
        "New.",
    ]);
    let r = run(&["coverage", "--strict"]);
    assert_eq!(
        (r.code, last(&r)),
        (0, "known gaps: 1 rule, 0 met; 2 missing links, all known")
    );
    let r = run(&["coverage", "b.md"]);
    assert_eq!(last(&r), "known gaps: 1 rule, 0 met; 1 missing link, known");
    let r = run(&["check"]);
    let lines: Vec<&str> = r.stdout.lines().collect();
    assert_eq!(
        lines,
        [
            "known gaps: 1 without 'incoming verifies from test': Tests follow.",
            "known gaps: 1 without 'incoming verifies from test': Never.",
            "known gaps: 1 without 'field owner': New.",
            "ok: 4 items, 1 link in 5 files; 0 errors, 0 warnings, 3 known gaps",
        ]
    );
    let r = run(&["info"]);
    assert!(
        r.stdout.contains("1 of 3 req has a test, 2 known gaps"),
        "{}",
        r.stdout
    );
    assert!(
        r.stdout
            .contains("0 errors, 0 warnings, 1 known gap in required fields"),
        "{}",
        r.stdout
    );

    let strict = |args: &[&str]| {
        let r = run(&[&["known-gaps", "--strict"], args].concat());
        (r.code, last(&r).to_string())
    };
    assert_eq!(strict(&[]), (1, "3 known gaps".into()));
    assert_eq!(strict(&["--rule", "verifies"]), (1, "2 known gaps".into()));
    assert_eq!(
        strict(&["--field", "owner", "b.md"]),
        (0, "no known gaps".into())
    );
    assert_eq!(strict(&["L-1"]), (0, "no known gaps".into()));
    let r = run(&["known-gaps", "L-2"]);
    assert_eq!(
        r.stdout.lines().next(),
        Some("1 item without 'incoming verifies from test': Tests follow.")
    );
    let v = tyr(d.path(), &["known-gaps", "--format", "json"]).json();
    assert_eq!(
        (
            v["count"].as_u64(),
            v["known_gaps"][1]["items"][0]["key"].as_str()
        ),
        (Some(3), Some("L-3"))
    );

    // Closed by a write, which says so; the line is still on the list until it is fixed.
    let r = run(&["link", &id(11), "verifies", "L-3"]);
    assert!(
        r.stdout
            .contains("1 known gap is out of date (`tyr check --fix`)"),
        "{}",
        r.stdout
    );
    assert_eq!(strict(&["L-3"]).0, 1);
    let r = run(&["check", "--strict"]);
    assert_eq!(r.code, 1);
    assert!(
        r.stdout.contains("warning[stale-known-gap]"),
        "{}",
        r.stdout
    );
    let r = run(&["check", "--fix"]);
    assert!(
        r.stdout
            .starts_with(&format!("{FILE}: took 1 closed gap off the list\n")),
        "{}",
        r.stdout
    );
    assert_eq!(run(&["check", "--strict"]).code, 0);
    assert_eq!(strict(&["L-3"]), (0, "no known gaps".into()));
    // Opened again: not forgiven.
    run(&["unlink", &id(11), "verifies", "L-3"]);
    let r = run(&["check", "--strict"]);
    assert_eq!(r.code, 1);
    assert!(
        r.stdout.contains("[missing-incoming-link]: L-3"),
        "{}",
        r.stdout
    );
}

/// <tyr-item id="3cd06a1c-9e1d-4c55-8f7e-3d1f7a2b6c14" type="integrationtest">
/// No command that writes items or text writes the list of known gaps, there or not, by its
/// name in any case: only `known-gaps --add` and `check --fix` do. Two that add at once
/// both have their gaps on it.
/// <tyr-link type="verifies" target="e901bcb1-be1e-4b07-93c9-62fe693cefc2"></tyr-link>
/// </tyr-item>
#[test]
fn nothing_else_writes_the_list() {
    let d = project();
    let refused = |args: &[&str]| {
        let before = std::fs::read(d.path().join(FILE)).ok();
        let r = tyr(d.path(), args);
        assert_ne!(r.code, 0, "{args:?}: {}", r.stdout);
        assert_eq!(std::fs::read(d.path().join(FILE)).ok(), before);
    };
    let model = std::fs::read_to_string(d.path().join("tyr-model.yaml")).unwrap();
    let as_text = model.replace("tags: hidden}", "tags: hidden, extensions: [md, yaml]}");
    for there in [false, true] {
        for file in [FILE, "TYR-KNOWN-GAPS.YAML", "./tyr-known-gaps.yaml"] {
            let text = "  - missing: field owner";
            refused(&[
                "create", "req", file, "--title", "T", "--text", text, "-f", "owner=x",
            ]);
            refused(&["move", "L-3", "--to", file]);
            write_file(d.path(), "tyr-model.yaml", &as_text);
            refused(&["doc", file, "--add", "--with", "gaps:"]);
            refused(&[
                "create", "req", file, "--title", "T", "--text", text, "-f", "owner=x",
            ]);
            write_file(d.path(), "tyr-model.yaml", &model);
        }
        if !there {
            assert!(!d.path().join(FILE).exists());
            std::thread::scope(|s| {
                let add = |n: &'static str| {
                    let at = d.path();
                    s.spawn(move || {
                        tyr(
                            at,
                            &[
                                "known-gaps",
                                "--add",
                                "--rule",
                                "verifies",
                                "--reason",
                                "R.",
                                n,
                            ],
                        )
                    })
                };
                let (a, b) = (add("L-2"), add("L-3"));
                assert_eq!((a.join().unwrap().code, b.join().unwrap().code), (0, 0));
            });
            assert!(list(&d).contains("# L-2") && list(&d).contains("# L-3"));
        }
    }
    refused(&["doc", FILE, "--replace", "L-2", "--with", "L-1"]);
}
