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
