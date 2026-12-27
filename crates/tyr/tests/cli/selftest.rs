use super::*;

/// <tyr-item id="24ee66a0-464f-4c0b-81d4-3bfdf7ef1f4d" type="integrationtest">
/// `tyr self-test` started in a directory that is no project, with a user's configuration
/// and external project locations set that a child must not read, passes: the control is
/// noticed in its one wrong line, every case passes, every classified requirement has a
/// passing case; `--out` writes the Markdown and JSON reports and prints the head; the
/// report names this binary's SHA-256 and the known issues of its version with the
/// address of the current list, and a second run (`--format json`) gives the same
/// results digest. `--events` writes the run as events that `tyr events` reads with tyr's
/// own model: every case of tyr's passes, but on Windows the cases of symbolic links and
/// file modes are not run and their events are not concluded; no problem in the events.
/// <tyr-link type="verifies" target="2e2285ef-2b00-4062-bbc8-534952059b86"></tyr-link>
/// <tyr-link type="verifies" target="5823107c-48c2-4a00-a398-883acb6ff23e"></tyr-link>
/// <tyr-link type="verifies" target="5a329f26-be7f-4500-bfe6-656ca9917729"></tyr-link>
/// <tyr-link type="verifies" target="b699eaa4-62e5-4561-99c1-5bb49cb91f03"></tyr-link>
/// </tyr-item>
#[test]
fn self_test_passes_on_this_binary() {
    let t = tempfile::tempdir().unwrap();
    let dir = real_path(t.path());
    // A configuration and project locations a child would read, were they not cleared.
    std::fs::write(dir.join("config.yml"), "editor: nowhere\n").unwrap();
    let config = dir.join("config.yml").to_string_lossy().into_owned();
    let env = [
        ("TYR_CONFIG", config.as_str()),
        ("TYR_PROJECTS", "regs=/nowhere"),
    ];
    let first = tyr_env(
        &dir,
        &["self-test", "--out", "reports", "--events", "ev.log"],
        &env,
    );
    assert_eq!(first.code, 0, "{}{}", first.stdout, first.stderr);
    assert!(
        first.stdout.starts_with("# tyr self-test report\n"),
        "{}",
        first.stdout
    );
    assert!(
        first.stdout.contains("**Verdict: PASS.**"),
        "{}",
        first.stdout
    );
    assert!(first.stdout.contains("\nwritten: "), "{}", first.stdout);
    // The head only: the cases are in the files.
    assert!(!first.stdout.contains("## Cases"), "{}", first.stdout);
    let files: Vec<String> = std::fs::read_dir(dir.join("reports"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    let base = format!("tyr-self-test-{}-", env!("CARGO_PKG_VERSION"));
    let json_file = (files.iter())
        .find(|f| f.starts_with(&base) && f.ends_with(".json"))
        .unwrap_or_else(|| panic!("{files:?}"));
    let md = read(
        &dir,
        &format!("reports/{}", json_file.replace(".json", ".md")),
    );
    assert!(md.starts_with(&first.stdout[..first.stdout.find("\nwritten: ").unwrap()]));
    let known_heading = format!(
        "## Known issues of tyr {}, as known when it was built",
        env!("CARGO_PKG_VERSION")
    );
    for part in [
        "## The control",
        "## U2 structure and fields",
        "## U3 coverage",
        "## U4 suspect links",
        "## U5 reports",
        "## U7 outcomes from events",
        known_heading.as_str(),
        "### KI-1: ",
        "docs/known-issues.md\n",
        "## Cases",
        "### `coverage-any-of`: pass",
        "### `events-outcomes`: pass",
        "### `run-time/scale`: pass",
    ] {
        assert!(md.contains(part), "{part} in\n{md}");
    }
    let report: Value = serde_json::from_str(&read(&dir, &format!("reports/{json_file}"))).unwrap();
    let results = &report["results"];
    assert_eq!(results["verdict"], "pass");
    assert_eq!(results["failed"], 0);
    assert_eq!(results["control"]["noticed"], true);
    let control = results["control"]["differences"].as_array().unwrap();
    assert_eq!(control.len(), 1, "{control:?}");
    assert!(control[0].as_str().unwrap().starts_with("check:\n"));
    let exe = std::fs::read(env!("CARGO_BIN_EXE_tyr")).unwrap();
    assert_eq!(
        results["binary_sha256"],
        json!(tyr_core::model::sha256_hex(&exe))
    );
    assert_eq!(results["tyr"], env!("CARGO_PKG_VERSION"));
    let uses: Vec<&str> = (results["uses"].as_array().unwrap().iter())
        .map(|u| u["use"].as_str().unwrap())
        .collect();
    assert_eq!(uses, ["U2", "U3", "U4", "U5", "U7"]);
    for u in results["uses"].as_array().unwrap() {
        for r in u["requirements"].as_array().unwrap() {
            assert_eq!(r["verdict"], "pass", "{r}");
        }
    }
    let case = |name: &str| {
        (results["cases"].as_array().unwrap().iter())
            .find(|c| c["case"] == name)
            .unwrap_or_else(|| panic!("no case {name}"))
            .clone()
    };
    assert_eq!(case("*")["verdict"], "pass");
    assert!(
        !case("coverage-any-of")["verifies"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    // The known issues carried, those of this version: KI-1 is open since 0.2.0.
    let known = results["known_issues"].as_array().unwrap();
    assert!(known.iter().any(|k| k["key"] == "KI-1"), "{known:?}");
    assert!((results["known_issues_list"].as_str().unwrap()).ends_with("/docs/known-issues.md"));
    assert!(report["run"]["date"].as_str().unwrap().ends_with('Z'));
    // The events, read with the repository's own model.
    let root = real_path(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."));
    let log = dir.join("ev.log").to_string_lossy().into_owned();
    let root_arg = root.to_string_lossy().into_owned();
    let events = tyr(&dir, &["-C", &root_arg, "events", &log, "--format", "json"]);
    assert_eq!(events.code, 0, "{}{}", events.stdout, events.stderr);
    let events = events.json();
    assert_eq!(events["diagnostics"], json!([]), "{events}");
    let section = &events["types"][0];
    assert_eq!(section["type"], "test-result");
    // On Windows the cases of symbolic links and file modes are not run: `skipped`
    // events, not concluded. Every other case passes, and every case elsewhere.
    let cases = results["cases"].as_array().unwrap();
    let mut not_run: Vec<&str> = (cases.iter())
        .filter(|c| c["verdict"] == "not run")
        .map(|c| c["case"].as_str().unwrap())
        .collect();
    not_run.sort();
    let expected: &[&str] = if cfg!(windows) {
        &["run-time/symbolic-links", "run-time/unreadable"]
    } else {
        &[]
    };
    let reasons: Vec<String> = (cases.iter())
        .filter(|c| c["verdict"] == "not run")
        .map(|c| format!("{}: {}", c["case"], c["reason"]))
        .collect();
    assert_eq!(not_run, expected, "not run: {reasons:#?}");
    let not_run = not_run.len();
    assert_eq!(section["targets"].as_array().unwrap().len(), cases.len());
    let mut counts = json!({"pass": cases.len() - not_run});
    if not_run > 0 {
        counts["not_concluded"] = json!(not_run);
    }
    assert_eq!(section["counts"], counts, "{section}");
    let second = tyr_env(&dir, &["self-test", "--format", "json"], &env);
    assert_eq!(second.code, 0, "{}", second.stderr);
    assert_eq!(second.json()["results_sha256"], report["results_sha256"]);
}

/// <tyr-item id="c259d05c-13f6-42fc-a111-41b836ec37f4" type="integrationtest">
/// `tyr self-test --work DIR` refuses a directory inside a git work tree, where a case
/// with version control would read that repository's history, naming `--work`.
/// <tyr-link type="verifies" target="2e2285ef-2b00-4062-bbc8-534952059b86"></tyr-link>
/// </tyr-item>
#[test]
fn self_test_refuses_a_work_tree() {
    let t = tempfile::tempdir().unwrap();
    let dir = real_path(t.path());
    std::fs::create_dir(dir.join(".git")).unwrap();
    let r = tyr(&dir, &["self-test", "--work", "inside"]);
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert!(
        r.stderr.contains("`tyr self-test --work DIR`"),
        "{}",
        r.stderr
    );
    assert!(r.stderr.contains(".git"), "{}", r.stderr);
}

/// <tyr-item id="90424e3f-5fee-4db0-97a9-d7edca556b4f" type="integrationtest">
/// `tyr self-test --cases DIR --bless` runs a team's cases beside tyr's and reports them
/// apart: a copy of a case passes; a copy whose expected report has one line changed
/// fails, naming that line, and is left as it was; one whose `args` hold a flag no
/// command takes fails, naming it; a copy without its `expected.json` gets it written,
/// the same bytes as the original's; the run fails (exit 1).
/// <tyr-link type="verifies" target="d7b345ac-99cc-4215-bab1-57a0b50e973b"></tyr-link>
/// </tyr-item>
#[test]
fn self_test_runs_and_blesses_a_teams_cases() {
    let t = tempfile::tempdir().unwrap();
    let dir = real_path(t.path());
    let cases = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../validation/cases");
    for name in ["good", "wrong", "new", "typo"] {
        copy_dir(
            &cases.join("fingerprint-differs"),
            &dir.join("acc").join(name),
        );
    }
    let original =
        std::fs::read_to_string(cases.join("fingerprint-differs/expected.json")).unwrap();
    let wrong = original.replacen("\"line\": ", "\"line\": 1", 1);
    std::fs::write(dir.join("acc/wrong/expected.json"), &wrong).unwrap();
    std::fs::remove_file(dir.join("acc/new/expected.json")).unwrap();
    std::fs::write(
        dir.join("acc/typo/expected.json"),
        "{\"args\": [\"--stric\"]}\n",
    )
    .unwrap();
    let r = tyr(
        &dir,
        &["self-test", "--cases", "acc", "--bless", "--format", "json"],
    );
    assert_eq!(r.code, 1, "{}", r.stderr);
    let report = r.json();
    let results = &report["results"];
    assert_eq!(results["verdict"], "fail");
    assert_eq!(results["failed"], 0, "tyr's own cases pass");
    let team: Vec<(&str, &str)> = (results["team_cases"].as_array().unwrap().iter())
        .map(|c| (c["case"].as_str().unwrap(), c["verdict"].as_str().unwrap()))
        .collect();
    assert_eq!(
        team,
        [
            ("good", "pass"),
            ("new", "blessed"),
            ("typo", "fail"),
            ("wrong", "fail")
        ]
    );
    let typo = results["team_cases"][2]["differences"][0].as_str().unwrap();
    assert!(typo.contains("do not take --stric"), "{typo}");
    let differs = results["team_cases"][3]["differences"][0].as_str().unwrap();
    assert!(differs.starts_with("check:\n"), "{differs}");
    assert!(differs.contains("\n-       \"line\": 1"), "{differs}");
    assert_eq!(read(&dir, "acc/wrong/expected.json"), wrong);
    assert_eq!(read(&dir, "acc/new/expected.json"), original);
}

/// <tyr-item id="036d9aaf-80da-40b1-aa8c-da9b8960c455" type="integrationtest">
/// `--bless` writes nothing for a team's case whose every command gives an error (a path
/// that is not there), which fails with the error and how to accept it; one that says
/// `"expects": "error"` gets it written and passes after, as does one written before; one
/// that says so and gives reports fails, and so does another value of `expects`. The
/// verdict names the cases that expect an error.
/// <tyr-link type="verifies" target="d7b345ac-99cc-4215-bab1-57a0b50e973b"></tyr-link>
/// </tyr-item>
#[test]
fn self_test_does_not_bless_only_errors() {
    let t = tempfile::tempdir().unwrap();
    let dir = real_path(t.path());
    let cases = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../validation/cases");
    for (name, expected) in [
        ("about-it", r#"{"args": ["nowhere"], "expects": "error"}"#),
        ("mistyped", r#"{"args": ["nowhere"]}"#),
        ("no-error", r#"{"args": [], "expects": "error"}"#),
        ("other", r#"{"args": [], "expects": "eror"}"#),
    ] {
        copy_dir(&cases.join("link-cycle"), &dir.join("acc").join(name));
        std::fs::write(dir.join("acc").join(name).join("expected.json"), expected).unwrap();
    }
    let run = |more: &[&str]| {
        let mut args = vec!["self-test", "--cases", "acc", "--format", "json"];
        args.extend(more);
        let r = tyr(&dir, &args).json();
        let team = r["results"]["team_cases"].as_array().unwrap().clone();
        let of = |c: &serde_json::Value| {
            let first = c["differences"][0].as_str().unwrap_or_default();
            (
                c["verdict"].as_str().unwrap().to_string(),
                first.to_string(),
            )
        };
        team.iter().map(of).collect::<Vec<_>>()
    };
    let r = run(&["--bless"]);
    assert_eq!(r[0].0, "blessed", "{r:?}");
    for (k, want) in [
        (
            1,
            "every command gave an error: no file or directory 'nowhere'",
        ),
        (1, "add `\"expects\": \"error\"` to expected.json"),
        (2, "but not every command gave only an error"),
        (3, "`expects` takes only \"error\", not \"eror\""),
    ] {
        assert!(
            r[k].0 == "fail" && r[k].1.contains(want),
            "{want}: {:?}",
            r[k]
        );
    }
    assert_eq!(
        read(&dir, "acc/mistyped/expected.json"),
        r#"{"args": ["nowhere"]}"#
    );
    let blessed = read(&dir, "acc/about-it/expected.json");
    assert!(blessed.contains("\"expects\": \"error\""), "{blessed}");
    // As `--bless` wrote it before it refused.
    let before = blessed.replace("  \"expects\": \"error\",\n", "");
    assert_ne!(before, blessed);
    std::fs::write(dir.join("acc/mistyped/expected.json"), before).unwrap();
    // A report beside `expects` contradicts it.
    let own = read(&cases, "link-cycle/expected.json");
    let own = own.replacen('{', "{\"expects\": \"error\",", 1);
    std::fs::write(dir.join("acc/other/expected.json"), own).unwrap();
    let r = run(&[]);
    assert!(
        r[3].0 == "fail" && r[3].1.contains("holds a report that is none"),
        "{r:?}"
    );
    for name in ["no-error", "other"] {
        std::fs::remove_dir_all(dir.join("acc").join(name)).unwrap();
    }
    let r = tyr(&dir, &["self-test", "--cases", "acc"]);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
    let want = "your 2 cases: 2 passed; 2 of your cases expect an error: `about-it`, `mistyped`";
    assert!(r.stdout.contains(want), "{}", r.stdout);
}

/// <tyr-item id="dcfa1809-a486-4f61-b74b-25342e8727f5" type="integrationtest" runs_on="linux, macos">
/// Self-test passes without git: where git cannot be run, the change cases are listed as
/// not run, with their requirements, and the verdict still passes.
/// <tyr-link type="verifies" target="2e2285ef-2b00-4062-bbc8-534952059b86"></tyr-link>
/// </tyr-item>
#[cfg(unix)]
#[test]
fn self_test_passes_without_git() {
    let t = tempfile::tempdir().unwrap();
    let dir = real_path(t.path());
    std::fs::create_dir(dir.join("bin")).unwrap();
    let path = dir.join("bin").to_string_lossy().into_owned();
    let r = tyr_env(&dir, &["self-test", "--out", "reports"], &[("PATH", &path)]);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
    assert!(r.stdout.contains("**Verdict: PASS.**"), "{}", r.stdout);
    let md = std::fs::read_dir(dir.join("reports"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.extension().is_some_and(|e| e == "md"))
        .map(|p| std::fs::read_to_string(p).unwrap())
        .unwrap();
    assert!(md.contains("### `report-change-model`: not run"), "{md}");
}
