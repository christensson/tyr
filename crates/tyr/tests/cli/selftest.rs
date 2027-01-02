//! `tyr self-test`, on its own cases and on a team's.

use super::*;

/// <tyr-item id="24ee66a0-464f-4c0b-81d4-3bfdf7ef1f4d" type="integrationtest">
/// `tyr self-test` started in a directory that is no project, with a user's configuration
/// and external project locations set that a child must not read, passes: the control is
/// noticed in its one wrong line, every case passes, every classified requirement has a
/// passing case; `--out` writes the Markdown and JSON reports and prints the head; the
/// report names this binary's SHA-256 and the known issues of its version with the
/// address of the current list, and another run (`--format json`) gives the same results,
/// of which alone the digest is made; on Unix that run is without git, and only the cases
/// both ran are compared. Two cases of a team, one that `--bless` wrote with `"expects":
/// "error"` and the same without that line, pass, and the verdict names them as cases
/// that expect an error. `--events` writes the run as events that `tyr events` reads with tyr's
/// own model: every case of tyr's passes, but on Windows the cases of symbolic links and
/// file modes are not run and their events are not concluded; no problem in the events.
/// Passed, it leaves them where `cargo xtask verify` asks for them.
/// <tyr-link type="verifies" target="2e2285ef-2b00-4062-bbc8-534952059b86"></tyr-link>
/// <tyr-link type="verifies" target="5823107c-48c2-4a00-a398-883acb6ff23e"></tyr-link>
/// <tyr-link type="verifies" target="5a329f26-be7f-4500-bfe6-656ca9917729"></tyr-link>
/// <tyr-link type="verifies" target="b699eaa4-62e5-4561-99c1-5bb49cb91f03"></tyr-link>
/// <tyr-link type="verifies" target="d7b345ac-99cc-4215-bab1-57a0b50e973b"></tyr-link>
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
    // Cases of a team that expect an error: as `--bless` wrote one, and as it wrote
    // such cases before it refused to, also with one error among reports.
    let blessed = &team_run().expected["about-it"];
    let one = &team_run().expected["about-one"];
    let before = |blessed: &str| {
        let before = blessed.replace("  \"expects\": \"error\",\n", "");
        assert_ne!(before, *blessed);
        before
    };
    for (name, from, expected) in [
        ("about-it", "link-cycle", blessed),
        ("mistyped", "link-cycle", &before(blessed)),
        ("one", "event-no-type", &before(one)),
    ] {
        let case = dir.join("acc").join(name);
        copy_dir(&tyrs_cases().join(from), &case);
        std::fs::write(case.join("expected.json"), expected).unwrap();
    }
    let args = [
        "self-test",
        "--cases",
        "acc",
        "--out",
        "reports",
        "--events",
        "ev.log",
    ];
    let first = tyr_env(&dir, &args, &env);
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
    let want =
        "your 3 cases: 3 passed; 3 of your cases expect an error: `about-it`, `mistyped`, `one`";
    assert!(first.stdout.contains(want), "{}", first.stdout);
    assert!(first.stdout.contains("\nwritten: "), "{}", first.stdout);
    assert!(!first.stdout.contains("not tested"), "{}", first.stdout);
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
    assert_eq!(results["not_tested"], json!([]));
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
    same_results(results, &team_run().results);
    // The digest is of the results alone: equal results give an equal digest.
    let digest = tyr_core::model::sha256_hex(results.to_string().as_bytes());
    assert_eq!(report["results_sha256"], json!(digest));
    // `cargo xtask verify` judges these events rather than run the self-test once more.
    // Last, so that a run found wrong leaves none.
    if let Some(keep) = std::env::var_os("TYR_TEST_KEEP_SELF_TEST") {
        std::fs::copy(dir.join("ev.log"), keep).unwrap();
    }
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

/// Why a case that needs git is not run where there is none.
const NO_GIT: &str = "git is not installed, or not on PATH";

/// The results of `whole`, a run that had git, are those of `other`, but for the verdicts
/// of the cases that `other` could not run without it (on Unix, see `team_run`) and what
/// follows from them, and for the team's cases, which are not the same ones.
fn same_results(whole: &Value, other: &Value) {
    let without = |v: &Value, keys: &[&str]| {
        let mut v = v.clone();
        for k in keys {
            v.as_object_mut().unwrap().remove(*k);
        }
        v
    };
    let list = |v: &Value, key: &str| v[key].as_array().unwrap().clone();
    let (cases, others) = (list(whole, "cases"), list(other, "cases"));
    assert_eq!(others.len(), cases.len());
    for (a, b) in cases.iter().zip(&others) {
        let reason = b["reason"].as_str().unwrap_or_default();
        if cfg!(unix) && reason == NO_GIT {
            let keys = ["verdict", "reason"];
            assert_eq!(without(b, &keys), without(a, &keys));
        } else {
            assert_eq!(b, a);
        }
    }
    let rest = |r: &Value| {
        let keys = [
            "cases",
            "team_cases",
            "verdict",
            "passed",
            "not_run",
            "not_tested",
            "partly_tested",
        ];
        let mut rest = without(r, &keys);
        for u in rest["uses"].as_array_mut().unwrap() {
            for q in u["requirements"].as_array_mut().unwrap() {
                *q = without(q, &["verdict"]);
            }
        }
        rest
    };
    assert_eq!(rest(other), rest(whole));
}

/// What a run on a team's cases gave.
struct TeamRun {
    code: i32,
    results: Value,
    /// The cases' `expected.json` afterwards, by the case's name.
    expected: std::collections::BTreeMap<String, String>,
}

impl TeamRun {
    /// The verdict of the case `name` and the first thing that differed.
    fn case(&self, name: &str) -> (&str, &str) {
        let cases = self.results["team_cases"].as_array().unwrap();
        let c = (cases.iter().find(|c| c["case"] == name)).unwrap_or_else(|| panic!("no {name}"));
        let first = c["differences"][0].as_str().unwrap_or_default();
        (c["verdict"].as_str().unwrap(), first)
    }
}

/// The directory of tyr's own cases.
fn tyrs_cases() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../validation/cases")
}

/// `tyr self-test --cases DIR --bless` on the team's cases, run once for every test here
/// that reads it, since each run also runs tyr's own cases, which takes many seconds: on
/// Unix where git cannot be run, which `self_test_fails_nothing_without_git` is about.
fn team_run() -> &'static TeamRun {
    static RUN: std::sync::OnceLock<TeamRun> = std::sync::OnceLock::new();
    RUN.get_or_init(|| {
        let t = tempfile::tempdir().unwrap();
        let dir = real_path(t.path());
        let own = |case: &str| read(&tyrs_cases(), &format!("{case}/expected.json"));
        let wrong = wrong_line(&own("fingerprint-differs"));
        // A report beside `expects` contradicts it.
        let reports = own("link-cycle").replacen('{', "{\"expects\": \"error\",", 1);
        let cases = [
            (
                "good",
                "fingerprint-differs",
                Some(own("fingerprint-differs")),
            ),
            ("wrong", "fingerprint-differs", Some(wrong)),
            ("new", "fingerprint-differs", None),
            ("typo", "fingerprint-differs", Some(TYPO.into())),
            (
                "about-it",
                "link-cycle",
                Some(r#"{"args": ["nowhere"], "expects": "error"}"#.into()),
            ),
            ("mistyped", "link-cycle", Some(MISTYPED.into())),
            ("one", "event-no-type", Some(ONE.into())),
            (
                "about-one",
                "event-no-type",
                Some(ONE.replacen('{', "{\"expects\": \"error\", ", 1)),
            ),
            (
                "no-error",
                "link-cycle",
                Some(r#"{"args": [], "expects": "error"}"#.into()),
            ),
            (
                "other",
                "link-cycle",
                Some(r#"{"args": [], "expects": "eror"}"#.into()),
            ),
            ("reports", "link-cycle", Some(reports)),
        ];
        let file = |name: &str| dir.join("acc").join(name).join("expected.json");
        for (name, from, expected) in &cases {
            copy_dir(&tyrs_cases().join(from), &dir.join("acc").join(name));
            match expected {
                Some(text) => std::fs::write(file(name), text).unwrap(),
                None => std::fs::remove_file(file(name)).unwrap(),
            }
        }
        let args = [
            "self-test",
            "--cases",
            "acc",
            "--bless",
            "--format",
            "json",
            "--out",
            "team.json",
        ];
        // A `PATH` with nothing on it.
        std::fs::create_dir(dir.join("bin")).unwrap();
        let path = dir.join("bin").to_string_lossy().into_owned();
        let without_git = [("PATH", path.as_str())];
        let r = tyr_env(&dir, &args, if cfg!(unix) { &without_git } else { &[] });
        // The file holds what is printed, though the run fails (SW-CLI-35).
        assert_eq!(read(&dir, "team.json"), r.stdout);
        let text = |name: &str| std::fs::read_to_string(file(name)).unwrap();
        TeamRun {
            code: r.code,
            results: r.json()["results"].clone(),
            expected: (cases.iter())
                .map(|(name, ..)| (name.to_string(), text(name)))
                .collect(),
        }
    })
}

/// `expected` with one line changed.
fn wrong_line(expected: &str) -> String {
    expected.replacen("\"line\": ", "\"line\": 1", 1)
}

const TYPO: &str = "{\"args\": [\"--stric\"]}\n";
const ONE: &str = r#"{"args": ["--events", "nowhere.xml"]}"#;
const MISTYPED: &str = r#"{"args": ["nowhere"]}"#;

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
    let run = team_run();
    assert_eq!(run.code, 1);
    assert_eq!(run.results["verdict"], "fail");
    assert_eq!(run.results["failed"], 0, "tyr's own cases pass");
    let names: Vec<&str> = (run.results["team_cases"].as_array().unwrap().iter())
        .map(|c| c["case"].as_str().unwrap())
        .collect();
    let given: Vec<&String> = run.expected.keys().collect();
    assert_eq!(names, given);
    assert_eq!(run.case("good").0, "pass");
    assert_eq!(run.case("new").0, "blessed");
    let (verdict, typo) = run.case("typo");
    assert_eq!(verdict, "fail");
    assert!(typo.contains("do not take --stric"), "{typo}");
    let (verdict, differs) = run.case("wrong");
    assert_eq!(verdict, "fail");
    assert!(differs.starts_with("check:\n"), "{differs}");
    assert!(differs.contains("\n-       \"line\": 1"), "{differs}");
    let original = read(&tyrs_cases(), "fingerprint-differs/expected.json");
    assert_eq!(run.expected["wrong"], wrong_line(&original));
    assert_eq!(run.expected["new"], original);
}

/// <tyr-item id="036d9aaf-80da-40b1-aa8c-da9b8960c455" type="integrationtest">
/// `--bless` writes nothing for a team's case whose every command gives an error (a path
/// that is not there), or one of them among reports (a result file that is not there), which
/// fails with the error, the command and how to accept it; one that says
/// `"expects": "error"` gets it written, and keeps that line; one that says so and gives
/// only reports fails, and so does another value of `expects`.
/// <tyr-link type="verifies" target="d7b345ac-99cc-4215-bab1-57a0b50e973b"></tyr-link>
/// </tyr-item>
#[test]
fn self_test_does_not_bless_only_errors() {
    let run = team_run();
    assert_eq!(run.case("about-it").0, "blessed");
    for (name, want) in [
        (
            "mistyped",
            "every command gave an error: no file or directory 'nowhere'",
        ),
        (
            "one",
            "`tyr events` gave only an error: no such file: nowhere.xml",
        ),
        ("one", "add `\"expects\": \"error\"` to expected.json"),
        ("mistyped", "add `\"expects\": \"error\"` to expected.json"),
        ("no-error", "but no command gave only an error"),
        ("other", "`expects` takes only \"error\", not \"eror\""),
        ("reports", "holds no report that is one"),
    ] {
        let (verdict, why) = run.case(name);
        assert!(
            verdict == "fail" && why.contains(want),
            "{name}: {want}: {verdict} {why}"
        );
    }
    assert_eq!(run.expected["mistyped"], MISTYPED);
    assert_eq!(run.expected["one"], ONE);
    assert_eq!(run.case("about-one").0, "blessed");
    for name in ["about-it", "about-one"] {
        let blessed = &run.expected[name];
        assert!(blessed.contains("\"expects\": \"error\""), "{blessed}");
    }
    assert!(run.expected["about-one"].contains("\"diagnostics\""));
}

/// <tyr-item id="dcfa1809-a486-4f61-b74b-25342e8727f5" type="integrationtest" runs_on="linux, macos">
/// Self-test fails nothing without git: where git cannot be run, the change cases and
/// those built at run time that need it, and no others, are listed as not run with that
/// reason; every other case of tyr's passes, and no requirement fails.
/// <tyr-link type="verifies" target="2e2285ef-2b00-4062-bbc8-534952059b86"></tyr-link>
/// </tyr-item>
#[cfg(unix)]
#[test]
fn self_test_fails_nothing_without_git() {
    let results = &team_run().results;
    assert_eq!(results["failed"], 0);
    assert_eq!(results["control"]["noticed"], true);
    let mut not_run = Vec::new();
    for c in results["cases"].as_array().unwrap() {
        let name = c["case"].as_str().unwrap();
        if c["verdict"] == "not run" {
            let reason = c["reason"].as_str().unwrap();
            assert_eq!(reason, NO_GIT, "{name}");
            not_run.push(name);
        } else {
            assert_eq!(c["verdict"], "pass", "{c}");
        }
    }
    assert_eq!(results["not_run"], not_run.len());
    // Exactly the cases that commit a base, and four built at run time: any other must run
    // without git.
    let mut change: Vec<String> = std::fs::read_dir(tyrs_cases())
        .unwrap()
        .map(|e| e.unwrap())
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
        .filter(|(name, path)| {
            name.starts_with("report-change-")
                || name.starts_with("events-change-")
                || name.starts_with("review-") && path.join("base").is_dir()
        })
        .map(|(name, _)| name)
        .collect();
    change.extend(
        [
            "hidden-changes",
            "merge-not-kept",
            "report-change-later",
            "review-group-changed",
            "review-undone",
        ]
        .map(|n| format!("run-time/{n}")),
    );
    change.sort();
    assert_eq!(not_run, change);
    for u in results["uses"].as_array().unwrap() {
        for r in u["requirements"].as_array().unwrap() {
            assert_ne!(r["verdict"], "fail", "{r}");
        }
    }
    // The requirements of which no case ran are named, and docs/validation.md lists the same.
    let mut verdicts: Vec<String> = (results["uses"].as_array().unwrap().iter())
        .flat_map(|u| u["requirements"].as_array().unwrap())
        .filter(|r| r["verdict"] == "not run")
        .map(|r| r["key"].as_str().unwrap().to_string())
        .collect();
    verdicts.sort_by(|a, b| tyr_core::refs::natural_cmp(a, b));
    verdicts.dedup();
    assert!(!verdicts.is_empty());
    let want = json!([{"reason": NO_GIT, "requirements": verdicts}]);
    assert_eq!(results["not_tested"], want);
    let doc = read(&tyrs_cases().join("../.."), "docs/validation.md").replace('\n', " ");
    let (_, listed) = (doc.split_once("Without git none is tested of "))
        .expect("docs/validation.md lists what git is needed for");
    let listed = listed.split_once(". ").unwrap().0;
    let listed: Vec<&str> = listed.split(", ").flat_map(|k| k.split(" and ")).collect();
    assert_eq!(listed, verdicts);
}

/// <tyr-item id="d1cbd2b0-9f75-4550-963b-93898064c2b7" type="integrationtest" runs_on="linux, macos">
/// With a git that fails, `tyr self-test` passes, and says in its last lines and at the top of
/// what it prints and of the Markdown report how many requirements were not tested, for the
/// real reason, and which; the JSON holds the same. Without git its JSON names the same
/// requirements, and that git is missing. With git it says nothing of the kind
/// (`self_test_passes_on_this_binary`).
/// <tyr-link type="verifies" target="2e2285ef-2b00-4062-bbc8-534952059b86"></tyr-link>
/// <tyr-link type="verifies" target="5823107c-48c2-4a00-a398-883acb6ff23e"></tyr-link>
/// </tyr-item>
#[cfg(unix)]
#[test]
fn self_test_says_what_it_did_not_test() {
    use std::os::unix::fs::PermissionsExt;
    let t = tempfile::tempdir().unwrap();
    let dir = real_path(t.path());
    std::fs::create_dir(dir.join("bin")).unwrap();
    let path = dir.join("bin").to_string_lossy().into_owned();
    let env = [("PATH", path.as_str())];
    let said = |args: &[&str], why: &str| {
        let r = tyr_env(&dir, args, &env);
        assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
        let start = "# tyr self-test report\n\n**Passed, but ";
        let top = r.stdout.strip_prefix(start).expect(&r.stdout);
        let (n, rest) = top.split_once(' ').unwrap();
        let rest = (rest.strip_prefix(&format!(
            "requirements not tested: {why}.**\n\n- Not tested: "
        )))
        .expect(&r.stdout);
        let keys = rest.lines().next().unwrap().to_string();
        assert_eq!(keys.split(", ").count(), n.parse::<usize>().unwrap());
        let end = format!("\npassed, but {n} requirements not tested: {why}\nnot tested: {keys}\n");
        assert!(r.stdout.ends_with(&end), "{}", r.stdout);
        keys
    };
    // Without git: the run that other tests read, whose JSON holds what was not tested. Its
    // last lines are those of the run below, but for the reason.
    let missing = &team_run().results["not_tested"];
    assert_eq!(missing[0]["reason"], NO_GIT);
    let keys: Vec<&str> = (missing[0]["requirements"].as_array().unwrap().iter())
        .map(|k| k.as_str().unwrap())
        .collect();
    let keys = keys.join(", ");
    // One that is there and fails.
    let git = dir.join("bin/git");
    std::fs::write(&git, "#!/bin/sh\necho 'git: no license' >&2\nexit 69\n").unwrap();
    std::fs::set_permissions(&git, std::fs::Permissions::from_mode(0o755)).unwrap();
    let why = "git fails (`git --version`): git: no license";
    assert_eq!(said(&["self-test", "--out", "reports"], why), keys);
    for e in std::fs::read_dir(dir.join("reports")).unwrap() {
        let name = e.unwrap().file_name().to_string_lossy().into_owned();
        let text = read(&dir, &format!("reports/{name}"));
        if name.ends_with(".md") {
            assert!(
                text.starts_with("# tyr self-test report\n\n**Passed, but "),
                "{text}"
            );
            continue;
        }
        let v: Value = serde_json::from_str(&text).unwrap();
        let keys: Vec<&str> = keys.split(", ").collect();
        let want = json!([{"reason": why, "requirements": keys}]);
        assert_eq!(v["results"]["not_tested"], want);
        assert_eq!(v["results"]["verdict"], "pass");
    }
}

/// <tyr-item id="9b05ff26-8c49-44c9-bd13-263bfbd98e0e" type="integrationtest">
/// `tyr self-test --out FILE.html` with a team's case that fails ends with exit status 1 and prints
/// the head of its report and where the page is, which it writes over an earlier page of tyr's: the
/// page says that the run and the case failed and what differed, and which case passed.
/// <tyr-link type="verifies" target="5823107c-48c2-4a00-a398-883acb6ff23e"></tyr-link>
/// <tyr-link type="verifies" target="498ed0cd-a415-4db2-85bc-fe159730a57a"></tyr-link>
/// </tyr-item>
#[test]
fn self_test_writes_a_page() {
    let t = tempfile::tempdir().unwrap();
    let dir = real_path(t.path());
    for name in ["good", "wrong"] {
        let case = dir.join("acc").join(name);
        copy_dir(&tyrs_cases().join("fingerprint-differs"), &case);
    }
    let expected = dir.join("acc").join("wrong").join("expected.json");
    let text = std::fs::read_to_string(&expected).unwrap();
    std::fs::write(&expected, wrong_line(&text)).unwrap();
    let d = example();
    let earlier = tyr(d.path(), &["report", "--format", "html"]).stdout;
    std::fs::write(dir.join("r.html"), earlier).unwrap();
    let r = tyr(&dir, &["self-test", "--cases", "acc", "--out", "r.html"]);
    assert_eq!(r.code, 1, "{}{}", r.stdout, r.stderr);
    assert!(r.stdout.contains("**Verdict: FAIL.** "), "{}", r.stdout);
    assert!(r.stdout.contains("\nwritten: r.html\n"), "{}", r.stdout);
    assert!(!r.stdout.contains("<html"), "{}", r.stdout);
    let page = read(&dir, "r.html");
    for part in [
        "<h1>tyr self-test report</h1>",
        "<b class=\"err\">FAIL</b>",
        "<h3><code>good</code>: <b class=\"ok\">pass</b></h3>",
        "<h3><code>wrong</code>: <b class=\"err\">fail</b></h3>",
        "<del>-       &quot;line&quot;: 1",
        "<h3><code>coverage-any-of</code>: <b class=\"ok\">pass</b></h3>",
    ] {
        assert!(page.contains(part), "{part} in\n{page}");
    }
    assert!(page.ends_with("</html>\n"));
}
