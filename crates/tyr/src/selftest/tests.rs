//! Tests of the self-test: what it judges, the cases it carries and what its report says.

use super::*;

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
    let control = || Control {
        noticed: true,
        differences: vec!["check:\n- 10\n+ 9\n".into()],
    };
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
    let report = |results| Report {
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
    };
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
