//! Tests of the self-test: what it judges, the cases it carries and what its report says.

use super::*;

/// The control as it must be found.
fn control() -> Control {
    Control {
        noticed: true,
        differences: vec!["check:\n- 10\n+ 9\n".into()],
    }
}

/// The report of a run that found `results`.
fn report(results: Results) -> Report {
    Report {
        results_sha256: digest(&results),
        results,
        run: Run {
            date: utc(0),
            seconds: 1.5,
            binary: "/usr/bin/tyr".into(),
            work: "/tmp/w".into(),
            system: "linux x86_64".into(),
            system_version: None,
            processes: 10,
            team_cases: None,
        },
    }
}

/// The shell script `name` in `dir` that does `body`, written by another process: a program that
/// this one holds open for writing cannot be started, and a child that another test starts
/// meanwhile would hold it too.
#[cfg(unix)]
fn program(dir: &Path, name: &str, body: &str) -> PathBuf {
    let made = Command::new("sh")
        .args([
            "-c",
            "printf '#!/bin/sh\\n%s\\n' \"$2\" > \"$1\" && chmod 755 \"$1\"",
        ])
        .args(["sh", name, body])
        .current_dir(dir)
        .status()
        .unwrap();
    assert!(made.success());
    dir.join(name)
}

/// <tyr-item id="503b8ce4-1273-483e-a42d-39c785a8fd9b" type="unittest">
/// The comparison of the self-test: reports equal but for the order of their keys
/// agree; a report with one line changed differs in that report only, its lines shown
/// as expected (`-`) and given (`+`); the control counts as noticed only when its one
/// wrong line is all that differs; and the exit status wanted is 2 for a project that
/// does not open, 1 for a failed check and, with `--strict`, for a coverage with a rule
/// not met in full, with no items or not checked, or none, and for links to review,
/// else 0.
/// <tyr-link type="verifies" target="2e2285ef-2b00-4062-bbc8-534952059b86"></tyr-link>
/// </tyr-item>
#[test]
fn the_control_must_fail() {
    let want: Value = serde_json::from_str(
        r#"{"check": {"ok": false, "diagnostics": [{"line": 10, "code": "x"}]},
            "info": {"items": 3}}"#,
    )
    .unwrap();
    let reordered: Value = serde_json::from_str(
        r#"{"info": {"items": 3},
            "check": {"diagnostics": [{"code": "x", "line": 10}], "ok": false}}"#,
    )
    .unwrap();
    assert!(differences(&want, &reordered).is_empty());
    let mut got = want.clone();
    got["check"]["diagnostics"][0]["line"] = json!(9);
    let found = differences(&want, &got);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("check:\n"), "{}", found[0]);
    assert!(found[0].contains("-       \"line\": 10\n"), "{}", found[0]);
    assert!(found[0].contains("+       \"line\": 9\n"), "{}", found[0]);
    // The control's wrong line is followed by a comma in its report.
    let control = "check:\n  …\n-       \"line\": 10,\n+       \"line\": 9,\n  …\n";
    assert!(noticed(&[control.to_string()]));
    assert!(!noticed(&[]), "a run that finds nothing proves nothing");
    assert!(!noticed(&[
        control.to_string(),
        "info:\n- 3\n+ 4\n".to_string()
    ]));
    assert!(!noticed(&[
        "check:\n- \"line\": 11,\n+ \"line\": 9,\n".to_string()
    ]));
    assert_eq!(wanted_codes(&want, false, false), [1, 0, 0]);
    let open = json!({"open": {"error": "invalid model"}});
    assert_eq!(wanted_codes(&open, true, true), [2, 2, 2, 2]);
    // With --strict, coverage and the list of links to review are gates too.
    let rule = |covered: u64, total: u64| json!({"covered": covered, "total": total});
    let gates = |rules: Value, links: Value| {
        let v = json!({"check": {"ok": true}, "coverage": {"rules": rules},
            "info": {}, "review": {"links": links}});
        (wanted_codes(&v, true, false), wanted_codes(&v, true, true))
    };
    let met = json!([rule(2, 2)]);
    assert_eq!(gates(met.clone(), json!([])), (vec![0; 4], vec![0; 4]));
    assert_eq!(gates(json!([rule(1, 2)]), json!([])).1, [0, 1, 0, 0]);
    assert_eq!(gates(json!([rule(0, 0)]), json!([])).1, [0, 1, 0, 0]);
    assert_eq!(gates(json!([]), json!([])).1, [0, 1, 0, 0]);
    // Known gaps pass, and only as many as are listed.
    let mut known = rule(1, 3);
    known["known_gaps"] = json!([{"reason": "x", "count": 1}]);
    assert_eq!(gates(json!([known]), json!([])).1, [0, 1, 0, 0]);
    known["known_gaps"] = json!([{"reason": "x", "count": 1}, {"reason": "y", "count": 1}]);
    assert_eq!(gates(json!([known]), json!([])).1, [0, 0, 0, 0]);
    let mut unavailable = rule(2, 2);
    unavailable["unavailable"] = json!(["up"]);
    assert_eq!(gates(json!([unavailable]), json!([])).1, [0, 1, 0, 0]);
    assert_eq!(gates(met, json!([{"state": "suspect"}])).1, [0, 0, 0, 1]);
}

/// <tyr-item id="2b2c4f04-5052-4b5f-b24a-b603fc3364fa" type="unittest">
/// The cases the self-test carries are those of the index, and the other way round:
/// every case directory and every case built at run time (`run-time/NAME`) has its
/// item in `validation/index.json`, and every case of the index but `*` is a directory
/// carried or a case built; the control is carried apart; a case's `args` split
/// between the commands that take them, as the cases' harness splits them, `--strict`
/// given to `coverage` and `review --list` too.
/// <tyr-link type="verifies" target="2e2285ef-2b00-4062-bbc8-534952059b86"></tyr-link>
/// </tyr-item>
#[test]
fn the_cases_carried_are_the_index() {
    let index: Index = serde_json::from_str(embedded::INDEX).unwrap();
    let mut carried: Vec<String> = embedded_cases("cases").into_keys().collect();
    carried.extend(built::all().iter().map(|b| format!("{RUN_TIME}{}", b.name)));
    carried.sort();
    let mut indexed: Vec<String> = (index.cases.iter())
        .map(|c| c.case.clone())
        .filter(|c| c != EVERY_CASE)
        .collect();
    indexed.sort();
    assert_eq!(carried, indexed);
    let control = embedded_cases("control");
    assert_eq!(control.keys().collect::<Vec<_>>(), ["control"]);
    assert!(
        control["control"]
            .iter()
            .any(|(f, _)| *f == "expected.json")
    );
    let args: Vec<String> = ["--strict", "--type", "req", "a.md", "--rule", "verifies"]
        .map(String::from)
        .to_vec();
    let split: Vec<(&str, Vec<String>)> = commands(&args, true).unwrap();
    let as_str = |v: &Vec<String>| v.join(" ");
    assert_eq!(as_str(&split[0].1), "check --strict a.md");
    assert_eq!(
        as_str(&split[1].1),
        "coverage --strict --type req a.md --rule verifies"
    );
    assert_eq!(as_str(&split[2].1), "info a.md");
    assert_eq!(as_str(&split[3].1), "review --list --strict");
    let typo = commands(&["--stric".to_string()], false).unwrap_err();
    assert!(typo.to_string().contains("do not take --stric"), "{typo}");
}

/// <tyr-item id="88af0dd8-49f5-4a9f-a1c1-12a2f9711f38" type="unittest">
/// The self-test's report: its date in UTC; a results digest that the date,
/// duration, paths and system do not change, and a case's verdict does; and Markdown
/// whose head names the binary, the cases and the verdict, and lists each use with its
/// requirements and every case with its verdict, title and the requirements it
/// verifies, its description named as its item in `validation/cases.md`. Cases that
/// could not be run, as where git cannot be, are listed as not run and fail neither a
/// requirement nor the verdict; the report starts with how many requirements were not
/// tested so, why and which, counted from the run: the reasons apart where there are
/// several, one of which some cases ran left out and named as tested in part, a team's
/// cases that were not run counted beside them. A run that fails says the same, and one
/// that tested all says nothing of it.
/// <tyr-link type="verifies" target="5823107c-48c2-4a00-a398-883acb6ff23e"></tyr-link>
/// <tyr-link type="verifies" target="2e2285ef-2b00-4062-bbc8-534952059b86"></tyr-link>
/// </tyr-item>
#[test]
fn the_report_names_what_ran() {
    assert_eq!(utc(0), "1970-01-01T00:00:00Z");
    assert_eq!(utc(951_782_400), "2000-02-29T00:00:00Z");
    assert_eq!(utc(1_797_157_443), "2026-12-13T10:24:03Z");
    let index: Index = serde_json::from_str(embedded::INDEX).unwrap();
    let found = |verdict_wrong: bool| -> Vec<Found> {
        let mut found = Vec::new();
        for c in index.cases.iter().filter(|c| c.case != EVERY_CASE) {
            for run in [1, 2] {
                let wrong = match verdict_wrong && c.case == "coverage-any-of" {
                    true => vec!["coverage:\n- 1\n+ 2\n".to_string()],
                    false => Vec::new(),
                };
                found.push((c.case.clone(), run, Ok((wrong, json!({})))));
            }
        }
        found
    };
    let passing = results(&index, b"tyr", control(), found(false), Vec::new());
    assert_eq!(passing.verdict, "pass");
    let failing = results(&index, b"tyr", control(), found(true), Vec::new());
    assert_eq!(failing.verdict, "fail");
    assert_ne!(digest(&passing), digest(&failing));
    // Cases that could not be run, such as where git cannot be, fail nothing.
    let mut without = found(false);
    for (name, _, r) in &mut without {
        if name.starts_with("report-change-") {
            *r = Err(format!("{}git cannot be run: none", built::NOT_RUN));
        }
    }
    assert!(passing.not_tested.is_empty() && passing.partly_tested.is_empty());
    assert_eq!(report::not_tested(&passing), None);
    // Whether each of a requirement's cases is among `names`, and whether one is.
    let of = |names: &dyn Fn(&str) -> bool| {
        let (mut all, mut some) = (Vec::new(), Vec::new());
        for r in &index.requirements {
            match r.cases.iter().filter(|c| names(c)).count() {
                0 => {}
                n if n == r.cases.len() => all.push(r.key.clone()),
                _ => some.push(r.key.clone()),
            }
        }
        all.sort_by(|a, b| tyr_core::refs::natural_cmp(a, b));
        some.sort_by(|a, b| tyr_core::refs::natural_cmp(a, b));
        (all, some)
    };
    let change = |c: &str| c.starts_with("report-change-");
    let (all, some) = of(&change);
    assert!(!all.is_empty() && !some.is_empty());
    let skipping = results(&index, b"tyr", control(), without, Vec::new());
    assert_eq!(skipping.not_tested.len(), 1);
    assert_eq!(skipping.not_tested[0].requirements, all);
    assert_eq!(skipping.partly_tested[0].requirements, some);
    let said = report::not_tested(&skipping).unwrap();
    let n = all.len();
    let want = format!(
        "passed, but {n} requirements not tested: git cannot be run: none\nnot tested: {}",
        all.join(", ")
    );
    assert_eq!(said, want);
    // Two reasons, a case of a team's not run, and a run that fails.
    let mut two = found(true);
    let only = |r: &&IndexRequirement| match &r.cases[..] {
        [one] => !change(one) && one != EVERY_CASE && one != "coverage-any-of",
        _ => false,
    };
    let lone = index.requirements.iter().find(only).unwrap();
    for (name, _, r) in &mut two {
        if change(name) {
            *r = Err(format!("{}no git", built::NOT_RUN));
        } else if *name == lone.cases[0] {
            *r = Err(format!("{}no links", built::NOT_RUN));
        }
    }
    let team = CaseResult {
        case: "ours".into(),
        title: String::new(),
        verifies: Vec::new(),
        verdict: "not run".into(),
        reason: Some("no git".into()),
        differences: Vec::new(),
        expects_error: false,
    };
    let failing_too = results(&index, b"tyr", control(), two, vec![team]);
    let said = report::not_tested(&failing_too).unwrap();
    let first = said.lines().next().unwrap();
    let (n, reasons) = (n + 1, ["no git; no links", "no links; no git"]);
    let want = reasons.map(|r| {
        format!("failed, and {n} requirements not tested and 1 of your cases not run: {r}")
    });
    assert!(want.iter().any(|w| w == first), "{said}");
    let line = format!("\nnot tested: {} (no links)\n", lone.key);
    assert!(said.contains(&line), "{said}");
    assert!(said.ends_with("\nnot run: `ours`"), "{said}");
    assert_eq!((skipping.verdict.as_str(), skipping.failed), ("pass", 0));
    assert!(skipping.not_run > 0);
    let mut requirements = skipping.uses.iter().flat_map(|u| &u.requirements);
    assert!(requirements.any(|r| r.verdict == "not run"));
    assert_eq!(
        digest(&passing),
        digest(&results(
            &index,
            b"tyr",
            control(),
            found(false),
            Vec::new()
        ))
    );
    let md = report::markdown(&report(skipping));
    assert!(md.contains("**Verdict: PASS.**"), "{md}");
    let start = format!(
        "# tyr self-test report\n\n**Passed, but {} requirements not tested: git cannot be run: none.**\n\n- Not tested: SW-",
        all.len()
    );
    assert!(md.starts_with(&start), "{md}");
    let partly = format!(
        "tested only by the cases that ran here: {}.",
        some.join(", ")
    );
    assert!(md.contains(&partly), "{md}");
    assert!(
        md.contains("\n### `report-change-model`: not run\n"),
        "{md}"
    );
    let md = report::markdown(&report(failing));
    assert!(md.starts_with("# tyr self-test report\n\n- tyr "), "{md}");
    assert!(md.contains("- binary `/usr/bin/tyr`, sha256 `"), "{md}");
    assert!(
        md.contains("**Verdict: FAIL.** The control was noticed; 1 of "),
        "{md}"
    );
    assert!(md.contains("cases failed: `coverage-any-of`"), "{md}");
    assert!(
        md.contains("\n## U3 coverage\n\n| Requirement | Cases | Verdict |\n"),
        "{md}"
    );
    assert!(md.contains("\n### `coverage-any-of`: fail\n"), "{md}");
    assert!(md.contains("coverage:\n\n```diff\n- 1\n+ 2\n```\n"), "{md}");
    assert!(md.contains("\n### `*`: fail\n"), "{md}");
    let cases = &md[md.find("\n## Cases\n").unwrap()..];
    assert!(
        cases.contains("is its item in `validation/cases.md`"),
        "{md}"
    );
    assert!(
        cases.contains(concat!(
            "\n### `outside-item`: pass\n\n",
            "**A link outside any item is a structural error**\n\n",
            "Verifies SW-PARSE-3, SW-PARSE-1.\n",
        )),
        "{md}"
    );
}

/// <tyr-item id="461626cb-718c-48fb-bddb-9ca95a90a5f2" type="unittest">
/// A case passes only where both its runs gave the same reports and exit statuses and neither
/// found anything wrong: a second run with another report or another exit status, or that could
/// not be made, fails the case, what differs named, and with it each requirement it verifies and
/// the verdict; so does a run that found something wrong or could not be made, the second one
/// named where it alone did, and what both found told once. A case that the system cannot build
/// is not run, for its reason, but fails where its second run found something wrong.
/// <tyr-link type="verifies" target="2e2285ef-2b00-4062-bbc8-534952059b86"></tyr-link>
/// </tyr-item>
#[test]
fn two_runs_that_differ_fail_a_case() {
    let gave = |items: u64, code: i32| -> Ran {
        let reports = json!({"info": {"items": items}});
        Ok((Vec::new(), json!({"reports": reports, "codes": [0, code]})))
    };
    let failed = |why: &str| -> Ran { Err(why.to_string()) };
    let wrong = |what: &str| gave(3, 0).map(|(_, v)| (vec![what.to_string()], v));
    assert_eq!(
        verdict_of(&[gave(3, 0), gave(3, 0)]),
        ("pass", None, Vec::new())
    );
    for (first, second, want) in [
        // The reports alone, and the exit statuses alone.
        (
            gave(3, 0),
            gave(4, 0),
            vec![
                "the second run gave other reports:\n",
                "+       \"items\": 4\n",
            ],
        ),
        (
            gave(3, 0),
            gave(3, 1),
            vec!["the second run gave other reports:\n", "+     1\n"],
        ),
        (gave(3, 0), failed("no room"), vec!["run 2: no room"]),
        (failed("no room"), gave(3, 0), vec!["run 1: no room"]),
        (
            failed("no room"),
            failed("no room"),
            vec!["both runs: no room"],
        ),
        (wrong("check: 1"), gave(3, 0), vec!["check: 1"]),
        (
            gave(3, 0),
            wrong("check: 1"),
            vec!["only in the second run: check: 1"],
        ),
        (wrong("check: 1"), wrong("check: 1"), vec!["check: 1"]),
    ] {
        let (verdict, reason, differences) = verdict_of(&[first, second]);
        assert_eq!((verdict, reason), ("fail", None), "{differences:?}");
        assert_eq!(differences.len(), 1, "{differences:?}");
        for part in want {
            assert!(differences[0].contains(part), "{part} in {differences:?}");
        }
    }
    let (_, _, differences) = verdict_of(&[wrong("check: 1"), wrong("info: 2")]);
    assert_eq!(differences, ["check: 1", "only in the second run: info: 2"]);
    let not_run = || failed(&format!("{}no links", built::NOT_RUN));
    for second in [wrong("check: 1"), failed("no room")] {
        assert_eq!(verdict_of(&[not_run(), second]).0, "fail");
    }
    assert_eq!(
        verdict_of(&[not_run(), not_run()]),
        ("not run", Some("no links".to_string()), Vec::new())
    );

    // One such case of the whole run fails it.
    let index: Index = serde_json::from_str(embedded::INDEX).unwrap();
    let verdicts = |second: u64| {
        let mut found = Vec::new();
        for c in index.cases.iter().filter(|c| c.case != EVERY_CASE) {
            let second = if c.case == "coverage-any-of" {
                second
            } else {
                3
            };
            found.push((c.case.clone(), 1, gave(3, 0)));
            found.push((c.case.clone(), 2, gave(second, 0)));
        }
        let results = results(&index, b"tyr", control(), found, Vec::new());
        let failed = (results.uses.iter().flat_map(|u| &u.requirements))
            .filter(|r| r.cases.iter().any(|c| c == "coverage-any-of"))
            .map(|r| r.verdict.clone())
            .collect::<std::collections::BTreeSet<_>>();
        (results.verdict, results.failed, Vec::from_iter(failed))
    };
    assert_eq!(verdicts(3), ("pass".into(), 0, vec!["pass".into()]));
    assert_eq!(verdicts(4), ("fail".into(), 1, vec!["fail".into()]));
}

/// <tyr-item id="adae07fe-a227-450d-bd35-a6e251e40301" type="unittest">
/// An exit status other than the expected one is wrong, a lower one as a higher one, and is named
/// with its command and both numbers; the expected one is not.
/// <tyr-link type="verifies" target="2e2285ef-2b00-4062-bbc8-534952059b86"></tyr-link>
/// </tyr-item>
#[test]
fn any_other_exit_status_is_wrong() {
    // -1 is a command that a signal ended.
    for have in [-1, 0, 1, 2] {
        for want in [0, 1, 2] {
            let said = format!("check: exit status {have}, expected {want}");
            let wrong = (have != want).then_some(said);
            assert_eq!(wrong_status("check", have, want), wrong);
        }
    }
}

/// <tyr-item id="7a5a6915-4e00-4542-b55c-07d6f6561c70" type="unittest">
/// A `check --fix` is right where it took away what it fixes, but for a finding that says what the
/// user is to do first, left the other diagnostics, wherever they stand now, and left nothing for a
/// second one. It is wrong, and what is wrong named, where a code it fixes is still reported, where
/// another diagnostic went, came or reads otherwise, and where the second one changed a file.
/// <tyr-link type="verifies" target="2e2285ef-2b00-4062-bbc8-534952059b86"></tyr-link>
/// </tyr-item>
#[test]
fn a_fix_that_leaves_or_changes_more_is_wrong() {
    let fixed = tyr_core::diagnostic::FIXED_BY_CHECK[0].as_str();
    let found = |list: &[(&str, &str, u32)]| {
        let list: Vec<Value> = (list.iter())
            .map(|(code, message, line)| json!({"code": code, "message": message, "line": line}))
            .collect();
        // Errors all: a check that still has findings ends with exit status 1.
        json!({"ok": list.is_empty(), "diagnostics": list})
    };
    let judged = |before: &Value, after: &Value, fixed: &[&str]| {
        let gave = |v: &Value, fixed: &[&str]| {
            let mut value = v.clone();
            value["fixed"] = json!(fixed);
            let code = i32::from(v["ok"] == json!(false));
            Output { code, value }
        };
        wrong_fix(&[
            gave(before, &[]),
            gave(after, &["a.md"]),
            gave(after, &[]),
            gave(after, fixed),
        ])
    };
    let (mine, other) = ((fixed, "an item", 3), ("broken-link", "no item", 9));
    let before = found(&[mine, other]);
    let (none, one): (&[&str], &[&str]) = (&[], &["a.md"]);
    let moved = found(&[("broken-link", "no item", 12)]);
    assert!(judged(&before, &moved, none).is_empty());
    let left = (fixed, "two items have it: settle that first", 3);
    assert!(tyr_core::diagnostic::left_to_the_user(left.1));
    assert!(judged(&before, &found(&[left, other]), none).is_empty());
    let changed = "check --fix: other diagnostics changed: ";
    for (after, again, want) in [
        (
            before.clone(),
            none,
            format!("check --fix: \"{fixed}\" is still reported: \"an item\""),
        ),
        (found(&[]), none, changed.to_string()),
        (
            found(&[other, ("broken-link", "no file", 1)]),
            none,
            changed.to_string(),
        ),
        (
            found(&[("broken-link", "no file", 9)]),
            none,
            changed.to_string(),
        ),
        (
            moved.clone(),
            one,
            "check --fix: a second --fix changed 1 more files".to_string(),
        ),
    ] {
        let wrong = judged(&before, &after, again);
        assert!(
            matches!(&wrong[..], [w] if w.starts_with(&want)),
            "{want}: {wrong:?}"
        );
    }
}

/// <tyr-item id="35bfdf97-a55f-464e-8a11-75f117821344" type="unittest">
/// Where the check before or after a `check --fix`, the fix or a second one gives an error, no
/// result of a check, or an exit status that its result does not fit, the case fails, also where
/// every finding of the case is one that the fix takes away: the command and its error are named.
/// Findings left and exit status 1 fit, as do none and 0.
/// <tyr-link type="verifies" target="2e2285ef-2b00-4062-bbc8-534952059b86"></tyr-link>
/// </tyr-item>
#[test]
fn a_command_that_goes_wrong_around_a_fix_fails() {
    let fixed = tyr_core::diagnostic::FIXED_BY_CHECK[0].as_str();
    let steps = || {
        let found = json!([{"code": fixed, "message": "an item"}]);
        [
            (1, json!({"ok": false, "diagnostics": found})),
            (0, json!({"ok": true, "diagnostics": [], "fixed": ["a.md"]})),
            (0, json!({"ok": true, "diagnostics": []})),
            (0, json!({"ok": true, "diagnostics": []})),
        ]
        .map(|(code, value)| Output { code, value })
    };
    assert_eq!(wrong_fix(&steps()), Vec::<String>::new());
    let names = [
        "the check before --fix",
        "check --fix",
        "the check after --fix",
        "a second check --fix",
    ];
    for (k, name) in names.iter().enumerate() {
        let result = &steps()[k];
        let (code, value) = (result.code, &result.value);
        for (code, value, want) in [
            (
                2,
                json!({"error": "no room"}),
                "exit status 2, an error: no room".to_string(),
            ),
            (
                101,
                json!({"output": "", "error output": "panicked"}),
                "exit status 101, no result of a check: {".to_string(),
            ),
            (
                0,
                json!({"ok": true}),
                "exit status 0, no result of a check: {".to_string(),
            ),
            (
                1 - code,
                value.clone(),
                format!("exit status {}, expected {code}", 1 - code),
            ),
            (2, value.clone(), format!("exit status 2, expected {code}")),
        ] {
            let mut steps = steps();
            steps[k] = Output { code, value };
            let wrong = wrong_fix(&steps);
            let want = format!("{name}: {want}");
            assert!(wrong[0].starts_with(&want), "{want}: {wrong:?}");
        }
    }
}

/// <tyr-item id="dbcb3cc7-c68e-4f3f-8792-11025bf58906" type="unittest" runs_on="linux, macos">
/// A git that is there and fails at `git --version` makes a case not run, whatever command it was
/// asked first, for the reason git gives, or its exit status where it gives none; one whose
/// `git --version` works and a later command fails makes the case fail, naming the command. A git
/// that is not there is that reason.
/// <tyr-link type="verifies" target="2e2285ef-2b00-4062-bbc8-534952059b86"></tyr-link>
/// </tyr-item>
#[cfg(unix)]
#[test]
fn only_a_git_that_fails_at_all_is_a_reason() {
    let t = tempfile::tempdir().unwrap();
    let dir = t.path();
    let program = |name: &str, body: &str| program(dir, name, body);
    let said = |git: &Path, args: &[&str]| {
        let e = change::git_of(git, dir, args).unwrap_err();
        verdict_of(&[Err(format!("{e:#}")), Err(format!("{e:#}"))])
    };
    let not_run = |why: &str| ("not run", Some(why.to_string()), Vec::new());
    let unlicensed = program("unlicensed", "echo 'git: no license' >&2; exit 69");
    let silent = program("silent", "exit 69");
    for args in [&["--version"][..], &["init", "-q"]] {
        let why = "git fails (`git --version`): git: no license";
        assert_eq!(said(&unlicensed, args), not_run(why));
        let why = "git fails (`git --version`): exit status: 69";
        assert_eq!(said(&silent, args), not_run(why));
        let why = "git is not installed, or not on PATH";
        assert_eq!(said(&dir.join("none"), args), not_run(why));
    }
    let full = program(
        "full",
        "case \" $* \" in *' --version '*) exit 0;; esac; echo 'disk full' >&2; exit 128",
    );
    assert_eq!(change::git_of(&full, dir, &["--version"]).unwrap(), "");
    let (verdict, reason, differences) = said(&full, &["commit", "-qm", "base"]);
    assert_eq!((verdict, reason), ("fail", None));
    assert_eq!(differences[0], "both runs: git commit -qm base: disk full");
}

/// <tyr-item id="42f36e66-7c77-4bce-a13d-01caf983d267" type="unittest">
/// A finished self-test is written and told: with `--out FILE.html` its page is written, also over an
/// earlier page of tyr's, and what is printed is the report's head and where the page is; the page
/// says that the run and the case failed and what differed, and which case passed. With `--out`
/// and a folder it is written as Markdown and JSON. A run that passed and left
/// requirements untested says in its last lines and at the top of what it prints and of the
/// Markdown how many, for what reason and which, and the JSON holds the same; one that tested
/// all says nothing of the kind.
/// <tyr-link type="verifies" target="5823107c-48c2-4a00-a398-883acb6ff23e"></tyr-link>
/// <tyr-link type="verifies" target="498ed0cd-a415-4db2-85bc-fe159730a57a"></tyr-link>
/// </tyr-item>
#[test]
fn a_finished_run_is_written_and_told() {
    let t = tempfile::tempdir().unwrap();
    let dir = t.path();
    let index: Index = serde_json::from_str(embedded::INDEX).unwrap();
    let why = "git fails (`git --version`): git: no license";
    let run = |without_git: bool, team: Vec<CaseResult>| {
        let mut found: Vec<Found> = Vec::new();
        for c in index.cases.iter().filter(|c| c.case != EVERY_CASE) {
            for run in [1, 2] {
                let gave = match without_git && c.case.starts_with("report-change-") {
                    true => Err(format!("{}{why}", built::NOT_RUN)),
                    false => Ok((Vec::new(), json!({}))),
                };
                found.push((c.case.clone(), run, gave));
            }
        }
        report(results(&index, b"tyr", control(), found, team))
    };

    // A page, and over it the page of a run that failed.
    let page = |report: &Report| {
        let file = OutFile::new(Path::new("r.html"), dir, None).unwrap();
        let printed = written(report, Some(file), None, Format::Text).unwrap();
        (
            printed,
            std::fs::read_to_string(dir.join("r.html")).unwrap(),
        )
    };
    let (printed, earlier) = page(&run(false, Vec::new()));
    assert!(printed.contains("**Verdict: PASS.**"), "{printed}");
    assert!(printed.ends_with("\nwritten: r.html\n"), "{printed}");
    assert!(!printed.contains("not tested"), "{printed}");
    assert!(earlier.contains("<b class=\"ok\">PASS</b>"), "{earlier}");
    let team = |name: &str, verdict: &str, differences: &[&str]| CaseResult {
        case: name.into(),
        title: String::new(),
        verifies: Vec::new(),
        verdict: verdict.into(),
        reason: None,
        differences: differences.iter().map(|d| d.to_string()).collect(),
        expects_error: false,
    };
    let differs = "check:\n  …\n-       \"line\": 15,\n+       \"line\": 5,\n";
    let (printed, page) = page(&run(
        false,
        vec![team("good", "pass", &[]), team("wrong", "fail", &[differs])],
    ));
    assert!(printed.starts_with("# tyr self-test report\n"), "{printed}");
    assert!(printed.contains("**Verdict: FAIL.** "), "{printed}");
    assert!(printed.ends_with("\nwritten: r.html\n"), "{printed}");
    for part in ["<html", "## Cases"] {
        assert!(!printed.contains(part), "{printed}");
    }
    for part in [
        "<h1>tyr self-test report</h1>",
        "<b class=\"err\">FAIL</b>",
        "<h3><code>good</code>: <b class=\"ok\">pass</b></h3>",
        "<h3><code>wrong</code>: <b class=\"err\">fail</b></h3>",
        "<del>-       &quot;line&quot;: 15",
        "<h3><code>coverage-any-of</code>: <b class=\"ok\">pass</b></h3>",
    ] {
        assert!(page.contains(part), "{part} in\n{page}");
    }
    assert!(page.starts_with("<!DOCTYPE html>\n") && page.ends_with("</html>\n"));

    // Into a folder, where git fails.
    let untested = run(true, Vec::new());
    let keys = untested.results.not_tested[0].requirements.clone();
    let (n, list) = (keys.len(), keys.join(", "));
    assert!(n > 1, "{list}");
    let out = dir.join("reports");
    let printed = written(&untested, None, Some(&out), Format::Text).unwrap();
    let start = format!(
        "# tyr self-test report\n\n**Passed, but {n} requirements not tested: {why}.**\n\n\
         - Not tested: {list}\n"
    );
    assert!(printed.starts_with(&start), "{printed}");
    let end = format!("\npassed, but {n} requirements not tested: {why}\nnot tested: {list}\n");
    assert!(printed.ends_with(&end), "{printed}");
    assert!(!printed.contains("## Cases"), "{printed}");
    let base = format!("tyr-self-test-{}-{TARGET}", env!("CARGO_PKG_VERSION"));
    let (md, js) = (
        out.join(format!("{base}.md")),
        out.join(format!("{base}.json")),
    );
    let places = format!("\nwritten: {}\n         {}\n", md.display(), js.display());
    assert!(printed.contains(&places), "{printed}");
    let text = std::fs::read_to_string(md).unwrap();
    assert!(text.starts_with(&start), "{text}");
    assert!(text.contains("\n## Cases\n"), "{text}");
    let text = std::fs::read_to_string(js).unwrap();
    let json: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(json["results"]["verdict"], "pass");
    let want = json!([{"reason": why, "requirements": keys}]);
    assert_eq!(json["results"]["not_tested"], want);
    // Printed whole where no file is asked for, the note last.
    let printed = written(&untested, None, None, Format::Text).unwrap();
    assert!(printed.starts_with(&start) && printed.contains("\n## Cases\n"));
    assert!(printed.ends_with(&end), "{printed}");
}

/// <tyr-item id="a4a147d2-465e-49d0-8ef0-1126685ef970" type="unittest" runs_on="linux, macos">
/// A tyr that gives every report as expected but always ends with exit status 0 fails each kind of
/// case that expects another one (check, a change, links reviewed in an earlier version, a run on
/// another commit), and one whose `check --fix` takes nothing away fails the case whose
/// diagnostic it should. Without git only the first kind is tried.
/// <tyr-link type="verifies" target="2e2285ef-2b00-4062-bbc8-534952059b86"></tyr-link>
/// </tyr-item>
#[cfg(unix)]
#[test]
fn a_tyr_that_always_exits_0_fails_the_cases() {
    let t = tempfile::tempdir().unwrap();
    let dir = t.path();
    // Stands in for tyr: it gives the report kept beside it for the command.
    let env = Env {
        exe: program(dir, "tyr", "cat \"${0%/*}/$1.json\""),
        config: dir.join("config.yml"),
        runtime: dir.join("runtime"),
        state: dir.join("state"),
        processes: Default::default(),
    };
    let wrong = |name: &str, expected: Value| {
        for (command, report) in expected.as_object().unwrap() {
            std::fs::write(dir.join(format!("{command}.json")), report.to_string()).unwrap();
        }
        let files = [
            ("expected.json", expected.to_string()),
            ("base/tyr-model.yaml", String::new()),
            ("tyr-model.yaml", String::new()),
            ("a.log", "x\n".to_string()),
        ];
        let files = files.map(|(f, text)| (f.to_string(), text.into_bytes()));
        let case = Case::from_files(name, files.to_vec(), false).unwrap();
        let ran = run_case(&env, &case, &dir.join("runs").join(name));
        ran.map(|(wrong, _)| wrong).map_err(|e| format!("{e:#}"))
    };
    let fixed = tyr_core::diagnostic::FIXED_BY_CHECK[0].as_str();
    let found = json!([{"code": fixed, "message": "an item"}]);
    let plain = json!({"check": {"ok": false, "diagnostics": found}, "coverage": {}, "info": {}});
    let left = format!("check --fix: \"{fixed}\" is still reported: \"an item\"");
    // Around the fix too, in the order the commands run.
    let want: Vec<String> = [
        "check",
        "the check before --fix",
        "check --fix",
        "the check after --fix",
        "a second check --fix",
    ]
    .map(|step| format!("{step}: exit status 0, expected 1"))
    .into_iter()
    .chain([left])
    .collect();
    assert_eq!(wrong("plain", plain), Ok(want));
    let error = json!({"error": "no such revision"});
    for (name, expected, want) in [
        (
            "report-change-x",
            json!({"report": error, "since": error}),
            vec![
                "report: exit status 0, expected 2",
                "since: exit status 0, expected 2",
            ],
        ),
        (
            "review-x",
            json!({"args": ["--strict"], "review": {"links": [{"state": "suspect"}]}}),
            vec!["review: exit status 0, expected 1"],
        ),
        (
            "events-change-x",
            json!({"args": ["--events", "a.log"], "events": {"ok": false}, "report": {}}),
            vec!["events: exit status 0, expected 1"],
        ),
    ] {
        match wrong(name, expected) {
            Err(e) if e.starts_with(built::NOT_RUN) => return,
            wrong => assert_eq!(wrong, Ok(want.iter().map(|w| w.to_string()).collect())),
        }
    }
}

/// <tyr-item id="2e265b55-fcb0-44c9-a60e-f6c927b157d9" type="unittest">
/// `--bless` writes nothing for a team's case of which a command gave output that is not JSON, and
/// fails it, naming the command and what it gave, also where the case expects an error.
/// <tyr-link type="verifies" target="d7b345ac-99cc-4215-bab1-57a0b50e973b"></tyr-link>
/// </tyr-item>
#[test]
fn output_that_is_no_report_is_not_blessed() {
    let t = tempfile::tempdir().unwrap();
    std::fs::create_dir(t.path().join("mine")).unwrap();
    let options = Options {
        out: None,
        work: None,
        cases: Some(t.path().into()),
        bless: true,
        events: None,
    };
    let blessed = |expected: Value, info: Value| {
        let case = Case {
            name: "mine".into(),
            files: Vec::new(),
            expected,
        };
        let given = json!({"reports": {"check": {"error": "no room"}, "info": info}});
        let found = [1, 2].map(|run| ("mine".to_string(), run, Ok((Vec::new(), given.clone()))));
        let mut results = team_results(&[case], found.into(), &options).unwrap();
        let written = t.path().join("mine").join("expected.json").exists();
        (results.remove(0), written)
    };
    let broken = json!({"output": "", "error output": "panicked"});
    for expected in [json!({}), json!({"expects": "error"})] {
        let (result, written) = blessed(expected, broken.clone());
        assert_eq!((result.verdict.as_str(), written), ("fail", false));
        let said = &result.differences[0];
        assert!(said.starts_with("`tyr info` gave no JSON: "), "{said}");
        assert!(said.contains("panicked"), "{said}");
    }
    let (result, written) = blessed(json!({"expects": "error"}), json!({"items": 3}));
    assert_eq!((result.verdict.as_str(), written), ("blessed", true));
}
