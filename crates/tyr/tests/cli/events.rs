//! `tyr events`: what a run's events say of the items they annotate.

use super::*;

/// <tyr-item id="ab52a620-2171-4164-aefc-f5dfe58338f8" type="integrationtest">
/// On the example's run (a log and an XML file, named or by a glob): the test results
/// under their label, the sources, each test with its outcome and its events, the status
/// of each requirement through `verifies` with the failing one first, and the counts;
/// exit 0, and 1 with `--strict` since one fails; the same as JSON; the tests without a
/// result counted, one that links to nothing named; a file with an event before any source
/// exits 1 with `event-no-source` alone, and nothing is judged.
/// <tyr-link type="verifies" target="27cbc78d-7c38-43b9-a4b2-535445d01cd7"></tyr-link>
/// <tyr-link type="verifies" target="1fcbed7c-968e-4e8d-92be-cb7409a2aa8d"></tyr-link>
/// </tyr-item>
#[test]
fn events_of_the_example() {
    let d = example();
    let p = d.path();
    let r = tyr(
        p,
        &["events", "test-results/run.log", "test-results/hil.xml"],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let out = &r.stdout;
    assert!(
        out.starts_with("Test results (testrun, 5 events)\n"),
        "{out}"
    );
    for want in [
        "    [1] ci-run  commit 3f9a1c2e, environment linux-x86_64, simulated pedal, 2026-12-15T10:02Z, 1 more field in the file  test-results/run.log:1  3 events on 3 targets\n",
        "    fail  4a31d54d test  The brake light output follows the actuator command.\n",
        "      [1] fail (failed)  environment linux-x86_64, simulated pedal, 2026-12-15T10:02Z, note light off 30 ms after the actuator command  test-results/run.log:11\n",
        "      [2] not concluded (skipped)  environment hil-rig-2, 2026-12-15T11:40Z, note rig without a light output  test-results/hil.xml:5\n",
        "  through verifies:\n    fail  SW-BRK-2 53f01fb8 sw_req  Brake light output  ← 4a31d54d fail\n",
        "  3 targets: 1 fail, 2 pass; 4 items through verifies: 1 fail, 3 pass\n",
        "not all pass: 5 events in 2 files; 0 errors, 0 warnings; --strict fails on it\n",
    ] {
        assert!(out.contains(want), "{want}\n{out}");
    }
    // One log only, and a test that verifies nothing.
    write_file(
        p,
        "test-results/one.log",
        concat!(
            "<tyr-event-source type=\"ci-run\" commit=\"3f9a1c2e\" environment=\"x\"/>\n",
            "<tyr-event target=\"4a31d54d-6205-4eeb-931e-fb5d033a8e4b\" status=\"passed\"/>\n"
        ),
    );
    write_file(
        p,
        "tests/loose.md",
        "<tyr-item type=\"test\" id=\"0a0a0a0a-0000-4000-8000-000000000001\">\n\nA test of nothing.\n\n</tyr-item>\n",
    );
    let one = tyr(p, &["events", "test-results/one.log"]);
    assert!(
        one.stdout.contains(
            "  1 target: 1 pass; 3 without a result, 1 of them with no verifies link: 0a0a0a0a; "
        ),
        "{}",
        one.stdout
    );
    std::fs::remove_file(p.join("test-results/one.log")).unwrap();
    std::fs::remove_file(p.join("tests/loose.md")).unwrap();
    let glob = tyr(p, &["events", "test-results/*", "--strict"]);
    assert_eq!(glob.code, 1, "{}", glob.stdout);
    assert!(
        glob.stdout
            .ends_with("failed: 5 events in 2 files; 0 errors, 0 warnings; not all pass\n"),
        "{}",
        glob.stdout
    );
    let j = tyr(
        p,
        &[
            "events",
            "test-results/run.log",
            "--type",
            "testrun",
            "--format",
            "json",
        ],
    )
    .json();
    assert_eq!(j["types"][0]["label"], "Test results");
    assert_eq!(j["types"][0]["through"][0]["items"][0]["status"], "fail");
    assert_eq!(j["types"][0]["counts"], json!({"fail": 1, "pass": 2}));
    assert_eq!(
        j["files"][0]["sha256"],
        json!(tyr_core::model::sha256_hex(
            read(p, "test-results/run.log").as_bytes()
        ))
    );
    write_file(
        p,
        "test-results/early.log",
        "<tyr-event target=\"1cb97a70-cc5a-4ccf-91ee-d78f779ec5da\" status=\"passed\"/>\n",
    );
    let r = tyr(p, &["events", "test-results/early.log"]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(
        r.stdout
            .contains("test-results/early.log:1:1: error[event-no-source]: ")
            // Its type is not known either: no second error, and nothing judged.
            && r.stdout.contains("failed: 1 event in 1 file; 1 error, 0 warnings")
            && !r.stdout.contains("Test results"),
        "{}",
        r.stdout
    );
}

/// <tyr-item id="e2fdc287-5638-46df-9eaf-c0c4ea8bd49d" type="integrationtest">
/// `tyr report --events` adds the events' verdict with the test results' counts, a
/// section headed by the label with the targets and the requirements' statuses, and each
/// file with its SHA-256 in the manifest, in Markdown and JSON; `--section events` needs
/// `--events`, and a change report (`--base`) refuses it.
/// <tyr-link type="verifies" target="572c1f3b-5857-4a7f-b0ec-1fc6649993f4"></tyr-link>
/// </tyr-item>
#[test]
fn report_with_events() {
    let d = example();
    let p = d.path();
    let args = [
        "report",
        "--events",
        "test-results/run.log",
        "--events",
        "test-results/hil.xml",
    ];
    let r = tyr(p, &args);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let md = &r.stdout;
    let sha = tyr_core::model::sha256_hex(read(p, "test-results/hil.xml").as_bytes());
    for want in [
        " · **Events:** not all pass (0 errors, 0 warnings) · **Test results:** 1 fail, 2 pass; through verifies: 1 fail, 3 pass\n".to_string(),
        format!("| events | `test-results/hil.xml` sha256 `{sha}` |\n"),
        "<details><summary>Test results (3 targets: 1 fail, 2 pass; 4 items through verifies: 1 fail, 3 pass)</summary>".to_string(),
        "| **SW-BRK-2** Brake light output | fail | 4a31d54d fail | not known: no version control |\n".to_string(),
    ] {
        assert!(md.contains(&want), "{want}\n{md}");
    }
    let mut json_args = args.to_vec();
    json_args.extend(["--format", "json"]);
    let j = tyr(p, &json_args).json();
    assert_eq!(
        j["manifest"]["event_files"][1],
        json!({"file": "test-results/hil.xml", "sha256": sha})
    );
    assert_eq!(
        j["verdict"]["events"]["types"][0]["outcomes"],
        json!({"fail": 1, "pass": 2})
    );
    assert_eq!(j["events"]["types"][0]["label"], "Test results");
    let r = tyr(p, &["report", "--section", "events"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains("the section 'events' needs --events"),
        "{}",
        r.stderr
    );
    let r = tyr(
        p,
        &[
            "report",
            "--base",
            "HEAD",
            "--events",
            "test-results/run.log",
        ],
    );
    assert_eq!(r.code, 2, "{}", r.stderr);
    assert!(
        r.stderr.contains("give --since REV instead of --base REV"),
        "{}",
        r.stderr
    );
}

/// <tyr-item id="84b8ed3d-520b-45a9-b2ef-6e5f9aaa5eac" type="integrationtest">
/// `tyr info --events` says how far the project is with what the run says of it, the command that
/// lists it, and the same counts as `tyr report --events`; it ends with status 0 though a test
/// failed, also limited to a path, where it says that the whole run is counted. Files that are
/// not there it refuses as `tyr events` does, with its exit status.
/// <tyr-link type="verifies" target="027891f4-2171-4752-b2bc-eaa976262ea7"></tyr-link>
/// </tyr-item>
#[test]
fn info_with_events() {
    let d = example();
    let p = d.path();
    let run = [
        "--events",
        "test-results/run.log",
        "--events",
        "test-results/hil.xml",
    ];
    let info = |more: &[&str]| tyr(p, &[&["info"], &run[..], more].concat());
    let r = info(&[]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let want = concat!(
        "Tested      4 items: 3 pass, 1 fail  (`tyr events test-results/run.log test-results/hil.xml --strict`)\n",
        "            commit 3f9a1c2\n",
        "To review ",
    );
    assert!(r.stdout.contains(want), "{}", r.stdout);
    let r = info(&["requirements"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let whole = "commit 3f9a1c2, the whole run, also outside the paths given\n";
    assert!(r.stdout.contains(whole), "{}", r.stdout);
    // The commands count the same part.
    for command in [
        "(`tyr coverage requirements/`)",
        "(`tyr check requirements/`)",
    ] {
        assert!(r.stdout.contains(command), "{}", r.stdout);
    }
    let j = info(&["--format", "json"]).json();
    let report = tyr(p, &[&["report"], &run[..], &["--format", "json"]].concat()).json();
    assert_eq!(j["tested"]["types"], report["verdict"]["events"]["types"]);
    assert_eq!(j["tested"]["files"], report["manifest"]["event_files"]);
    assert_eq!(
        j["tested"]["types"][0]["through"],
        json!({"verifies": {"fail": 1, "pass": 3}})
    );
    let gone = |command: &[&str]| {
        let r = tyr(p, command);
        (r.code, r.stderr)
    };
    let (code, why) = gone(&["info", "--events", "gone.log"]);
    assert_ne!(code, 0);
    assert_eq!((code, why), gone(&["events", "gone.log"]));
}

/// <tyr-item id="852f0aa9-36e3-40ca-a2c6-c3eac6cec3cc" type="integrationtest">
/// Of two result files that a shell made of an unquoted pattern after `--events`, `tyr
/// report` refuses the second, which holds no item, with exit status 2 and commands that
/// read both, which do; so for a file of another name or outside the project. The pattern
/// itself, which a shell on Windows hands over as it is, is read whole, and a directory, a
/// file with items and a pattern stay what the report is limited to.
/// <tyr-link type="verifies" target="572c1f3b-5857-4a7f-b0ec-1fc6649993f4"></tyr-link>
/// </tyr-item>
#[test]
fn report_refuses_a_result_file_as_its_scope() {
    let d = example();
    let p = d.path();
    let log = read(p, "test-results/run.log");
    write_file(p, "logs/a.log", &log);
    write_file(p, "logs/b 2.log", &log);
    let r = tyr(p, &["report", "--events", "logs/a.log", "logs/b 2.log"]);
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert_eq!(
        r.stderr,
        "error: logs/b 2.log holds no item to report on. To read it as events too, give the \
         pattern in quotes (`tyr report --events \"logs/*.log\"`), or give each file by itself \
         (`tyr report --events logs/a.log --events \"logs/b 2.log\"`)\n"
    );
    let files = |args: &[&str]| {
        let mut all = vec!["report", "--format", "json", "--events"];
        all.extend(args);
        let r = tyr(p, &all);
        assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
        let j = r.json();
        let n = j["manifest"]["event_files"].as_array().unwrap().len();
        (n, j["scope"].clone())
    };
    // What the refusal says, and an unexpanded pattern.
    assert_eq!(files(&["logs/*.log"]), (2, json!(null)));
    assert_eq!(
        files(&["logs/a.log", "--events", "logs/b 2.log"]),
        (2, json!(null))
    );
    // Every --events given is in what the refusal says.
    let r = tyr(
        p,
        &[
            "report",
            "--events",
            "test-results/run.log",
            "--events",
            "logs/a.log",
            "logs/b 2.log",
        ],
    );
    assert!(
        r.code == 2
            && r.stderr.contains(
                "`tyr report --events test-results/run.log --events \"logs/*.log\"`), or"
            )
            && r.stderr
                .contains("run.log --events logs/a.log --events \"logs/b 2.log\"`)"),
        "{}",
        r.stderr
    );
    // Documents a shell lists, one of them without an item, are a scope; alone it is not,
    // nor with an event in it.
    write_file(p, "requirements/index.md", "# Contents\n");
    let (index, brake) = ("requirements/index.md", "requirements/system/brake.md");
    assert_eq!(
        files(&["logs/*.log", index, brake]),
        (2, json!([index, brake]))
    );
    let code =
        |paths: &[&str]| tyr(p, &[&["report", "--events", "logs/a.log"], paths].concat()).code;
    assert_eq!(code(&[index]), 2);
    write_file(p, index, &log);
    assert_eq!(code(&[index, brake]), 2);
    std::fs::remove_file(p.join(index)).unwrap();
    // A scope that holds items, and a pattern, stay one.
    for (scope, label) in [
        ("requirements", "requirements/"),
        (
            "requirements/system/brake.md",
            "requirements/system/brake.md",
        ),
        ("requirements/**/*.md", "requirements/**/*.md"),
    ] {
        assert_eq!(files(&["logs/*.log", scope]), (2, json!([label])));
    }
    // Another name, and a file outside the project: no pattern to offer.
    let outside = d.path().parent().unwrap().join("tyr-outside.txt");
    std::fs::write(&outside, &log).unwrap();
    for left in ["test-results/hil.xml", outside.to_str().unwrap()] {
        let r = tyr(p, &["report", "--events", "logs/a.log", left]);
        assert_eq!(r.code, 2, "{}", r.stdout);
        assert!(
            r.stderr.contains(&format!("{left} holds no item"))
                && r.stderr.contains("too, give each file by itself"),
            "{}",
            r.stderr
        );
    }
    // Without --events a file is a scope as before.
    assert_eq!(tyr(p, &["report", "logs/a.log"]).code, 0);
}

/// <tyr-item id="5de684b2-aef4-4c7e-85ca-fceaa074cead" type="integrationtest">
/// The last line of `tyr report --events` starts with the worst of the check's verdict and
/// the run's, in the words of its first line, and names both, with exit status 0: a run
/// that passes, one with a failed test (also with `--strict`), files without an event, an
/// error in the events, and a check that fails over a run that passes. Without `--events`
/// it is the check's alone.
/// <tyr-link type="verifies" target="572c1f3b-5857-4a7f-b0ec-1fc6649993f4"></tyr-link>
/// <tyr-link type="verifies" target="14f064d0-edc7-499f-8e5d-2731fce958be"></tyr-link>
/// </tyr-item>
#[test]
fn report_ends_with_the_worst_verdict() {
    let d = example();
    let p = d.path();
    let log = read(p, "test-results/run.log");
    write_file(p, "pass.log", &log.replace("\"failed\"", "\"passed\""));
    write_file(p, "none.log", "Nothing was run.\n");
    write_file(p, "cut.log", &log.replacen("3.30\"/>", "3.30\">", 1));
    let run = |args: &[&str]| {
        let mut all = vec!["report"];
        all.extend(args);
        let r = tyr(p, &all);
        assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
        r.stdout
    };
    let ends = |args: &[&str], events: &str, last: &str| {
        let out = run(args);
        assert_eq!(out.lines().last(), Some(last), "{args:?}");
        let head = out.lines().find(|l| l.starts_with("**Check")).unwrap();
        assert!(head.contains(events), "{args:?}: {head}");
    };
    assert_eq!(run(&[]).lines().last(), Some("ok: 0 errors, 0 warnings"));
    ends(
        &["--events", "pass.log"],
        " · **Events:** ok (0 errors, 0 warnings) · ",
        "ok: check ok (0 errors, 0 warnings); events ok (0 errors, 0 warnings)",
    );
    let failed = ["--events", "test-results/run.log"];
    ends(
        &failed,
        " · **Events:** not all pass (0 errors, 0 warnings) · ",
        "not all pass: check ok (0 errors, 0 warnings); events not all pass (0 errors, 0 warnings)",
    );
    ends(
        &[&failed[..], &["--strict"]].concat(),
        " · **Events --strict:** failed (0 errors, 0 warnings) · ",
        "failed: check --strict ok (0 errors, 0 warnings); events --strict failed (0 errors, 0 warnings)",
    );
    ends(
        &["--events", "none.log"],
        " · **Events:** none found in 1 file",
        "no events: check ok (0 errors, 0 warnings); no events in 1 file",
    );
    ends(
        &["--events", "none.log", "--strict"],
        " · **Events --strict:** failed: none found in 1 file",
        "failed: check --strict ok (0 errors, 0 warnings); events --strict failed: none found in 1 file",
    );
    ends(
        &["--events", "cut.log"],
        " · **Events:** failed (1 error, 0 warnings) · ",
        "failed: check ok (0 errors, 0 warnings); events failed (1 error, 0 warnings)",
    );
    // The check's own failure is not hidden by a run that passes. The run is warned of the
    // place that could not be read.
    write_file(p, "requirements/more.md", "A misspelt <tyr-itme>.\n");
    let out = run(&["--events", "pass.log"]);
    let last = out.lines().last().unwrap();
    assert!(
        last.starts_with("failed: check failed (")
            && last.ends_with("; events ok (0 errors, 1 warning)"),
        "{last}"
    );
}

/// <tyr-item id="cd647d8f-9be1-4b10-99a9-c21c789897af" type="integrationtest">
/// `--summary` on the example's run starts with the requirement that fails, below it its test
/// and the results of it that do not pass, each with its run, its note and its place; then it
/// counts the sources and the rest, and ends in the same last line and exit status as without
/// it; in JSON the passing ones are counted as `left_out`.
/// <tyr-link type="verifies" target="c44b2a0b-1b50-41bf-84ab-7183ffd6b9b5"></tyr-link>
/// <tyr-link type="verifies" target="db6e49d4-3cc0-4d5e-a0b1-9f394e143a8f"></tyr-link>
/// </tyr-item>
#[test]
fn events_summary() {
    let d = example();
    let p = d.path();
    let r = tyr(p, &["events", "test-results/*", "--strict", "--summary"]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    let out = &r.stdout;
    let start = concat!(
        "open, and why:\n",
        "  fail (1):\n",
        "    SW-BRK-2  Brake light output\n",
        "      4a31d54d fail  The brake light output follows the actuator command.  (1 of 2 results failed, 1 not concluded)\n",
        "        linux-x86_64, simulated pedal  fail (failed)  2026-12-15T10:02Z, note light off 30 ms after the actuator command  test-results/run.log:11\n",
        "        hil-rig-2  not concluded (skipped)  2026-12-15T11:40Z, note rig without a light output  test-results/hil.xml:5\n",
        "Test results (testrun, 5 events)\n",
        "  2 sources: ci-run; 2 to 3 events each, the fewest: test-results/hil.xml:3\n",
        "  3 targets: 1 fail, 2 pass; 4 items through verifies: 1 fail, 3 pass\n",
    );
    assert!(out.starts_with(start), "{out}");
    let last = |t: &str| t.lines().last().unwrap().to_string();
    assert_eq!(
        last(out),
        "failed: 5 events in 2 files; 0 errors, 0 warnings; not all pass"
    );
    let whole = tyr(p, &["events", "test-results/*", "--strict"]);
    assert_eq!((last(&whole.stdout), whole.code), (last(out), 1));
    for item in ["SW-BRK-1", "1cb97a70"] {
        assert!(whole.stdout.contains(item) && !out.contains(item), "{out}");
    }
    let j = tyr(
        p,
        &["events", "test-results/*", "--summary", "--format", "json"],
    )
    .json();
    let t = &j["types"][0];
    assert_eq!(t["targets"].as_array().unwrap().len(), 1, "{t}");
    assert_eq!(t["left_out"], 2);
    assert_eq!(t["through"][0]["items"].as_array().unwrap().len(), 1);
    assert_eq!(t["through"][0]["left_out"], 3);
    assert_eq!(t["counts"], json!({"fail": 1, "pass": 2}));
    let whole = tyr(p, &["events", "test-results/*", "--format", "json"]).json();
    assert!(whole["types"][0].get("left_out").is_none());
}

/// <tyr-item id="3e7b1d94-2a6c-4f58-9c03-8b5e7a1d6f42" type="integrationtest">
/// With an `out_of_scope` rule in the example's model (the light tests on a rig without
/// a light output): `tyr events` on the rig's file lists the rule with its reason, the
/// sources it holds for and its items, shows the requirement whose only test did not
/// run there as out of scope by that rule, keeps the light test that wrote a skipped
/// event not concluded, and `--strict --summary` still fails on it; with the CI log
/// too, no rule holds for its source and the statuses are as without the rule;
/// `report --events` shows the rule and the status, and `tyr model` the rule.
/// <tyr-link type="verifies" target="f138a668-6288-43aa-b7f0-ec3b6d3060d1"></tyr-link>
/// </tyr-item>
#[test]
fn events_out_of_scope() {
    let d = example();
    let p = d.path();
    let model = read(p, "tyr-model.yaml");
    let at =
        "      through: [verifies]          # each requirement passes when all its tests pass\n";
    assert!(model.contains(at));
    let rule = concat!(
        "    out_of_scope:\n",
        "      - items: 'type == \"test\" && title.contains(\"light\")'\n",
        "        sources: 'environment == \"hil-rig-2\"'\n",
        "        reason: The rig has no light output.\n",
    );
    write_file(
        p,
        "tyr-model.yaml",
        &model.replace(at, &format!("{at}{rule}")),
    );
    let r = tyr(p, &["events", "test-results/hil.xml"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    for want in [
        concat!(
            "  out of scope:\n",
            "    (a) items `type == \"test\" && title.contains(\"light\")` in runs where `environment == \"hil-rig-2\"`\n",
            "        The rig has no light output.\n",
            "        holds for sources [1]; 1 item out of scope\n",
        ),
        "    not concluded  SW-BRK-2 53f01fb8 sw_req  Brake light output  ← 4a31d54d not concluded\n",
        "    out of scope  SYS-BRK-2 90d90628 sys_req  Brake light  ← a40ea637 out of scope (a)\n",
        "4 items through verifies: 1 not concluded, 1 out of scope, 2 pass\n",
    ] {
        assert!(r.stdout.contains(want), "{want}\n{}", r.stdout);
    }
    let strict = tyr(
        p,
        &["events", "test-results/hil.xml", "--strict", "--summary"],
    );
    assert_eq!(
        strict.code, 1,
        "SW-BRK-2 is not concluded: {}",
        strict.stdout
    );
    assert!(!strict.stdout.contains("SYS-BRK-2"), "{}", strict.stdout);
    let both = tyr(p, &["events", "test-results/*"]);
    for want in [
        "        holds for sources [1]; 0 items out of scope\n",
        "3 targets: 1 fail, 2 pass; 4 items through verifies: 1 fail, 3 pass\n",
    ] {
        assert!(both.stdout.contains(want), "{want}\n{}", both.stdout);
    }
    let j = tyr(p, &["events", "test-results/hil.xml", "--format", "json"]).json();
    let t = &j["types"][0];
    assert_eq!(
        t["out_of_scope"][0],
        json!({
            "items": "type == \"test\" && title.contains(\"light\")",
            "sources": "environment == \"hil-rig-2\"",
            "reason": "The rig has no light output.",
            "applies_to": [0],
            "items_out": 1,
        })
    );
    let report = tyr(p, &["report", "--events", "test-results/hil.xml"]);
    for want in [
        "Out of scope of this run, by the model's rules (ADR 0046):\n\n- (a) items `type == \"test\" && title.contains(\"light\")` in runs where `environment == \"hil-rig-2\"`: The rig has no light output. (holds for sources [1]; 1 item out of scope)\n",
        "| **SYS-BRK-2** Brake light | out of scope | a40ea637 out of scope (a) | not known: no version control |\n",
    ] {
        assert!(report.stdout.contains(want), "{want}\n{}", report.stdout);
    }
    let m = tyr(p, &["model"]);
    assert!(
        m.stdout.contains("      (a) items `type == \"test\" && title.contains(\"light\")` in runs where `environment == \"hil-rig-2\"`: The rig has no light output.\n"),
        "{}",
        m.stdout
    );
}

/// <tyr-item id="d7a41c9e-2f58-4b63-9e07-5c1a8b3f6d24" type="integrationtest">
/// The example pair `wiper-platform` and `wiper-vehicle`, the counts taken from queries
/// rather than written down: both check clean; the vehicle judges the platform's run on
/// bench 1 through the platform's `verifies` links, every requirement its selection
/// holds passing and every other one out of scope by its rule, `--strict` ok, as over the
/// files of both rigs, without a warning of what the vehicle does not select; a
/// requirement the platform adds to a selected document is a `stale-table` in check and
/// a `stale-selection` in events naming it, expected at once (`no link`, without a
/// test yet; `--strict` exits 1), until `tyr check --fix` writes the rows again, while a
/// changed title is only a `stale-table`; a link from the vehicle to a requirement its
/// selection leaves out is a `link-outside-selection` warning, a link to a platform test
/// is not.
/// <tyr-link type="verifies" target="0ea71a82-b8e0-41f7-92c9-7a619c85f6de"></tyr-link>
/// <tyr-link type="verifies" target="535a76ff-a8bd-4a13-b79b-d7f964efd213"></tyr-link>
/// <tyr-link type="verifies" target="e97dbbdd-2ed5-4d08-b739-b12a33c290a2"></tyr-link>
/// </tyr-item>
#[test]
fn wiper_example_end_to_end() {
    let d = examples(&["wiper-vehicle", "wiper-platform"]);
    let vehicle = d.path();
    let platform = d.top().join("wiper-platform");
    for dir in [vehicle, platform.as_path()] {
        let r = tyr(dir, &["check", "--strict"]);
        assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
        assert!(r.stdout.contains("0 errors, 0 warnings"), "{}", r.stdout);
    }
    let count = |q: &str| -> usize {
        let r = tyr(
            vehicle,
            &["list", "--project", "wiper-platform", "-q", q, "--count"],
        );
        assert_eq!(r.code, 0, "{}", r.stderr);
        r.stdout.split_whitespace().next().unwrap().parse().unwrap()
    };
    let all = count(r#"type == "prd_req""#);
    let selected = count(r#"type == "prd_req" && selected("platform_scope")"#);
    assert!(0 < selected && selected < all, "{selected} of {all}");
    let log = "../wiper-platform/test-results/rig-base.log";
    let events = |strict: bool| {
        let mut args = vec!["events", log, "--format", "json"];
        if strict {
            args.push("--strict");
        }
        let r = tyr(vehicle, &args);
        let v: Value =
            serde_json::from_str(&r.stdout).unwrap_or_else(|_| panic!("{}{}", r.stdout, r.stderr));
        (r.code, v)
    };
    let statuses = |v: &Value| -> Vec<(String, String)> {
        (v["types"][0]["through"][0]["items"]
            .as_array()
            .unwrap()
            .iter())
        .map(|i| {
            let key = i["item"]["key"].as_str().unwrap().to_string();
            (key, i["status"].as_str().unwrap().to_string())
        })
        .collect()
    };
    let n = |v: &[(String, String)], s: &str| v.iter().filter(|(_, x)| x == s).count();
    // The whole results of the platform, also of what the vehicle does not select.
    for dir in [vehicle, platform.as_path()] {
        let all = [
            "events",
            "../wiper-platform/test-results/rig-base.log",
            "../wiper-platform/test-results/rig-rain.log",
            "--strict",
        ];
        let r = tyr(dir, &all);
        assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
        assert!(
            r.stdout.contains("; 0 errors, 0 warnings\n"),
            "{}",
            r.stdout
        );
        assert!(!r.stdout.contains("event-out-of-scope"), "{}", r.stdout);
    }
    let (code, v) = events(true);
    assert_eq!(code, 0, "{v}");
    let st = statuses(&v);
    assert_eq!(st.len(), all, "{st:?}");
    assert_eq!(n(&st, "pass"), selected, "{st:?}");
    assert_eq!(n(&st, "out_of_scope"), all - selected, "{st:?}");
    assert_eq!(
        v["types"][0]["through"][0]["link"],
        "tyr/wiper-platform:verifies"
    );

    // A title changed: the rows are out of date, the selection is not.
    let r = tyr(
        &platform,
        &["set", "PRD-WASH-2", "--title", "Spray time limit"],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let r = tyr(vehicle, &["check"]);
    assert!(
        r.stdout.contains("warning[stale-table]: SCOPE-1"),
        "{}",
        r.stdout
    );
    let (code, v) = events(true);
    assert_eq!(code, 0, "{v}");

    // The platform adds a requirement to a document the vehicle selects.
    let r = tyr(
        &platform,
        &[
            "create",
            "prd_req",
            "requirements/wash.md",
            "--title",
            "Fluid level",
            "-f",
            "key=PRD-WASH-9",
            "--text",
            "The washer shall warn when its fluid runs low.",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let r = tyr(vehicle, &["check"]);
    assert!(
        r.stdout.contains("warning[stale-table]: SCOPE-1"),
        "{}",
        r.stdout
    );
    let (code, v) = events(true);
    assert_eq!(code, 1, "{v}");
    let warned: Vec<&str> = (v["diagnostics"].as_array().unwrap().iter())
        .filter(|d| d["code"] == "stale-selection")
        .map(|d| d["message"].as_str().unwrap())
        .collect();
    assert_eq!(warned.len(), 1, "{v}");
    assert!(warned[0].contains("(+PRD-WASH-9)"), "{}", warned[0]);
    let st = statuses(&v);
    assert!(
        st.contains(&("PRD-WASH-9".into(), "no_link".into())),
        "{st:?}"
    );
    assert_eq!(count(r#"selected("platform_scope")"#), selected + 1);
    let r = tyr(vehicle, &["check", "--fix"]);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
    let (_, v) = events(false);
    assert!(
        !(v["diagnostics"].as_array().unwrap().iter()).any(|d| d["code"] == "stale-selection"),
        "{v}"
    );

    // A link to a requirement the selection leaves out.
    let r = tyr(
        vehicle,
        &[
            "list",
            "--project",
            "wiper-platform",
            "-q",
            r#"type == "prd_req" && !selected("platform_scope")"#,
            "--format",
            "json",
        ],
    );
    let out: Value = serde_json::from_str(&r.stdout).unwrap();
    let left_out = out["items"][0]["id"].as_str().unwrap().to_string();
    let r = tyr(vehicle, &["link", "VEH-1", "allocates", &left_out]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let r = tyr(vehicle, &["check"]);
    assert!(
        r.stdout.contains("warning[link-outside-selection]: VEH-1"),
        "{}",
        r.stdout
    );
    // A link to a test of the platform is no matter of the selection.
    let r = tyr(
        vehicle,
        &[
            "list",
            "--project",
            "wiper-platform",
            "-q",
            r#"type == "test""#,
            "--format",
            "json",
        ],
    );
    let out: Value = serde_json::from_str(&r.stdout).unwrap();
    let test = out["items"][0]["id"].as_str().unwrap().to_string();
    // Written by hand: no rule allows it (`link-not-allowed`).
    let file = vehicle.join("requirements/vehicle.md");
    let text = std::fs::read_to_string(&file).unwrap();
    let key = "<tyr-field name=\"key\">VEH-2</tyr-field>\n";
    assert!(text.contains(key));
    let link = format!(
        "{key}<tyr-link type=\"allocates\" target=\"{test}\" project=\"tyr/wiper-platform\"/>\n"
    );
    std::fs::write(&file, text.replace(key, &link)).unwrap();
    let r = tyr(vehicle, &["check"]);
    assert!(
        !r.stdout.contains("warning[link-outside-selection]: VEH-2"),
        "{}",
        r.stdout
    );
}

/// <tyr-item id="9e300669-0931-4ba8-935c-953c1ffad373" type="integrationtest">
/// A query in the example vehicle's selection item that calls `selected` lists nothing:
/// `tyr ref` refuses to write it, saying why, and leaves the file as it was; written by
/// hand into a list and a table, `tyr check` reports both (`invalid-query`), and
/// `tyr check --fix` writes no platform rows into either, the list keeping its text.
/// <tyr-link type="verifies" target="a1b83ea4-db0f-47f9-afb2-e1032b3038c9"></tyr-link>
/// </tyr-item>
#[test]
fn selection_query_calling_selected_lists_nothing() {
    let d = examples(&["wiper-vehicle", "wiper-platform"]);
    let vehicle = d.path();
    let file = vehicle.join("requirements/scope.md");
    let before = std::fs::read_to_string(&file).unwrap();
    let q = r#"type == "prd_req" && !selected("platform_scope")"#;
    let r = tyr(
        vehicle,
        &[
            "ref",
            "SCOPE-1",
            "--list",
            "-q",
            q,
            "--query-project",
            "tyr/wiper-platform",
        ],
    );
    assert_eq!(r.code, 2, "{}{}", r.stdout, r.stderr);
    assert!(
        r.stderr.contains(
            "the query fails: a query in a selection item (platform_scope) cannot call selected(): no selection depends on another"
        ),
        "{}",
        r.stderr
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), before);

    let key = "```xml tyr\n<tyr-field name=\"key\">SCOPE-1";
    assert!(before.contains(key));
    let added = format!(
        concat!(
            "<tyr-list>\n",
            "<tyr-query project=\"tyr/wiper-platform\" q='{}'>\n\n",
            "- written by hand\n\n",
            "</tyr-query>\n",
            "</tyr-list>\n\n",
            "<tyr-table columns=\"key, title\">\n",
            "<tyr-query project=\"tyr/wiper-platform\" q='type == \"prd_req\" && selected(\"platform_scope\")'/>\n",
            "</tyr-table>\n\n",
        ),
        q
    );
    std::fs::write(&file, before.replace(key, &format!("{added}{key}"))).unwrap();
    let r = tyr(vehicle, &["check"]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert_eq!(
        r.stdout.matches("error[invalid-query]: SCOPE-1").count(),
        2,
        "{}",
        r.stdout
    );
    let r = tyr(vehicle, &["check", "--fix"]);
    assert_eq!(r.code, 1, "{}{}", r.stdout, r.stderr);
    assert_eq!(
        r.stdout.matches("error[invalid-query]: SCOPE-1").count(),
        2,
        "{}",
        r.stdout
    );
    let after = std::fs::read_to_string(&file).unwrap();
    let ours = &after[after.find("<tyr-list>").unwrap()..after.find(key).unwrap()];
    assert!(ours.contains("- written by hand"), "{ours}");
    assert!(!ours.contains("PRD-"), "{ours}");
}

/// <tyr-item id="c69296d8-6340-47b9-8951-afd0964440d0" type="integrationtest">
/// `events -q` says first and last that it is filtered, lists what matches with its
/// evidence, the platform's items without `--project`, and counts what is not shown, the
/// failure in it too; `--strict` exits as without the query, the last line telling whether
/// all that match pass; matching items out of scope are counted, not listed. A query that
/// matches nothing says so, one that can never match is refused, one given as a path gets
/// the flag to use.
/// <tyr-link type="verifies" target="1d1232a2-a929-46ca-b3a5-106e36ca156e"></tyr-link>
/// <tyr-link type="verifies" target="16ddf475-ce61-4183-b342-3f1a4a5dfb4d"></tyr-link>
/// </tyr-item>
#[test]
fn part_of_a_run() {
    let d = examples(&["wiper-vehicle", "wiper-platform"]);
    let vehicle = d.path();
    let log = "../wiper-platform/test-results/rig-base.log";
    let text = read(vehicle, log);
    let first = text.find("status=\"passed\"").expect("a passed event");
    let failing = format!(
        "{}status=\"failed\"{}",
        &text[..first],
        &text[first + "status=\"passed\"".len()..]
    );
    write_file(vehicle, "run.log", &failing);
    let events = |args: &[&str]| {
        let mut a = vec!["events", "run.log"];
        a.extend(args);
        tyr(vehicle, &a)
    };
    // The first event is of the test of PRD-WIPE-1.
    let whole = events(&["--strict"]);
    assert_eq!(whole.code, 1, "{}", whole.stdout);
    assert!(
        whole.stdout.contains("    fail  PRD-WIPE-1 "),
        "{}",
        whole.stdout
    );
    let last = |t: &str| t.lines().last().unwrap().to_string();

    let q = r#"key.startsWith("PRD-WASH")"#;
    let r = events(&["-q", q, "--strict"]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert_eq!(
        r.stdout.lines().next().unwrap(),
        format!("filtered: only items matching `{q}` and the targets linking to them")
    );
    assert!(r.stdout.contains("    pass  PRD-WASH-1 "), "{}", r.stdout);
    assert!(!r.stdout.contains("PRD-WIPE"), "{}", r.stdout);
    for t in [
        "  matching: 4 targets: 4 pass; 4 items through tyr/wiper-platform:verifies: 4 pass\n",
        "  not shown: 3 targets: 1 fail, 2 pass; 6 items through tyr/wiper-platform:verifies: 1 fail, 3 out of scope, 2 pass\n",
    ] {
        assert!(r.stdout.contains(t), "{t}\n{}", r.stdout);
    }
    assert_eq!(
        last(&r.stdout),
        "failed: 7 events in 1 file; 0 errors, 0 warnings; not all pass, though all that match do; filtered, judged as a whole"
    );
    let r = events(&["-q", q]);
    assert_eq!(r.code, 0, "{}", r.stdout);
    assert_eq!(
        last(&r.stdout),
        "not all pass: 7 events in 1 file; 0 errors, 0 warnings; all that match pass, --strict fails on the rest; filtered, judged as a whole"
    );

    // What matches fails too; PRD-WIPE-3 is out of scope.
    let r = events(&[
        "-q",
        r#"key.startsWith("PRD-WIPE")"#,
        "--strict",
        "--summary",
    ]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    let failing = "  fail (1):\n    tyr/wiper-platform:PRD-WIPE-1  Two speeds\n";
    assert!(r.stdout.contains(failing), "{}", r.stdout);
    assert!(!r.stdout.contains("PRD-WIPE-2") && !r.stdout.contains("PRD-WIPE-3"));
    assert!(
        r.stdout.contains("4 items through tyr/wiper-platform:verifies: 1 fail, 1 out of scope (not listed), 2 pass"),
        "{}",
        r.stdout
    );
    assert!(
        last(&r.stdout).ends_with("; not all pass; filtered, judged as a whole"),
        "{}",
        r.stdout
    );

    let r = events(&["-q", r#"type == "veh_req""#]);
    assert!(
        r.stdout.contains("  matching: 0 targets; 0 items through"),
        "{}",
        r.stdout
    );
    for (q, want) in [
        (r#""rian" in needs"#, "did you mean 'rain'?"),
        (r#"type == "prdreq""#, "(the model defines: veh_req,"),
        (r#"needs == "rain""#, r#"use "rain" in needs"#),
        (r#"frob(1)"#, "unknown variable 'frob'"),
    ] {
        let r = events(&["-q", q]);
        assert_eq!(r.code, 2, "{q}: {}", r.stdout);
        assert!(r.stderr.contains(want), "{q}: {}", r.stderr);
    }
    let r = events(&[r#"type == "prd_req""#]);
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert!(
        r.stderr.contains(&tyr_core::shell::command_here(
            "use -q 'type == \"prd_req\"'"
        )),
        "{}",
        r.stderr
    );
}

/// <tyr-item id="16ed5e0e-ed17-4a59-90a8-155a29dcf7bb" type="integrationtest">
/// A query that fails over one of two projects names it in a second line, and the other
/// form of it, right for that project alone, finds its items; a requirement brings its own
/// test, not the one of the same id in the other project. When all that match are out of
/// scope the last line of `--strict` does not say that they pass.
/// <tyr-link type="verifies" target="1d1232a2-a929-46ca-b3a5-106e36ca156e"></tyr-link>
/// </tyr-item>
#[test]
fn a_query_failing_over_one_project() {
    let cases = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../validation/cases");
    let d = tempfile::tempdir().unwrap();
    let p = &common::real_path(d.path());
    common::copy_dir(&cases.join("events-query-fails"), p);
    // The product's test takes the id of the vehicle's, and only the vehicle's has an event.
    let product = read(p, "product/p.md").replace(
        "bbbbbbbb-0000-4000-8000-000000000011",
        "aaaaaaaa-0000-4000-8000-000000000011",
    );
    write_file(p, "product/p.md", &product);
    let log = read(p, "run.log");
    let log: Vec<&str> = log.lines().filter(|l| !l.contains("bbbbbbbb")).collect();
    write_file(p, "run.log", &log.join("\n"));
    let r = tyr(p, &["events", "run.log", "-q", r#""eu" in market"#]);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
    let second = r.stdout.lines().nth(1).unwrap();
    let start = "filtered: the query fails over vehicle, on items then counted as not shown: ";
    assert!(second.starts_with(start), "{second}");
    assert!(second.contains("(on VEH-1)"), "{second}");
    assert!(r.stdout.contains("  matching: 0 targets; "), "{}", r.stdout);
    let r = tyr(p, &["events", "run.log", "-q", r#"market == "eu""#]);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
    assert!(r.stdout.contains("    fail  VEH-1 "), "{}", r.stdout);
    let second = r.stdout.lines().nth(1).unwrap();
    assert!(second.contains("over product, "), "{second}");
    assert!(second.contains(r#"use "eu" in market"#), "{second}");

    let d = tempfile::tempdir().unwrap();
    let p = &common::real_path(d.path());
    common::copy_dir(&cases.join("events-query-external"), p);
    let r = tyr(
        p,
        &["events", "run.log", "--strict", "-q", r#"key == "PRD-5""#],
    );
    assert_eq!(r.code, 1, "{}", r.stdout);
    let last = r.stdout.lines().last().unwrap();
    assert!(
        last.ends_with("; not all pass; filtered, judged as a whole"),
        "{last}"
    );
}

/// <tyr-item id="c6e4f649-1084-44f0-9332-12bacb8ae05a" type="integrationtest">
/// `events --group-by` gives the table in place of the lists, aligned, a row for the items
/// without a value and one that counts each once, with a note when some count twice; with
/// `-q` its title says that it is of the matching items. `report --events --group-by` has it
/// before the whole lists, with `--summary` without them. `type` is taken, a field no item
/// judged has, `--summary` in `events` and a report without a run are refused. A field
/// named twice counts once (`list` too), the rows follow the enum of the type counted, not
/// another type's field of the same name, and a value that reads as another row is quoted.
/// <tyr-link type="verifies" target="68952604-f2df-4842-bc6f-02a8360f36e3"></tyr-link>
/// </tyr-item>
#[test]
fn counts_per_value_of_a_field() {
    let d = tempfile::tempdir().unwrap();
    let p = &common::real_path(d.path());
    common::copy_dir(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../validation/cases/events-group-by"),
        p,
    );
    let r = tyr(
        p,
        &["events", "run.log", "--group-by", "safety", "--strict"],
    );
    assert_eq!(r.code, 1, "{}{}", r.stdout, r.stderr);
    let table = concat!(
        "  through verifies:\n",
        "    all items by safety:\n",
        "      safety    fail  partly  no link  pass  in all\n",
        "      qm           1       -        -     1       2\n",
        "      asil_b       -       1        -     1       2\n",
        "      no value     -       -        1     -       1\n",
        "      in all       1       1        1     1       4\n",
        "      items with several values count in the row of each, and once in the last row\n",
        "  3 targets: 1 fail, 2 pass; 1 without a result; 4 items through verifies: 1 fail, 1 partly, 1 no link, 1 pass\n",
        "note: whether an item changed since its result is not known: no source names the commit of its run (a field with `role: commit`)\n",
        "failed: 3 events in 1 file; 0 errors, 0 warnings; not all pass\n",
    );
    assert!(r.stdout.ends_with(table), "{}", r.stdout);
    let q = r#"!("qm" in safety)"#;
    let r = tyr(
        p,
        &["events", "run.log", "--group-by", "type,safety", "-q", q],
    );
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
    let table = concat!(
        "    the matching items by type, safety:\n",
        "      type    safety    partly  no link  in all\n",
        "      req     asil_b         1        -       1\n",
        "      req     no value       -        1       1\n",
        "      in all                 1        1       2\n",
        "  matching: ",
    );
    assert!(r.stdout.contains(table), "{}", r.stdout);

    let report = |more: &[&str]| {
        let mut a = vec!["report", "--events", "run.log", "--group-by", "safety"];
        a.extend(more);
        tyr(p, &a)
    };
    let r = report(&[]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let table = concat!(
        "All items by safety:\n\n",
        "| safety | fail | partly | no link | pass | in all |\n",
        "|---|---:|---:|---:|---:|---:|\n",
        "| qm | 1 | - | - | 1 | 2 |\n",
        "| asil_b | - | 1 | - | 1 | 2 |\n",
        "| no value | - | - | 1 | - | 1 |\n",
        "| in all | 1 | 1 | 1 | 1 | 4 |\n\n",
        "Items with several values count in the row of each, and once in the last row.\n\n",
    );
    assert!(
        r.stdout.contains(&format!("{table}| Item | Status |")),
        "{}",
        r.stdout
    );
    assert!(r.stdout.contains("| **R-3** "), "{}", r.stdout);
    let r = report(&["--summary"]);
    assert!(r.stdout.contains(table), "{}", r.stdout);
    assert!(!r.stdout.contains("| **R-3** "), "{}", r.stdout);

    for (args, want) in [
        (
            vec!["events", "run.log", "--group-by", "safty"],
            "'safty' is not a field of the model; did you mean 'safety'?",
        ),
        (
            vec!["events", "run.log", "--group-by", "safety", "--summary"],
            "cannot be used with",
        ),
        (vec!["report", "--group-by", "safety"], "--events"),
        (
            vec![
                "report",
                "--events",
                "run.log",
                "--group-by",
                "safety",
                "--section",
                "items",
            ],
            "ask for that section too",
        ),
    ] {
        let r = tyr(p, &args);
        assert_eq!(r.code, 2, "{args:?}: {}", r.stdout);
        assert!(r.stderr.contains(want), "{args:?}: {}", r.stderr);
    }

    let once = tyr(p, &["events", "run.log", "--group-by", "safety"]).stdout;
    let twice = tyr(p, &["events", "run.log", "--group-by", "safety,safety"]).stdout;
    assert_eq!(once, twice);
    let once = tyr(p, &["list", "--group-by", "safety"]).stdout;
    let twice = tyr(p, &["list", "--group-by", "safety,safety"]).stdout;
    assert_eq!(once, twice);

    let d = tempfile::tempdir().unwrap();
    let p = &common::real_path(d.path());
    common::copy_dir(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../validation/cases/events-group-by-targets"),
        p,
    );
    let first_column = || -> Vec<String> {
        let r = tyr(p, &["events", "run.log", "--group-by", "area"]);
        assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
        (r.stdout.lines())
            .skip_while(|l| !l.contains("all targets by area:"))
            .skip(2)
            .take(4)
            .map(|l| l.trim().split("  ").next().unwrap().to_string())
            .collect()
    };
    let model = p.join("tyr-model.yaml");
    let text = std::fs::read_to_string(&model).unwrap();
    let note = "items:\n  - name: note\n    fields: [{name: area, type: string}]\n";
    std::fs::write(&model, text.replacen("items:\n", note, 1)).unwrap();
    assert_eq!(first_column(), ["pump", "lamp", "no value", "in all"]);

    let string = text.replace("{type: enum, values: [pump, lamp]}", "string");
    assert_ne!(string, text);
    std::fs::write(&model, string).unwrap();
    let reqs = p.join("r.md");
    let items = std::fs::read_to_string(&reqs).unwrap();
    std::fs::write(&reqs, items.replace("\"lamp\"", "\"no value\"")).unwrap();
    assert_eq!(
        first_column(),
        ["\"no value\"", "pump", "no value", "in all"]
    );
}

/// <tyr-item id="f3ae755a-ec2e-4e37-a1c6-e345a8c0aa9f" type="integrationtest">
/// Runs a result is expected in (the cases `events-runs-*` run as a user does): a table of the
/// runs with those that no file came from, the run at each event, the runs without a result at
/// the test and at its requirement, and the rule that excuses a run without a file; one
/// machine's file alone, and an empty one beside it, fail `--strict`, and the same files without
/// `expect_each` do not; `--group-by` with a field of the run says where its results are; `tyr
/// model` says what is expected and the report shows the same table. A run in which every test
/// of a passing requirement is excused is named below the counts of both.
/// <tyr-link type="verifies" target="95ddfce5-9791-4c49-be43-52c034ebf68e"></tyr-link>
/// <tyr-link type="verifies" target="68952604-f2df-4842-bc6f-02a8360f36e3"></tyr-link>
/// <tyr-link type="verifies" target="572c1f3b-5857-4a7f-b0ec-1fc6649993f4"></tyr-link>
/// <tyr-link type="verifies" target="30416584-546b-4777-94a3-f03c79d294b1"></tyr-link>
/// </tyr-item>
#[test]
fn events_per_expected_run() {
    let cases = crate::docs::repo().join("validation/cases");
    let p = &cases.join("events-runs-scope");
    let r = tyr(p, &["events", "*.log"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    for want in [
        "        holds for build-1 pro (no source); 3 items out of scope\n",
        concat!(
            "  runs by machine, variant:\n",
            "    machine  variant             none  out of scope  pass  in all\n",
            "    build-1  basic                  1             1     1       3\n",
            "    build-1  pro      no source     -             3     -       3\n",
            "    bench-1  basic                  1             1     1       3\n",
            "    bench-1  pro                    -             -     3       3\n",
        ),
        "  (missing in build-1 basic, bench-1 basic)\n      [3] bench-1 pro  pass (passed)  pro.log:4\n",
        "  ← T-3 partly (missing in build-1 basic, bench-1 basic)\n",
        "  3 targets: 1 partly, 2 pass; 3 items through verifies: 1 partly, 2 pass\n",
        "  no test in build-1 pro: 2 items, R-1, R-2, as their tests are out of scope there\n",
    ] {
        assert!(r.stdout.contains(want), "{want}\n{}", r.stdout);
    }
    let r = tyr(p, &["report", "--events", "*.log"]);
    for want in [
        "Runs by machine, variant:\n\n| machine | variant |  | none | out of scope | pass | in all |\n",
        "| build-1 | pro | no source | - | 3 | - | 3 |\n",
        "partly (missing in build-1 basic, bench-1 basic)",
        "\n- no test in build-1 pro: 2 items, R-1, R-2, as their tests are out of scope there\n",
    ] {
        assert!(r.stdout.contains(want), "{want}\n{}", r.stdout);
    }
    let model = tyr(p, &["model"]).stdout;
    let says = "a result is expected in each machine, variant (4 runs), but for what an out_of_scope rule excuses";
    assert!(model.contains(says), "{model}");
    let r = tyr(p, &["events", "*.log", "--group-by", "variant"]);
    assert_eq!(r.code, 2);
    let says = "'variant' is a field of the event source run, not of an item: the table of its runs, always shown, has the results per run";
    assert!(r.stderr.contains(says), "{}", r.stderr);

    // The gate: an empty file, a file that never came, and one machine alone.
    let from = cases.join("events-runs-missing");
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    for f in ["tyr-model.yaml", "r.md", "build-1.log", "bench-1.log"] {
        std::fs::copy(from.join(f), p.join(f)).unwrap();
    }
    assert_eq!(read(p, "bench-1.log"), "");
    let gate = |files: &[&str]| {
        let args = [
            &["events", "--strict", "--summary", "--type", "result"],
            files,
        ]
        .concat();
        tyr(p, &args)
    };
    for files in [&["*.log"][..], &["build-1.log"]] {
        let r = gate(files);
        assert_eq!(r.code, 1, "{}", r.stdout);
        assert!(
            r.stdout.contains(" partly (missing in bench-1)"),
            "{}",
            r.stdout
        );
        assert!(r.stdout.contains("    bench-1  no source"), "{}", r.stdout);
        let named = r.stdout.contains("no event in 1 of 2 files: bench-1.log\n");
        assert_eq!(named, files == ["*.log"], "{}", r.stdout);
    }
    let model = read(p, "tyr-model.yaml");
    let without: String = (model.split_inclusive('\n'))
        .filter(|l| !l.contains("expect_each"))
        .collect();
    assert_ne!(without, model);
    write_file(p, "tyr-model.yaml", &without);
    let r = gate(&["*.log"]);
    assert_eq!(r.code, 0, "{}", r.stdout);
    assert!(!r.stdout.contains("runs by"), "{}", r.stdout);
    // It passes there: that a file held nothing is still said.
    let empty = "no event in 1 of 2 files: bench-1.log\n";
    assert!(r.stdout.contains(empty), "{}", r.stdout);
    let r = tyr(p, &["events", "*.log", "--group-by", "machine"]);
    assert!(
        r.stderr.contains("name in the model's `expect_each`"),
        "{}",
        r.stderr
    );
}

/// <tyr-item id="0a6d1f35-52f8-4c0b-8a8e-6e0f7e4c9b17" type="integrationtest">
/// Beside a pass `tyr events` and the report name a failed test that links to the requirement
/// otherwise, and the rule that the requirement is judged in spite of, which the rule counts too;
/// a test without a result and without a link that gives a status is named with the link it lacks.
/// <tyr-link type="verifies" target="4300d3e3-59ad-4dc7-8ad8-dee6dc1cf063"></tyr-link>
/// <tyr-link type="verifies" target="572c1f3b-5857-4a7f-b0ec-1fc6649993f4"></tyr-link>
/// </tyr-item>
#[test]
fn events_say_what_stands_beside_a_pass() {
    let cases = crate::docs::repo().join("validation/cases");
    for (case, said, reported) in [
        (
            "events-part-failed",
            &[
                "  ← T-1 pass; T-2 fail (verifies_part)\n",
                "1 without a result, with no verifies link: T-4;",
            ][..],
            "| pass | T-1 pass; T-2 fail (verifies_part) |\n",
        ),
        (
            "events-out-of-scope-judged",
            &[
                "  ← T-1 pass; out of scope (a), judged by its result\n",
                "; 1 item out of scope, 1 more has a result and is judged\n",
            ],
            "| pass | T-1 pass; out of scope (a), judged by its result |\n",
        ),
    ] {
        let dir = &cases.join(case);
        let r = tyr(dir, &["events", "run.log"]);
        for want in said {
            assert!(r.stdout.contains(want), "{want}\n{}", r.stdout);
        }
        let r = tyr(dir, &["report", "--events", "run.log"]);
        assert!(r.stdout.contains(reported), "{}", r.stdout);
    }
}

/// <tyr-item id="5e9c1b7a-84d2-4f36-a1be-6c0d7f3e2a95" type="integrationtest">
/// The short answer hides nothing, over every case with a run's results: beside `--summary` the
/// text has each error and warning, each note, each item and failed result that the JSON has as
/// not passing, each source without an event and each file without one, and the same last line
/// and exit status as without it.
/// <tyr-link type="verifies" target="db6e49d4-3cc0-4d5e-a0b1-9f394e143a8f"></tyr-link>
/// <tyr-link type="verifies" target="c44b2a0b-1b50-41bf-84ab-7183ffd6b9b5"></tyr-link>
/// </tyr-item>
#[test]
fn a_short_answer_hides_nothing() {
    let cases = crate::docs::repo().join("validation/cases");
    let mut judged = 0;
    for e in std::fs::read_dir(&cases).unwrap() {
        let p = &e.unwrap().path();
        let Ok(text) = std::fs::read_to_string(p.join("expected.json")) else {
            continue;
        };
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        let args: Vec<String> = serde_json::from_value(v["args"].clone()).unwrap_or_default();
        let mut run = vec!["events"];
        for w in args.windows(2).filter(|w| w[0] == "--events") {
            run.push(&w[1]);
        }
        if run.len() == 1 {
            continue;
        }
        run.extend(args.iter().filter(|a| *a == "--strict").map(|a| a.as_str()));
        let with = |more: &[&str]| tyr(p, &[&run[..], more].concat());
        let whole = with(&[]);
        if whole.code > 1 {
            continue;
        }
        judged += 1;
        let short = with(&["--summary"]);
        let out = &short.stdout;
        let last = |t: &str| t.lines().last().unwrap().to_string();
        assert_eq!(
            (short.code, last(out)),
            (whole.code, last(&whole.stdout)),
            "{p:?}"
        );
        let j = with(&["--format", "json"]).json();
        let has = |what: &str| assert!(out.contains(what), "{p:?}: {what}\n{out}");
        let list = |v: &serde_json::Value| v.as_array().cloned().unwrap_or_default();
        let text = |v: &serde_json::Value| v.as_str().unwrap().to_string();
        for d in list(&j["diagnostics"]) {
            has(&format!("[{}]", text(&d["code"])));
            has(&text(&d["message"]));
        }
        for n in list(&j["notes"]) {
            has(&text(&n));
        }
        let place = |e: &serde_json::Value| format!("{}:{}", text(&e["file"]), e["line"]);
        for t in list(&j["types"]) {
            for x in list(&t["through"]) {
                for i in list(&x["items"]) {
                    let excused = ["pass", "out_of_scope", "no_link_needed"];
                    if !excused.contains(&text(&i["status"]).as_str()) {
                        has(&format!("  {}", text(&i["item"]["title"])));
                    }
                }
            }
            for e in list(&t["targets"]).iter().flat_map(|t| list(&t["events"])) {
                if e["outcome"] == "fail" {
                    has(&place(&e));
                }
            }
            for s in list(&t["sources"]).iter().filter(|s| s["events"] == 0) {
                has(&place(s));
            }
        }
        let files = list(&j["files"]);
        if files.iter().any(|f| f["events"] != 0) {
            for f in files.iter().filter(|f| f["events"] == 0) {
                has(&text(&f["file"]));
            }
        }
    }
    assert!(judged > 30, "{judged}");
}

/// <tyr-item id="d8b6a2f4-3e71-4c09-9a5d-7f1e0c4b2d83" type="integrationtest">
/// `report --events` says below its verdict, with `--summary` too, what the run leaves open: the
/// first 50 items with the tests that keep them from passing and how many more, a group none of
/// whose items is shown with its count, a file cut short with its run, and a file without an
/// event; tests of no item without a result, which no table of the report has, are all named;
/// and nothing where everything passes.
/// <tyr-link type="verifies" target="572c1f3b-5857-4a7f-b0ec-1fc6649993f4"></tyr-link>
/// </tyr-item>
#[test]
fn the_report_says_in_short_what_is_open() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    write_file(
        p,
        "tyr-model.yaml",
        concat!(
            "files:\n  - {name: markdown, tags: hidden}\n",
            "items:\n  - name: test\n  - name: req\n",
            "links:\n  - {name: verifies, from: test, to: req}\n",
            "event_sources:\n  - {name: run, default_event: result, fields: [{name: rig, type: string, with_results: true}]}\n",
            "events:\n  - name: result\n    targets: test\n",
            "    fields: [{name: status, type: {type: enum, values: [passed, failed]}}]\n",
            "    outcome: {field: status, pass: [passed], fail: [failed], through: verifies}\n",
        ),
    );
    let id = |kind: char, n: usize| format!("{kind}{n:07}-0000-4000-8000-000000000000");
    let (mut items, mut fails, mut passes) = (String::new(), String::new(), String::new());
    for n in 1..=54 {
        let (r, t) = (id('a', n), id('b', n));
        items += &format!("<tyr-item id=\"{r}\" type=\"req\">\nR{n} [x]\n</tyr-item>\n\n");
        items += &format!(
            "<tyr-item id=\"{t}\" type=\"test\">\nT{n}\n<tyr-link type=\"verifies\" target=\"{r}\"/>\n</tyr-item>\n\n"
        );
        passes += &format!("<tyr-event target=\"{t}\" status=\"passed\"/>\n");
        // The last one passes in the file cut short.
        if n < 54 {
            fails += &format!("<tyr-event target=\"{t}\" status=\"failed\"/>\n");
        }
    }
    write_file(p, "r.md", &items);
    let run = |rig: &str, close: &str, events: &str| {
        format!("<tyr-event-source type=\"run\" rig=\"{rig}\"{close}>\n{events}")
    };
    write_file(p, "a.log", &run("rig-1", "/", &fails));
    let one = format!(
        "<tyr-event target=\"{}\" status=\"passed\"/>\n",
        id('b', 54)
    );
    write_file(p, "b.log", &run("rig-2", "", &one));
    write_file(p, "c.log", "");
    write_file(p, "good.log", &run("rig-1", "/", &passes));
    let report = |args: &[&str]| tyr(p, &[&["report"], args].concat()).stdout;
    let bad = ["--events", "[abc].log"];
    for (more, place) in [
        (&[][..], "below"),
        (&["--summary"], "in the section `events`"),
    ] {
        let out = report(&[&bad[..], more].concat());
        let start = concat!(
            "**The run in short:**\n\n",
            "- cannot be relied on (1)\n",
            "  - **b.log:1** rig-2: cut short, no closing tag; 1 error: event-source-unclosed\n",
            "- fail (53)\n",
            "  - **a0000001** R1 \\[x\\] ← b0000001 fail\n",
        );
        assert!(out.contains(start), "{out}");
        // The file and 49 items.
        assert!(out.contains("  - **a0000049** "), "{out}");
        assert!(!out.contains("  - **a0000050** "), "{out}");
        let end = format!(
            "  - and 4 more, {place}\n- not concluded (1): {place}\n- no event in 1 of 3 files: c.log\n\n<details>"
        );
        assert!(out.contains(&end), "{end}\n{out}");
    }
    // Tests of no item without a result are in no table: each is named, however many.
    let model = std::fs::read_to_string(p.join("tyr-model.yaml")).unwrap();
    let each = model.replace(
        "event: result, fields",
        "event: result, expect_each: rig, fields",
    );
    let each = each.replace("type: string,", "type: {type: enum, values: [rig-1]},");
    write_file(p, "tyr-model.yaml", &each);
    let alone: String = (1..=60)
        .map(|n| {
            format!(
                "<tyr-item id=\"{}\" type=\"test\">\nL{n}\n</tyr-item>\n\n",
                id('c', n)
            )
        })
        .collect();
    write_file(p, "alone.md", &alone);
    let out = report(&["--events", "good.log"]);
    let short = out.split("<details>").next().unwrap();
    assert_eq!(short.matches("  - **c00000").count(), 60, "{out}");
    assert!(!short.contains(" more, "), "{out}");
    std::fs::remove_file(p.join("alone.md")).unwrap();
    write_file(p, "tyr-model.yaml", &model);
    let good = report(&["--events", "good.log"]);
    assert!(good.contains("54 pass"), "{good}");
    assert!(!good.contains("in short"), "{good}");
}

/// <tyr-item id="0c7e4d19-5ab8-4e63-8d21-b9f6a03c5e74" type="integrationtest">
/// A result file outside the project is named as it was given, on its own, by a pattern and
/// with `./`, an absolute one by its whole path, and one inside from the project's root; of two
/// that would share a name the one outside has its whole path, on Windows without `\\?\`. In
/// the report a test's results
/// that only pass are counted with the numbers of their sources, one that fails or says more
/// has a line of its own, and a single one too.
/// <tyr-link type="verifies" target="27cbc78d-7c38-43b9-a4b2-535445d01cd7"></tyr-link>
/// <tyr-link type="verifies" target="572c1f3b-5857-4a7f-b0ec-1fc6649993f4"></tyr-link>
/// </tyr-item>
#[test]
fn result_files_as_given() {
    let d = tempfile::tempdir().unwrap();
    let top = &common::real_path(d.path());
    let p = &top.join("project");
    std::fs::create_dir_all(p.join("sub")).unwrap();
    std::fs::create_dir_all(top.join("out")).unwrap();
    write_file(
        p,
        "tyr-model.yaml",
        concat!(
            "files:\n  - {name: markdown, tags: hidden}\n",
            "items:\n  - name: test\n",
            "event_sources:\n  - {name: run, default_event: result}\n",
            "events:\n  - name: result\n    targets: test\n",
            "    fields: [{name: status, type: string}, {name: note, type: string, with_results: true}]\n",
            "    outcome: {field: status, pass: [passed], fail: [failed]}\n",
        ),
    );
    let id = |n: u8| format!("a000000{n}-0000-4000-8000-000000000000");
    let items: String = (1..=2)
        .map(|n| {
            format!(
                "<tyr-item id=\"{}\" type=\"test\">\nT{n}\n</tyr-item>\n\n",
                id(n)
            )
        })
        .collect();
    write_file(p, "r.md", &items);
    let run = |events: &[(u8, &str)]| -> String {
        let events: String = (events.iter())
            .map(|(n, says)| format!("<tyr-event target=\"{}\" status={says}/>\n", id(*n)))
            .collect();
        format!("<tyr-event-source type=\"run\"/>\n{events}")
    };
    let pass = "\"passed\"";
    write_file(top, "out/a.log", &run(&[(1, pass), (2, pass)]));
    write_file(top, "out/b.log", &run(&[(1, "\"failed\"")]));
    write_file(
        top,
        "out/c.log",
        &run(&[(1, pass), (1, "\"passed\" note=\"7.9 ms\"")]),
    );
    write_file(top, "out/d.log", &run(&[(1, pass)]));
    write_file(p, "out.log", &run(&[(1, pass)]));

    let names = |dir: &std::path::Path, args: &[&str]| -> Vec<String> {
        let dir = dir.to_str().unwrap();
        let args = [&["-C", dir, "events", "--format", "json"], args].concat();
        let j = tyr(top, &args).json();
        let files = j["files"].as_array().unwrap().clone();
        (files.iter())
            .map(|f| f["file"].as_str().unwrap().to_string())
            .collect()
    };
    let given = top.join("out/a.log");
    let given = given.to_str().unwrap();
    let whole = match cfg!(windows) {
        true => given.replace('\\', "/"),
        false => given.to_string(),
    };
    assert_eq!(names(p, &["out/a.log"]), ["out/a.log"]);
    assert_eq!(names(p, &["./out/a.log"]), ["out/a.log"]);
    assert_eq!(names(p, &[given]), [whole.as_str()]);
    // On Windows with `\\?\` before it, as a script that resolves its paths may give it.
    let real = top.join("out/a.log").canonicalize().unwrap();
    assert_eq!(names(p, &[real.to_str().unwrap()]), [whole.as_str()]);
    assert_eq!(
        names(p, &["../out/[ab].log", "out.log"]),
        ["../out/a.log", "../out/b.log", "out.log"]
    );
    // The first is found where the command was started, the second from the directory of `-C`.
    std::fs::create_dir_all(p.join("out")).unwrap();
    write_file(p, "out/a.log", &run(&[(1, pass)]));
    let both = names(&p.join("sub"), &["out/a.log", "../out/a.log"]);
    assert_eq!(both, [whole.as_str(), "out/a.log"]);

    let r = tyr(p, &["report", "--events", "../out/*.log"]).stdout;
    let row = concat!(
        "| **a0000001** T1 | fail | ",
        "fail (failed) (../out/b.log:2, source 2)<br>",
        "pass (passed): note 7.9 ms (../out/c.log:3, source 3)<br>",
        "3 pass: sources 1, 3, 4 |\n",
    );
    assert!(r.contains(row), "{r}");
    let row = "| **a0000002** T2 | pass | pass (passed) (../out/a.log:3, source 1) |\n";
    assert!(r.contains(row), "{r}");
    assert!(r.contains("| events | `../out/a.log` sha256 "), "{r}");
    assert!(!r.contains(top.to_str().unwrap()), "{r}");
}

/// <tyr-item id="e3a95b0f-7c14-4d2e-96f8-1b4d8c6e0a37" type="integrationtest">
/// A supplier's results read here, all on tests of a listed project whose own model judges
/// them, are said to be of that project's run with the command that judges them there, which
/// works as given; with one target of this project of a wrong type, or a project whose model
/// has no event of them, nothing is said.
/// <tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"></tyr-link>
/// </tyr-item>
#[test]
fn a_run_of_another_project() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let events = concat!(
        "event_sources:\n  - {name: run, default_event: result}\n",
        "events:\n  - name: result\n    targets: test\n",
        "    fields: [{name: status, type: string}]\n",
        "    outcome: {field: status, pass: [passed]}\n",
    );
    let model = |id: &str, more: &str, events: &str| {
        format!(
            "id: {id}\n{more}files:\n  - {{name: markdown, tags: hidden}}\nitems:\n  - name: test\n  - name: req\n{events}"
        )
    };
    let externals = "externals:\n  - {id: demo/lib, path: lib}\n";
    write_file(p, "tyr-model.yaml", &model("demo/app", externals, events));
    std::fs::create_dir(p.join("lib")).unwrap();
    write_file(p, "lib/tyr-model.yaml", &model("demo/lib", "", events));
    let id = |n: u8| format!("a000000{n}-0000-4000-8000-000000000000");
    let item = |n: u8, ty: &str| {
        let id = id(n);
        format!("<tyr-item id=\"{id}\" type=\"{ty}\">\nT{n}\n</tyr-item>\n\n")
    };
    write_file(p, "a.md", &item(1, "req"));
    write_file(p, "lib/a.md", &(item(2, "test") + &item(3, "test")));
    let log = |of: &[u8]| {
        let events: String = (of.iter())
            .map(|n| format!("<tyr-event target=\"{}\" status=\"passed\"/>\n", id(*n)))
            .collect();
        write_file(
            p,
            "run 1.log",
            &format!("<tyr-event-source type=\"run\"/>\n{events}"),
        );
    };
    let says = "so this may be a run of that project: `tyr events";
    log(&[2, 3]);
    for args in [&["--strict"][..], &["--strict", "--summary"]] {
        let r = tyr(p, &[&["events", "run 1.log"], args].concat());
        assert_eq!(r.code, 1, "{}", r.stdout);
        let line = "the targets of a wrong type are all of demo/lib, so this may be a run of that project: `tyr events \"run 1.log\" --strict --project demo/lib`\n";
        assert!(r.stdout.contains(line), "{}", r.stdout);
        assert_eq!(r.stdout.matches("error[event-target-type]").count(), 2);
    }
    let there = ["events", "run 1.log", "--strict", "--project", "demo/lib"];
    let r = tyr(p, &there);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
    let r = tyr(p, &["report", "--events", "run 1.log"]);
    assert!(r.stdout.contains(says), "{}", r.stdout);
    log(&[1, 2, 3]);
    let r = tyr(p, &["events", "run 1.log"]);
    assert_eq!(r.stdout.matches("error[event-target-type]").count(), 3);
    assert!(!r.stdout.contains(says), "{}", r.stdout);
    log(&[2, 3]);
    write_file(p, "lib/tyr-model.yaml", &model("demo/lib", "", ""));
    let r = tyr(p, &["events", "run 1.log"]);
    assert_eq!(r.stdout.matches("error[event-target-type]").count(), 2);
    assert!(!r.stdout.contains(says), "{}", r.stdout);
}

/// <tyr-item id="29ec5225-b95e-4444-95c8-0d98acf1b437" type="integrationtest">
/// With `--summary` a rule that puts nothing out of scope and that no warning names is only
/// counted; one that a warning names is shown, with its letter and reason; without the flag each is shown.
/// <tyr-link type="verifies" target="c44b2a0b-1b50-41bf-84ab-7183ffd6b9b5"></tyr-link>
/// <tyr-link type="verifies" target="f138a668-6288-43aa-b7f0-ec3b6d3060d1"></tyr-link>
/// </tyr-item>
#[test]
fn summary_counts_idle_rules() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let from = crate::docs::repo().join("validation/cases/events-runs-strict");
    for f in ["tyr-model.yaml", "r.md", "basic.log", "pro.log"] {
        std::fs::copy(from.join(f), p.join(f)).unwrap();
    }
    let rules = |text: &str| {
        let model = read(&from, "tyr-model.yaml");
        let at = "    out_of_scope:\n";
        assert!(model.contains(at));
        write_file(
            p,
            "tyr-model.yaml",
            &model.replace(at, &format!("{at}{text}")),
        );
    };
    rules(concat!(
        "      - {items: 'type == \"test\"', sources: 'machine == \"\"', reason: Idle one.}\n",
        "      - {items: 'type == \"test\"', sources: 'machine == \"\"', reason: Idle two.}\n",
    ));
    let r = tyr(p, &["events", "*.log", "--summary", "--strict"]);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
    assert!(!r.stdout.contains("Idle"), "{}", r.stdout);
    assert!(
        r.stdout
            .contains("  2 more rules put nothing out of scope\n"),
        "{}",
        r.stdout
    );
    assert!(
        r.stdout.contains("Only the pro edition has it."),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["events", "*.log"]);
    assert!(
        r.stdout.contains("Idle one.") && r.stdout.contains("Idle two."),
        "{}",
        r.stdout
    );
    // T-1 has a result there: it counts, and the rule is named.
    rules(
        "      - {items: 'key == \"T-1\"', sources: 'machine == \"build-1\" && variant == \"basic\"', reason: Not there.}\n",
    );
    let r = tyr(p, &["events", "*.log", "--summary"]);
    assert!(
        r.stdout.contains("warning[event-out-of-scope]"),
        "{}",
        r.stdout
    );
    assert!(
        r.stdout
            .contains("  (a)  Not there.  (0 items out of scope)\n"),
        "{}",
        r.stdout
    );
}

/// <tyr-item id="e2c9a7d4-51b6-4c38-a0f7-7d4e8b1c6f01" type="integrationtest">
/// `tyr events PATH --tui` and `tyr tui --events PATH` read the files before they need a
/// terminal: a pattern without a file is refused as `tyr events` refuses it, a further file of a
/// pattern that a shell expanded is refused with the commands that read both, and `--tui` goes
/// neither with a flag that shows part of a run nor `--readonly` without it.
/// <tyr-link type="verifies" target="c279272f-3a3e-4d95-8de9-47e47ffba99a"></tyr-link>
/// </tyr-item>
#[cfg(feature = "tui")]
#[test]
fn events_open_in_the_terminal_ui() {
    let d = example();
    let said = |args: &[&str]| {
        let r = tyr(d.path(), args);
        assert_eq!(r.code, 2, "{args:?}");
        r.stderr
    };
    let none = said(&["events", "logs/*.log"]);
    assert!(none.contains("no file matches 'logs/*.log'"), "{none}");
    assert_eq!(said(&["events", "logs/*.log", "--tui"]), none);
    let (hil, run) = ("test-results/hil.xml", "test-results/run.log");
    for args in [
        &["events", hil, run, "--tui"][..],
        &["tui", "--events", hil],
    ] {
        let e = said(args);
        assert!(e.contains("the terminal UI needs a terminal"), "{e}");
    }
    let e = said(&["tui", "--events", hil, run]);
    let command = format!("`tyr tui --events {hil} --events {run}`");
    assert!(e.contains(&command) && e.contains("no item to show"), "{e}");
    for more in ["--strict", "--summary", "--query=x", "--type=testrun"] {
        let e = said(&["events", hil, "--tui", more]);
        assert!(e.contains("cannot be used with"), "{more}: {e}");
    }
    assert!(said(&["events", hil, "--readonly"]).contains("--tui"));
}

/// <tyr-item id="e5a2c8f0-41b7-4d3e-96a0-7b9d1c5e2f84" type="integrationtest">
/// A requirement that passes over a link with no review recorded is a pass in `events`, with
/// `--strict` too, `report`, `info` and `coverage`, and each says so beside its count in one
/// number; the target names it, a report's column of reviews takes its place, and what a pass
/// says stands above its items. Once the link is reviewed, no output says anything of it.
/// <tyr-link type="verifies" target="46d19a0e-b4e6-4cfb-8013-08f5f32c7894"></tyr-link>
/// <tyr-link type="verifies" target="fb116587-e9f0-4c8b-823b-8aad24ed4cad"></tyr-link>
/// </tyr-item>
#[test]
fn a_pass_over_a_link_without_a_review() {
    let d = tempfile::tempdir().unwrap();
    let d = common::real_path(d.path());
    let model = concat!(
        "files:\n  - {name: markdown, tags: hidden}\nitems:\n  - name: req\n  - name: test\n",
        "links:\n  - {name: verifies, from: test, to: req, review: true, require_incoming: true}\n",
        "event_sources:\n  - {name: run}\nevents:\n  - name: result\n    targets: [test]\n",
        "    fields: [{name: status, type: string}]\n",
        "    outcome: {field: status, pass: [ok], fail: [no], through: [verifies]}\n",
    );
    write_file(&d, "tyr-model.yaml", model);
    let id = |n: usize| format!("aaaaaaaa-0000-4000-8000-{n:012}");
    let items = format!(
        concat!(
            "<tyr-item id=\"{}\" type=\"req\">\n### R\n</tyr-item>\n\n",
            "<tyr-item id=\"{}\" type=\"test\">\n### T\n",
            "<tyr-link type=\"verifies\" target=\"{}\"/>\n</tyr-item>\n",
        ),
        id(1),
        id(2),
        id(1)
    );
    write_file(&d, "a.md", &items);
    let run = format!(
        "<tyr-event-source type=\"run\"/>\n<tyr-event target=\"{}\" type=\"result\" status=\"ok\"/>\n",
        id(2)
    );
    write_file(&d, "run.log", &run);
    let said = |args: &[&str]| {
        let r = tyr(&d, args);
        assert_eq!(r.code, 0, "{args:?}: {}{}", r.stdout, r.stderr);
        r.stdout
    };
    let commands: [&[&str]; 5] = [
        &["events", "run.log"],
        &["events", "run.log", "--strict"],
        &["report", "--events", "run.log"],
        &["info", "--events", "run.log"],
        &["coverage", "--strict"],
    ];
    let count = "1 pass (over a link with no review recorded)";
    let wants: [&[&str]; 5] = [
        &[" pass (no review recorded)", count, "\nok: "],
        &[count, "\nok: "],
        &[
            count,
            "pass: every test linked to it passed. Whether they test all it says, tyr doesn't know.",
            " pass | unreviewed |",
        ],
        &["1 pass, over a link with no review recorded  (`tyr events run.log --strict`)"],
        &[
            "1 of the links counted here is suspect or has no review recorded (`tyr review --list`)\ncovered: ",
        ],
    ];
    for (args, wants) in commands.iter().zip(wants) {
        let out = said(args);
        for want in wants {
            assert!(out.contains(want), "{args:?}: {want}\n{out}");
        }
    }
    let r = said(&["events", "run.log", "--format", "json"]);
    let v: serde_json::Value = serde_json::from_str(&r).unwrap();
    let x = &v["types"][0]["through"][0];
    assert_eq!(x["pass_unreviewed"], 1);
    assert_eq!(x["items"][0]["status"], "pass");
    assert_eq!(x["items"][0]["targets"][0]["unreviewed"], true);

    said(&["review", &id(2)]);
    for args in commands {
        let out = said(args);
        assert!(!out.contains("a link with no review"), "{args:?}: {out}");
        assert!(!out.contains("(no review recorded)"), "{args:?}: {out}");
        assert!(!out.contains("links counted here"), "{args:?}: {out}");
    }
}

/// <tyr-item id="b8d2f6a1-7c49-4e05-a3b7-60e1c5f8d927" type="integrationtest">
/// A product and 23 projects that it lists and that use it, each with a link of its own without a
/// review and something that only `--strict` finds: `check`, `coverage`, `events`, `report` and
/// `info` in the product say nothing of either while its own links are reviewed, and once its own is
/// not, in lines that name no such project; with one project the same lines.
/// <tyr-link type="verifies" target="46d19a0e-b4e6-4cfb-8013-08f5f32c7894"></tyr-link>
/// <tyr-link type="verifies" target="fb116587-e9f0-4c8b-823b-8aad24ed4cad"></tyr-link>
/// <tyr-link type="verifies" target="4116197f-04d5-4822-be54-026f28577949"></tyr-link>
/// </tyr-item>
#[test]
fn a_product_says_its_own_doubts_only() {
    let id = |p: usize, n: usize| format!("aaaaaaaa-0000-4000-{:04x}-{n:012}", 0x8000 + p);
    let item = |p: usize, n: usize, kind: &str, link: &str| {
        let id = id(p, n);
        format!("<tyr-item id=\"{id}\" type=\"{kind}\">\n### {kind} {p}\n{link}</tyr-item>\n\n")
    };
    let doubts = |customers: usize| {
        let top = tempfile::tempdir().unwrap();
        let top = common::real_path(top.path());
        let listed = |ids: &[String]| {
            let of = |i: &String| format!("  - {{id: demo/{i}, path: ../{i}}}\n");
            ids.iter().map(of).collect::<String>()
        };
        let rest = concat!(
            "files:\n  - {name: markdown, tags: hidden}\nitems:\n  - {name: req, required_words: [shall]}\n  - name: test\n",
            "links:\n  - {name: verifies, from: test, to: req, review: true, require_incoming: true}\n",
            "event_sources:\n  - {name: run}\nevents:\n  - name: result\n    targets: [test]\n",
            "    fields: [{name: status, type: string}]\n",
            "    outcome: {field: status, pass: [ok], fail: [no], through: [verifies]}\n",
        );
        let names: Vec<String> = (1..=customers).map(|c| format!("c{c}")).collect();
        for (n, name) in std::iter::once("product".to_string())
            .chain(names.iter().cloned())
            .enumerate()
        {
            let dir = top.join(&name);
            std::fs::create_dir(&dir).unwrap();
            let others = match n {
                0 => listed(&names),
                _ => listed(&["product".to_string()]),
            };
            write_file(
                &dir,
                "tyr-model.yaml",
                &format!("id: demo/{name}\nexternals:\n{others}{rest}"),
            );
            let link = format!("<tyr-link type=\"verifies\" target=\"{}\"/>\n", id(n, 1));
            write_file(
                &dir,
                "a.md",
                &(item(n, 1, "req", "") + &item(n, 2, "test", &link)),
            );
        }
        let p = &top.join("product");
        let run = format!(
            "<tyr-event-source type=\"run\"/>\n<tyr-event target=\"{}\" type=\"result\" status=\"ok\"/>\n",
            id(0, 2)
        );
        write_file(p, "run.log", &run);
        let commands: [&[&str]; 5] = [
            &["check"],
            &["coverage"],
            &["events", "run.log"],
            &["report", "--events", "run.log"],
            &["info", "--events", "run.log"],
        ];
        let said = || {
            commands.map(|args| {
                let r = tyr(p, args);
                assert_eq!(r.code, 0, "{args:?}: {}{}", r.stdout, r.stderr);
                let doubt = |l: &&str| {
                    // To review says its zeros, as before.
                    let l = l.replace(", 0 with no review recorded", "");
                    l.contains("no review recorded") || l.contains("only with")
                };
                let of: Vec<String> = r.stdout.lines().filter(doubt).map(String::from).collect();
                assert!(!of.iter().any(|l| l.contains("demo/c")), "{args:?} {of:?}");
                of
            })
        };
        let unreviewed = said();
        let text = std::fs::read_to_string(p.join("a.md")).unwrap();
        write_file(
            p,
            "a.md",
            &text.replace("### req 0\n", "### req 0\n\nIt shall stop.\n"),
        );
        assert_eq!(tyr(p, &["review", &id(0, 2)]).code, 0);
        for (args, of) in commands.iter().zip(said()) {
            assert!(of.is_empty(), "{args:?} {of:?}");
        }
        unreviewed
    };
    let many = doubts(23);
    assert_eq!(many, doubts(1));
    for of in &many {
        assert!(!of.is_empty(), "{many:?}");
    }
}
