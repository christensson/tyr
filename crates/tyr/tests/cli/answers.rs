//! Answers that name what was meant: a near key, the command that answers, where a text went.

use super::*;

/// Run tyr in `p` and give what it refuses with, having checked that it refuses.
fn refusal(p: &std::path::Path, args: &[&str]) -> String {
    let r = tyr(p, args);
    assert_eq!(r.code, 2, "{args:?}: {}{}", r.stdout, r.stderr);
    r.stderr
}

/// <tyr-item id="d4f40f0e-e6c0-421e-8a21-ff1102931a19" type="integrationtest">
/// A key in the wrong case, or a letter off, is offered as it is written, also one of
/// another project; a key with another number is not. A query's field likewise.
/// <tyr-link type="verifies" target="a9bdcaae-969d-4d03-a558-f1b07483fdec"></tyr-link>
/// </tyr-item>
#[test]
fn a_near_key_is_offered() {
    let d = examples(&["brake", "brake-customer-reqs"]);
    let p = d.path();
    for (given, want) in [
        ("sw-brk-1", "did you mean 'SW-BRK-1'?"),
        ("SW-BRKE-1", "did you mean 'SW-BRK-1'?"),
        (
            "cus-brk-1",
            "did you mean 'tyr/brake-customer-reqs:CUS-BRK-1'?",
        ),
    ] {
        let e = refusal(p, &["show", given]);
        assert!(e.contains(want), "{given}: {e}");
    }
    let e = refusal(p, &["show", "SW-BRK-7"]);
    assert!(!e.contains("did you mean"), "{e}");
    let e = refusal(p, &["list", "-q", "Asil == 'D'"]);
    assert!(e.contains("did you mean 'asil'?"), "{e}");
}

/// <tyr-item id="bebcb875-90af-4ba7-b778-483fc0f58f65" type="integrationtest">
/// An item or words given where paths are taken, words or a single `=` as a query, and an
/// argument named in an error: each refusal names the command, or the flag, that answers.
/// <tyr-link type="verifies" target="58ff7428-8335-4887-8029-5e37216aa9f4"></tyr-link>
/// </tyr-item>
#[test]
fn a_refusal_names_the_command_that_answers() {
    let d = example();
    let p = d.path();
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    git(p, &["init", "-q"]);
    for (args, want) in [
        (
            vec!["check", "SW-BRK-1"],
            "SW-BRK-1 is an item: `tyr show SW-BRK-1`",
        ),
        (
            vec!["impact", "SW-BRK-1"],
            "`tyr trace SW-BRK-1 --down` shows what a change of it would reach",
        ),
        (
            vec!["list", "pedal press"],
            "to find items by words: `tyr list --search \"pedal press\"`",
        ),
        (
            vec!["list", "-q", "pedal"],
            "to find items by words: `tyr list --search pedal`",
        ),
        (
            vec!["list", "-q", "asil = 'D'"],
            "equality is written `==`, not `=`",
        ),
        (
            vec!["list", "-q", "type == 'sw_req' && has(status)"],
            "whether a field has a value is asked by `has(fields.status)`, not `has(status)`",
        ),
        (
            vec!["list", "-q", "links.exists(l, has(l))"],
            "`has()` takes a field of something, such as `has(fields.status)`",
        ),
        (
            vec![
                "doc",
                "requirements/overview.md",
                "--add",
                "New.",
                "--line",
                "3",
            ],
            "`--line` goes with",
        ),
    ] {
        let e = refusal(p, &args);
        assert!(e.contains(want), "{args:?}: {e}");
    }
    // Words are quoted as a shell reads them, and a near key is offered for an item's log.
    let e = refusal(p, &["list", "--", "-draft"]);
    assert!(e.contains("`tyr list --search=-draft`"), "{e}");
    assert_eq!(tyr(p, &["list", "--search=-draft"]).code, 0);
    let e = refusal(p, &["log", "sw-brk-1"]);
    assert!(e.contains("did you mean 'SW-BRK-1'?"), "{e}");
    let e = refusal(p, &["coverage", "sw-brk-1"]);
    assert!(e.contains("did you mean 'SW-BRK-1'?"), "{e}");
    // A `=` in a value is no slip.
    let e = refusal(p, &["list", "-q", "asil == 'a=b' &&"]);
    assert!(!e.contains("equality"), "{e}");
    // The commands named work.
    for args in [
        &["list", "--search", "pedal press"][..],
        &["trace", "SW-BRK-1", "--down"],
    ] {
        assert_eq!(tyr(p, args).code, 0, "{args:?}");
    }
    // An entry of a list is JSON: its argument keeps its name.
    let r = tyr_stdin(
        p,
        &["doc", "requirements/overview.md", "--from", "-"],
        r#"[{"add": "New.", "line": 3}]"#,
    );
    assert!(r.stderr.contains("`line` goes with"), "{}", r.stderr);
}

/// <tyr-item id="29bfbe11-4c51-4a48-811a-6a54b60f1d95" type="integrationtest">
/// `check --errors` lists no warning, counts them, and exits as `check` does; `--strict`
/// still fails on them.
/// <tyr-link type="verifies" target="2afdc391-9ff5-41ed-8124-4e27388ff5e5"></tyr-link>
/// </tyr-item>
#[test]
fn check_lists_errors_alone() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    write_file(
        p,
        "tyr-model.yaml",
        "items:\n  - {name: req, files: [markdown], fields: [{name: key, type: string, unique: true}]}\n",
    );
    // An empty item is a warning, a link to nothing an error.
    write_file(
        p,
        "r.md",
        "<tyr-item id=\"11111111-0000-4000-8000-000000000001\" type=\"req\">\n\n</tyr-item>\n",
    );
    let all = tyr(p, &["check"]);
    assert!(all.stdout.contains("warning["), "{}", all.stdout);
    let r = tyr(p, &["check", "--errors"]);
    assert_eq!(r.code, all.code);
    assert!(!r.stdout.contains("warning["), "{}", r.stdout);
    assert!(r.stdout.contains("1 warning (not listed)"), "{}", r.stdout);
    assert_eq!(tyr(p, &["check", "--errors", "--strict"]).code, 1);
    let j = tyr(p, &["check", "--errors", "--format", "json"]).json();
    assert_eq!(j["warnings"], 1, "{j}");
    assert_eq!(j["warnings_hidden"], 1, "{j}");
    assert_eq!(j["diagnostics"], json!([]), "{j}");
}

/// <tyr-item id="c4e547b1-9f33-44e6-9286-d7f82d9f7660" type="integrationtest">
/// A link rule whose target type another listed project defines: the refusal names the
/// project and the spelling, which the model then takes.
/// <tyr-link type="verifies" target="7f5d6db4-29f2-4c76-9086-19e8b0bea757"></tyr-link>
/// </tyr-item>
#[test]
fn a_type_of_another_project_is_named() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let types = |name: &str| format!("items:\n  - {{name: {name}, files: [markdown]}}\n");
    write_file(
        p,
        "rules/tyr-model.yaml",
        &format!("id: demo/rules\n{}", types("rule")),
    );
    let model = |to: &str| {
        format!(
            "id: demo/app\nexternals:\n  - {{id: demo/rules, path: ../rules}}\n{}links:\n  - {{name: follows, from: req, to: \"{to}\"}}\n",
            types("req")
        )
    };
    write_file(p, "app/tyr-model.yaml", &model("rule"));
    let app = p.join("app");
    let e = refusal(&app, &["model"]);
    assert!(
        e.contains(
            "unknown item type 'rule'; project 'demo/rules' has it: write \"demo/rules:rule\""
        ),
        "{e}"
    );
    write_file(p, "app/tyr-model.yaml", &model("demo/rules:rule"));
    assert_eq!(tyr(&app, &["model"]).code, 0);
    write_file(p, "app/tyr-model.yaml", &model("nothing"));
    let e = refusal(&app, &["model"]);
    assert!(!e.contains("has it"), "{e}");
}

/// <tyr-item id="c12e2e31-080e-4538-a02e-c698efafed1f" type="integrationtest">
/// A reference to an item of another project, written without the project: `check` names
/// the project and the attribute.
/// <tyr-link type="verifies" target="cea337a6-7328-431c-bf64-ebdfcdf5669f"></tyr-link>
/// </tyr-item>
#[test]
fn a_reference_without_its_project_names_it() {
    let d = examples(&["brake", "brake-customer-reqs"]);
    let p = d.path();
    let id = tyr(
        &d.top().join("brake-customer-reqs"),
        &["list", "--select", "id", "--limit", "1", "--format", "json"],
    )
    .json()["rows"][0][0]
        .as_str()
        .unwrap()
        .to_string();
    let doc = read(p, "requirements/overview.md");
    write_file(
        p,
        "requirements/overview.md",
        &format!("{doc}\nSee <tyr-ref target=\"{id}\">it</tyr-ref>.\n"),
    );
    let r = tyr(p, &["check"]);
    assert_eq!(r.code, 1);
    assert!(
        r.stdout.contains("which this project does not have but tyr/brake-customer-reqs does: add project=\"tyr/brake-customer-reqs\" to its tag"),
        "{}",
        r.stdout
    );
}

/// <tyr-item id="9ebebb2b-974c-4095-ae64-c9f71479d894" type="integrationtest">
/// A link given without its type that only a type open to all allows, where a type for
/// these two goes the other way: the answer gives both commands, which work as given.
/// <tyr-link type="verifies" target="c7ab9d72-972f-488a-b2bc-35b118410c74"></tyr-link>
/// </tyr-item>
#[test]
fn a_link_the_other_way_round_is_hinted() {
    let d = example();
    let p = d.path();
    let j = tyr(p, &["link", "SW-BRK-2", "1cb97a70", "--format", "json"]).json();
    let hint = j["hint"].as_str().unwrap_or_default().to_string();
    assert!(hint.contains("'verifies' goes the other way"), "{j}");
    let commands: Vec<Vec<&str>> = (hint.split('`').skip(1).step_by(2))
        .filter_map(|c| c.strip_prefix("tyr ").map(|c| c.split(' ').collect()))
        .collect();
    assert_eq!(commands.len(), 2, "{hint}");
    for c in &commands {
        let r = tyr(p, c);
        assert_eq!(r.code, 0, "{c:?}: {}", r.stderr);
    }
    let shown = tyr(p, &["show", "SW-BRK-2"]).stdout;
    assert!(!shown.contains("relates →"), "{shown}");
    // Asked for by name, it is what was meant.
    let j = tyr(
        p,
        &[
            "link", "SW-BRK-2", "relates", "1cb97a70", "--format", "json",
        ],
    )
    .json();
    assert!(j.get("hint").is_none(), "{j}");
}

/// <tyr-item id="2a387d1e-a673-4801-8bb4-d26abb661e7f" type="integrationtest">
/// Where text added to a document stands is said, and where a moved chapter does, where it
/// was and at which level; it is the title of a new file, and back beside a heading the
/// document has its bytes again. Text added under a heading stands after its own text.
/// <tyr-link type="verifies" target="6d14081b-caec-4ea3-b2c8-ed3a6ce15e1d"></tyr-link>
/// <tyr-link type="verifies" target="0b7cc107-2d39-4abb-999d-6d82cc370fbc"></tyr-link>
/// </tyr-item>
#[test]
fn where_a_documents_text_went() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    write_file(
        p,
        "tyr-model.yaml",
        "items:\n  - {name: req, files: [markdown]}\n",
    );
    write_file(
        p,
        "a.md",
        "# Pump\n\n## Limits\n\nLow.\n\n## Modes\n\nOn.\n",
    );
    let r = tyr(p, &["doc", "a.md", "--add", "High.", "--before", "Modes"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout.contains("the text is under Limits") && r.stdout.contains("a.md:7"),
        "{}",
        r.stdout
    );
    assert_eq!(read(p, "a.md").lines().nth(6), Some("High."));

    let r = tyr(p, &["doc", "a.md", "--move", "Modes", "--to", "b.md"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let all = format!("{}{}", r.stdout, r.stderr);
    for said in [
        "the chapter Modes is at the start, b.md:1",
        "its heading went from level 2 to 1",
        "it was under Pump, after the chapter Limits, a.md:9",
    ] {
        assert!(all.contains(said), "{all}");
    }
    assert_eq!(read(p, "b.md"), "# Modes\n\nOn.\n");
    let back = [
        "doc", "b.md", "--move", "Modes", "--to", "a.md", "--under", "Pump",
    ];
    let r = tyr(p, &back);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains("removed"), "{}", r.stdout);
    let whole = "# Pump\n\n## Limits\n\nLow.\n\nHigh.\n\n## Modes\n\nOn.\n";
    assert_eq!(read(p, "a.md"), whole);
    // Under a heading: text after its own, a heading as its last chapter.
    for (add, at, want) in [
        ("Wide.", "# Pump\n\n", "Wide.\n\n"),
        ("## Last", "On.\n", "\n## Last\n"),
    ] {
        write_file(p, "a.md", whole);
        let r = tyr(p, &["doc", "a.md", "--add", add, "--under", "Pump"]);
        assert_eq!(r.code, 0, "{}", r.stderr);
        assert_eq!(read(p, "a.md"), whole.replace(at, &format!("{at}{want}")));
    }
}

/// <tyr-item id="5ea3cb4e-0e42-49f4-8689-cdee378561fd" type="integrationtest">
/// A text added under a heading with a heading of the same or a higher level in it is
/// written, and the answer says which one ends the chapter, also in JSON and for a list of
/// edits; one with deeper headings, code that looks like one, or a place that is no chapter
/// says nothing.
/// <tyr-link type="verifies" target="6d14081b-caec-4ea3-b2c8-ed3a6ce15e1d"></tyr-link>
/// </tyr-item>
#[test]
fn an_added_heading_that_ends_the_chapter_is_named() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    write_file(
        p,
        "tyr-model.yaml",
        "items:\n  - {name: req, files: [markdown]}\n",
    );
    let whole = "# Pump\n\n## Limits\n\nLow.\n\n### Deep\n\nMore.\n\n## Modes\n\nOn.\n";
    let said = "warning: the added heading 'Next' is at level 2 and ends the chapter Limits: neither it nor what follows it is under Limits now; give it more #";
    for (add, place, want) in [
        (
            "High.\n\n## Next\n\nLast.",
            ["--under", "Limits"],
            Some(said),
        ),
        ("## Next", ["--under", "## Limits"], Some(said)),
        ("Next\n---", ["--under", "Limits:3"], Some(said)),
        ("High.\n\n### Next", ["--under", "Limits"], None),
        ("```\n## Next\n```", ["--under", "Limits"], None),
        ("High.", ["--under", "Limits"], None),
        ("## Next", ["--after", "Limits"], None),
        ("## Next", ["--under", "Pump"], None),
    ] {
        write_file(p, "a.md", whole);
        let args = [&["doc", "a.md", "--add", add], &place[..]].concat();
        let r = tyr(p, &args);
        assert_eq!(r.code, 0, "{}", r.stderr);
        assert_eq!(
            r.stdout.contains("warning: "),
            want.is_some(),
            "{add}: {}",
            r.stdout
        );
        assert!(
            want.is_none_or(|w| r.stdout.contains(w)),
            "{add}: {}",
            r.stdout
        );
        assert!(read(p, "a.md").contains(add));
        write_file(p, "a.md", whole);
        let j = tyr(p, &[&args[..], &["--format", "json"]].concat()).json();
        let found = j["findings"][0].as_str();
        assert_eq!(found, want, "{add}: {j}");
    }
    write_file(p, "a.md", whole);
    let edits = r#"[{"add": "\n\n## Next", "under": "Limits"}, {"add": "End."}]"#;
    write_file(p, "edits.json", edits);
    let r = tyr(p, &["doc", "a.md", "--from", "edits.json"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains(said), "{}", r.stdout);
}

/// <tyr-item id="b65faa91-dc25-43e2-8314-f57fd9f77983" type="integrationtest">
/// What a write reports has the severity `tyr check` gives it: a placeholder is a warning,
/// and what only `--strict` reports says so.
/// <tyr-link type="verifies" target="1685da31-4904-4d08-b5df-5a878300808d"></tyr-link>
/// </tyr-item>
#[test]
fn a_write_reports_with_the_checks_severity() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    write_file(
        p,
        "tyr-model.yaml",
        "items:\n  - {name: req, files: [markdown], required_words: [shall], fields: [{name: key, type: string, unique: true}]}\n",
    );
    let r = tyr(
        p,
        &[
            "create",
            "req",
            "r.md",
            "-f",
            "key=R-1",
            "--title",
            "Speed",
            "--text",
            "TODO: describe the requirement.",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains("warning[placeholder]"), "{}", r.stdout);
    assert!(tyr(p, &["check"]).stdout.contains("warning[placeholder]"));
    let ok = tyr(p, &["set", "R-1", "--text", "The pump shall run."]);
    assert!(!ok.stdout.contains("warning["), "{}", ok.stdout);
    let r = tyr(p, &["set", "R-1", "--text", "The pump runs."]);
    assert!(
        r.stdout.contains("warning[missing-required-word]")
            && r.stdout.contains("(only `tyr check --strict` reports it)")
            && !r.stdout.contains("error["),
        "{}",
        r.stdout
    );
    let plain = tyr(p, &["check"]);
    assert_eq!(plain.code, 0);
    assert!(!plain.stdout.contains("missing-required-word"));
    let strict = tyr(p, &["check", "--strict"]).stdout;
    assert!(strict.contains("missing-required-word"), "{strict}");
}

/// <tyr-item id="cbfeb3c3-9df9-4d31-9960-d646111295ed" type="integrationtest">
/// Several targets changed since their links were reviewed: one hint, a pattern with an
/// example that works.
/// <tyr-link type="verifies" target="2a01040d-e22d-40b0-8840-cda5175e8f33"></tyr-link>
/// </tyr-item>
#[test]
fn one_hint_for_several_reviewed_versions() {
    let d = example();
    let p = d.path();
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    if !git(p, &["init", "-q"]) {
        return;
    }
    assert!(git(p, &["add", "-A"]) && git(p, &["commit", "-q", "-m", "First"]));
    for key in ["SYS-BRK-1", "SYS-BRK-2", "SW-BRK-1"] {
        let r = tyr(p, &["set", key, "--text", "Another text."]);
        assert_eq!(r.code, 0, "{}", r.stderr);
    }
    let r = tyr(p, &["review", "--list"]);
    let hints: Vec<&str> = (r.stderr.lines())
        .filter(|l| l.contains("tyr diff"))
        .collect();
    assert_eq!(hints.len(), 1, "{}", r.stderr);
    assert!(
        hints[0].contains("`tyr diff TARGET --base VERSION`"),
        "{}",
        hints[0]
    );
    let example = hints[0].split('`').nth(3).unwrap();
    let words: Vec<&str> = example.split(' ').skip(1).collect();
    assert!(tyr(p, &words).stdout.contains("Another text."), "{example}");
}

/// <tyr-item id="70c25fb0-fd14-4b61-be6c-a5f292ab4ee0" type="integrationtest">
/// With exit status 0 though a target failed, the last line does not start with `ok:` and
/// names `--strict`, which then fails; so does that of files without any event, which starts
/// with `no events:`; a run whose targets pass is `ok:`.
/// <tyr-link type="verifies" target="27cbc78d-7c38-43b9-a4b2-535445d01cd7"></tyr-link>
/// </tyr-item>
#[test]
fn a_run_that_did_not_pass_is_not_ok() {
    let d = example();
    let p = d.path();
    let last = |args: &[&str]| {
        let r = tyr(p, args);
        (
            r.code,
            r.stdout.lines().last().unwrap_or_default().to_string(),
        )
    };
    let (code, line) = last(&["events", "test-results/hil.xml", "test-results/run.log"]);
    assert_eq!(code, 0);
    assert!(
        line.starts_with("not all pass:") && line.contains("--strict"),
        "{line}"
    );
    assert_eq!(
        last(&[
            "events",
            "test-results/hil.xml",
            "test-results/run.log",
            "--strict"
        ])
        .0,
        1
    );
    let all = tyr(
        p,
        &["list", "-t", "test", "--select", "id", "--format", "json"],
    )
    .json();
    let passed: String = (all["rows"].as_array().unwrap().iter())
        .map(|r| {
            let id = r[0].as_str().unwrap();
            format!("<tyr-event target=\"{id}\" status=\"passed\"/>\n")
        })
        .collect();
    let run = "<tyr-event-source type=\"ci-run\" commit=\"abc\" environment=\"desk\"/>\n";
    write_file(p, "run/ok.log", &format!("{run}{passed}"));
    let (code, line) = last(&["events", "run/ok.log"]);
    assert_eq!(code, 0);
    assert!(line.starts_with("ok:"), "{line}");
    write_file(p, "run/none.log", "Nothing was run.\n");
    assert_eq!(
        last(&["events", "run/none.log"]),
        (
            0,
            "no events: 0 events in 1 file; 0 errors, 0 warnings; --strict fails on it".into()
        )
    );
    assert_eq!(last(&["events", "run/none.log", "--strict"]).0, 1);
}
