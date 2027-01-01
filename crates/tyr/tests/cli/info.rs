//! `tyr info` and `tyr coverage`, `--summary` and `--stamp`.

use super::*;

/// <tyr-item id="066103ba-9924-42ab-860a-e8af9da76e55" type="integrationtest">
/// `check`, `info` and `coverage` on the example project, as text and JSON: `info` names
/// the project, says how far it is with the command that lists each number, gives the check's result, documents per file type, items, links, review
/// counts, external projects with the links and references into them, and coverage in
/// numbers; `coverage` (and `cov`) lists the rules, narrowed by `--rule` and `--type`,
/// refuses an unknown link name or type, and without `--strict` succeeds whatever the
/// coverage.
/// <tyr-link type="verifies" target="4501c9cd-14c4-4059-952f-e9c84516d537"></tyr-link>
/// <tyr-link type="verifies" target="164b5713-a9c1-40d3-a3e1-5405c81ffa03"></tyr-link>
/// <tyr-link type="verifies" target="63192457-75ca-4ffd-9ff7-91138bca2a03"></tyr-link>
/// <tyr-link type="verifies" target="eea2e843-2d28-4208-836c-5250d4fcc6df"></tyr-link>
/// </tyr-item>
#[test]
fn check_info_and_coverage_on_example() {
    let d = example();
    let p = d.path();
    let r = tyr(p, &["check"]);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
    assert!(
        r.stdout
            .contains("ok: 8 items, 10 links, 8 references in 7 files"),
        "{}",
        r.stdout
    );

    let s = tyr(p, &["info"]).stdout;
    assert!(s.starts_with("Project     tyr/brake-example  "), "{s}");
    assert!(s.contains(", model tyr-model.yaml\n"), "{s}");
    // How far it is comes first, before what it holds.
    assert!(
        s.contains(concat!(
            ", model tyr-model.yaml\n",
            "Decided     sys_req: 2, 1 review, 1 approved\n",
            "            sw_req: 2, 1 draft, 1 approved\n",
            "Linked      3 of 3 tyr/brake-customer-reqs:customer_req have a sys_req  (`tyr coverage`)\n",
            "            2 of 2 sw_req have a refines link to sys_req\n",
            "            4 of 4 sw_req and sys_req have a test\n",
            "To review   0 links changed since their review, 0 with no review recorded\n",
            "To repair   0 errors, 0 warnings  (`tyr check`)\n",
            "Documents   ",
        )),
        "{s}"
    );
    assert!(
        s.contains(concat!(
            "\nDocuments   6 in 7 files scanned: 5 with items, 1 with only references, ",
            "lists or tables\n",
            "  cpp          1\n  markdown     3\n  py           1\n  rust         1\n",
        )),
        "{s}"
    );
    assert!(
        s.contains("\nExternals   1  (`tyr projects`)\n  tyr/brake-customer-reqs  3 items; from here 3 links, 1 reference\n"),
        "{s}"
    );
    assert!(
        s.contains("\nCoverage    (`tyr coverage` lists the items without the link)\n"),
        "{s}"
    );
    assert!(
        s.contains("  Every sw_req needs a refines link to sys_req: 2/2 (100%)\n"),
        "{s}"
    );
    assert!(!s.contains("missing:"), "{s}");

    let j = tyr(p, &["info", "--format", "json"]).json();
    assert_eq!(j["project"]["id"], "tyr/brake-example");
    assert_eq!(j["check"], json!({"errors": 0, "warnings": 0}));
    assert_eq!(j["documents"]["by_file_type"]["markdown"], 3);
    assert_eq!(j["items_by_type"]["test"], 3);
    assert_eq!(j["progress"][1]["type"], "sw_req");
    assert_eq!(
        (&j["progress"][1]["total"], &j["progress"][1]["done"]),
        (&json!(2), &json!(1))
    );
    assert_eq!(j["externals"][0]["links"], 3);
    assert_eq!(j["coverage"][2]["total"], 4);

    // Coverage: every rule, then narrowed.
    let r = tyr(p, &["coverage"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert_eq!(r.stdout.lines().count(), 4, "{}", r.stdout);
    assert!(
        r.stdout
            .ends_with("covered: 3 rules, every item has its links\n"),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["cov", "--rule", "verifies", "--type", "sw_req"]);
    assert_eq!(
        r.stdout,
        concat!(
            "  Every sw_req and every sys_req needs a verifies link from test: 2/2 (100%)\n",
            "covered: 1 rule, every item has its links\n"
        ),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["coverage", "--rule", "frob"]);
    assert_ne!(r.code, 0);
    assert!(
        r.stderr.contains("unknown link type 'frob'"),
        "{}",
        r.stderr
    );
    let r = tyr(p, &["cov", "-t", "sw_req", "--rule", "satisfies"]);
    assert_eq!(
        r.stdout,
        "No coverage rule of those link names or item types applies.\n"
    );
    // A rule without from/to applies to every type, so --type keeps it.
    let model = path(p, "tyr-model.yaml");
    let m = std::fs::read_to_string(&model).unwrap();
    std::fs::write(
        &model,
        m.replace(
            "  - name: relates\n    direction: down\n",
            "  - name: relates\n    direction: down\n    require_outgoing: warn\n",
        ),
    )
    .unwrap();
    let r = tyr(p, &["cov", "-t", "note", "--summary"]);
    assert!(
        r.stdout
            .starts_with("  Every item needs a relates link to any item: "),
        "{}",
        r.stdout
    );
    std::fs::write(&model, &m).unwrap();
    let r = tyr(p, &["coverage", "--type", "frob"]);
    assert!(
        r.stderr.contains("unknown item type 'frob'"),
        "{}",
        r.stderr
    );

    // Exit status 0 with an item missing its link.
    tyr(p, &["unlink", "SW-BRK-1", "refines", "SYS-BRK-1"]);
    let r = tyr(p, &["coverage", "--rule", "refines"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout.contains("1/2 (50%)\n    missing: SW-BRK-1 "),
        "{}",
        r.stdout
    );
    assert!(
        r.stdout.ends_with("gaps: 1 rule, 0 met; 1 missing link\n"),
        "{}",
        r.stdout
    );
}

/// <tyr-item id="8402c357-dd8f-4544-822b-e59f548fa6cf" type="integrationtest">
/// `coverage --strict` is a gate: it exits 0 when every rule shown is met, and 1, the
/// report printed in full, when an item misses its link (of a `warn` rule too), a rule
/// has no items in the paths given, no rule applies or a rule's project is not
/// available; it cannot be given with `--tui`.
/// <tyr-link type="verifies" target="164b5713-a9c1-40d3-a3e1-5405c81ffa03"></tyr-link>
/// </tyr-item>
#[test]
fn coverage_strict_is_a_gate() {
    let d = example();
    let p = d.path();
    let strict = |args: &[&str]| {
        let mut a = vec!["coverage", "--strict"];
        a.extend(args);
        tyr(p, &a)
    };
    let r = strict(&[]);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
    assert!(
        r.stdout
            .ends_with("covered: 3 rules, every item has its links\n")
    );

    // A rule with no items in the paths given; no rule at all.
    let r = strict(&["requirements/software"]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(r.stdout.contains(": none in scope\n"), "{}", r.stdout);
    assert_eq!(
        strict(&["--rule", "refines", "requirements/software"]).code,
        0
    );
    let r = strict(&["-t", "note"]);
    assert_eq!(
        (r.code, r.stdout.as_str()),
        (
            1,
            "failed: no coverage rule of those link names or item types, and --strict asks for a rule that is met\n"
        )
    );

    // An item without its link: the report in full all the same; without --strict, 0.
    tyr(p, &["unlink", "SW-BRK-1", "refines", "SYS-BRK-1"]);
    let r = strict(&[]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(r.stdout.contains("    missing: SW-BRK-1 "), "{}", r.stdout);
    assert!(r.stdout.ends_with("gaps: 3 rules, 2 met; 1 missing link\n"));
    assert_eq!(tyr(p, &["coverage"]).code, 0);
    assert_eq!(strict(&["--rule", "verifies"]).code, 0);
    tyr(p, &["link", "SW-BRK-1", "refines", "SYS-BRK-1"]);
    assert_eq!(strict(&[]).code, 0);

    // A `warn` rule's gap fails it too.
    let model = path(p, "tyr-model.yaml");
    let m = std::fs::read_to_string(&model).unwrap();
    let warn = m.replace(
        "  - name: relates\n    direction: down\n",
        "  - name: relates\n    direction: down\n    require_outgoing: warn\n",
    );
    assert_ne!(warn, m);
    std::fs::write(&model, warn).unwrap();
    let r = strict(&["--rule", "relates"]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(r.stdout.contains(" (wanted)\n"), "{}", r.stdout);
    std::fs::write(&model, &m).unwrap();

    // A rule over a project not available.
    let customer = d.top().join("brake-customer-reqs");
    let away = d.top().join("away");
    std::fs::rename(&customer, &away).unwrap();
    let r = strict(&["--rule", "satisfies"]);
    std::fs::rename(&away, &customer).unwrap();
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(r.stdout.contains("not checked"), "{}", r.stdout);

    let r = strict(&["--tui"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("cannot be used with"), "{}", r.stderr);
}

/// <tyr-item id="b075260a-883a-4f0d-9ff9-00ba7b6c058f" type="integrationtest">
/// `info` reports the load time per phase and the bytes scanned, as text and JSON.
/// <tyr-link type="verifies" target="6585ef0e-aa78-43b8-b446-bbe3e3dd481a"></tyr-link>
/// </tyr-item>
#[test]
fn info_load_time() {
    let d = example();
    let j = tyr(d.path(), &["info", "--format", "json"]).json();
    let t = &j["timing"];
    let f = |k: &str| t[k].as_f64().unwrap_or_else(|| panic!("{k} in {t}"));
    for k in ["model_ms", "scan_ms", "index_ms", "total_ms"] {
        assert!(f(k) >= 0.0, "{k}");
    }
    assert!(f("total_ms") > 0.0);
    let sum = f("model_ms") + f("scan_ms") + f("index_ms");
    assert!((sum - f("total_ms")).abs() < 0.05, "{t}");
    // Every file of a scanned type is read: Markdown, C++, Python and Rust here.
    fn size(dir: &std::path::Path) -> u64 {
        std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .map(|p| match p.extension().and_then(|e| e.to_str()) {
                _ if p.is_dir() => size(&p),
                Some("md" | "cpp" | "py" | "rs") => std::fs::metadata(&p).unwrap().len(),
                _ => 0,
            })
            .sum()
    }
    let size = size(d.path());
    assert!(size > 0);
    assert_eq!(t["bytes_scanned"].as_u64().unwrap(), size, "{t}");
    let text = tyr(d.path(), &["info"]).stdout;
    let line = text.lines().last().unwrap();
    assert!(
        line.starts_with("Load time ") && line.contains(" ms: model "),
        "{text}"
    );
    assert!(line.contains("(7 files, "), "{line}");
}

/// <tyr-item id="5f3b8d2e-9a1c-4e7b-8d6f-2c4a0e9b7d31" type="integrationtest">
/// `check --summary` counts the diagnostics per code and link rule with the first three and
/// the keys of the first 20 items, then how many more, keeping totals and exit status, and
/// `coverage --summary` gives coverage without the uncovered items.
/// <tyr-link type="verifies" target="ce20e746-d2fa-4c42-b096-04a33011d54e"></tyr-link>
/// </tyr-item>
#[test]
fn check_and_coverage_in_brief() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    std::fs::write(
        p.join("tyr-model.yaml"),
        "items:\n  - name: req\n  - name: test\nlinks:\n  - {name: verifies, from: test, to: req, require_incoming: warn}\n  - {name: implements, from: test, to: req, require_incoming: warn}\n",
    )
    .unwrap();
    let mut text = String::new();
    for n in 1..=25 {
        text.push_str(&format!(
            "<tyr-item id=\"{n:08x}-0000-4000-8000-000000000000\" type=\"req\">\nReq {n}\n</tyr-item>\n\n"
        ));
    }
    std::fs::write(p.join("r.md"), text).unwrap();
    let full = tyr(p, &["check", "--format", "json"]).json();
    let r = tyr(p, &["check", "--summary", "--format", "json"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let j = r.json();
    assert_eq!(j["warnings"], full["warnings"]);
    assert!(j.get("diagnostics").is_none(), "{j}");
    let rules: Vec<&serde_json::Value> = j["summary"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["code"] == "missing-incoming-link")
        .collect();
    assert_eq!(rules.len(), 2, "{j}");
    let missing = rules
        .iter()
        .find(|c| c["rule"].as_str().unwrap().contains("'verifies'"))
        .unwrap();
    assert_eq!(missing["count"], 25, "{j}");
    assert_eq!(missing["examples"].as_array().unwrap().len(), 3);
    assert_eq!(missing["items"].as_array().unwrap().len(), 20, "{j}");
    assert_eq!(missing["items_more"], 5, "{j}");
    let text = tyr(p, &["check", "--summary"]).stdout;
    assert!(
        text.contains("and 22 more: 00000004, 00000005")
            && text.contains("00000014, and 5 more items (`tyr check`)")
            && text.contains("25 items, each needs at least one incoming 'implements' link"),
        "{text}"
    );

    let j = tyr(p, &["coverage", "--summary", "--format", "json"]).json();
    assert_eq!(j["rules"][0]["total"], 25, "{j}");
    assert!(j["rules"][0].get("uncovered").is_none(), "{j}");
    let j = tyr(p, &["cov", "--format", "json"]).json();
    assert_eq!(j["rules"][0]["uncovered"].as_array().unwrap().len(), 25);
}

/// <tyr-item id="6d11f33b-ba39-4265-81a2-b0cb59e0f7ad" type="integrationtest">
/// `check --summary` counts the items without a rule's outgoing link as one group, whatever its
/// message says of one of them (its own command, links to obsolete items or to none), which the
/// examples show; those of another rule are another group.
/// <tyr-link type="verifies" target="ce20e746-d2fa-4c42-b096-04a33011d54e"></tyr-link>
/// </tyr-item>
#[test]
fn missing_outgoing_links_are_one_group() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let model = concat!(
        "files:\n  - {name: markdown, tags: hidden}\nitems:\n  - name: sys\n  - name: req\nlinks:\n",
        "  - {name: refines, from: req, to: sys, require_outgoing: true}\n",
        "  - {name: uses, from: req, to: sys, require_outgoing: true}\n",
    );
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    let id = |n: usize| format!("{n:08x}-0000-4000-8000-000000000000");
    let link = |n: usize| format!("<tyr-link type=\"refines\" target=\"{}\"/>\n", id(n));
    let mut text = format!(
        "<tyr-item id=\"{}\" type=\"sys\" obsolete=\"true\">\nOld\n</tyr-item>\n\n",
        id(99)
    );
    for n in 1..=5 {
        let link = match n {
            1 => link(99),
            2 => link(77),
            3 => link(99) + &link(77),
            _ => String::new(),
        };
        text += &format!(
            "<tyr-item id=\"{}\" type=\"req\">\nReq {n}\n{link}</tyr-item>\n\n",
            id(n)
        );
    }
    std::fs::write(p.join("r.md"), text).unwrap();
    let j = tyr(p, &["check", "--summary", "--format", "json"]).json();
    let groups: Vec<(&str, u64, usize)> = (j["summary"].as_array().unwrap().iter())
        .filter(|c| c["code"] == "missing-outgoing-link")
        .map(|c| {
            let items = c["items"].as_array().unwrap().len();
            (
                c["rule"].as_str().unwrap(),
                c["count"].as_u64().unwrap(),
                items,
            )
        })
        .collect();
    assert_eq!(
        groups,
        [
            ("needs at least one outgoing 'refines' link to sys", 5, 5),
            ("needs at least one outgoing 'uses' link to sys", 5, 5),
        ]
    );
    let text = tyr(p, &["check", "--summary"]).stdout;
    for part in [
        "error[missing-outgoing-link]: 5 items, each needs at least one outgoing 'refines' link to sys\n",
        "link to sys; the link to 00000063 does not count: it is obsolete (`tyr link 00000001 refines",
        "link to sys; its link to 0000004d leads to no item\n",
        "  and 2 more: 00000004, 00000005\n",
    ] {
        assert!(text.contains(part), "{part}\n{text}");
    }
}

/// <tyr-item id="0b8e5d3f-6a2c-4f71-9d4e-c1a7b3e9f052" type="integrationtest">
/// `tyr init --id` writes that id; `tyr info` names a requirement's alternatives in its
/// rule and JSON, and counts a link of either name.
/// <tyr-link type="verifies" target="7dc3a6e7-06c1-4b49-922e-e8ce8e556cbc"></tyr-link>
/// <tyr-link type="verifies" target="d34143d7-0713-4626-996b-6d01e4ad46f2"></tyr-link>
/// </tyr-item>
#[test]
fn coverage_alternatives_on_the_command_line() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let r = tyr(p, &["init", "--id", "acme/brakes"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(read(p, "tyr-model.yaml").contains("\nid: acme/brakes\n"));
    assert_ne!(tyr(p, &["init", "--force", "--id", "Not An Id"]).code, 0);

    std::fs::write(
        p.join("tyr-model.yaml"),
        "items:\n  - name: stk\n  - name: reg\n  - name: sys\nlinks:\n  - {name: satisfies, from: sys, to: stk}\n  - name: complies_with\n    from: sys\n    to: reg\n    require_outgoing: {any_of: [satisfies, complies_with], severity: warn}\n",
    )
    .unwrap();
    std::fs::write(
        p.join("r.md"),
        "<tyr-item id=\"11111111-1111-4111-8111-111111111111\" type=\"stk\">\nNeed.\n</tyr-item>\n\n\
         <tyr-item id=\"21111111-1111-4111-8111-111111111111\" type=\"sys\">\nShall.\n<tyr-link type=\"satisfies\" target=\"11111111-1111-4111-8111-111111111111\"/>\n</tyr-item>\n\n\
         <tyr-item id=\"31111111-1111-4111-8111-111111111111\" type=\"sys\">\nShall too.\n</tyr-item>\n",
    )
    .unwrap();
    let j = tyr(p, &["info", "--format", "json"]).json();
    let c = &j["coverage"][0];
    assert_eq!(c["any_of"], json!(["satisfies"]), "{j}");
    assert!(
        c["rule"]
            .as_str()
            .unwrap()
            .contains("complies_with or satisfies"),
        "{j}"
    );
    assert_eq!(
        (c["covered"].clone(), c["total"].clone()),
        (json!(1), json!(2))
    );
    let r = tyr(p, &["check"]);
    assert_eq!(r.code, 0, "{}", r.stdout);
    assert!(
        r.stdout.contains("'complies_with' or 'satisfies'"),
        "{}",
        r.stdout
    );
}

/// <tyr-item id="cfddc94a-6b8b-4eb5-b52e-180ce16a87a9" type="integrationtest">
/// `tyr info` counts references and lists as text and JSON: in items and outside them,
/// stale and dangling ones, the items referred to and documents without items; a path
/// limits them, and a project without references shows no such counts.
/// <tyr-link type="verifies" target="39a8c2bb-1d07-4a92-be38-e1cbf2174244"></tyr-link>
/// </tyr-item>
#[test]
fn reference_counts_in_info() {
    let d = example();
    let p = d.path();
    // The customer's project has no reference.
    let customer = d.top().join("brake-customer-reqs");
    let r = tyr(&customer, &["info"]);
    assert!(!r.stdout.contains("References"), "{}", r.stdout);
    assert!(
        tyr(&customer, &["info", "--format", "json"])
            .json()
            .get("refs")
            .is_none()
    );

    write_file(
        p,
        "requirements/notes.md",
        "# Overview\n\n<tyr-list>\n\n- <tyr-ref target=\"SYS-BRK-1\"/>\n- <tyr-ref target=\"nope\"/>\n\n</tyr-list>\n",
    );
    let sys = read(p, "requirements/system/brake.md").replacen(
        "### Brake light\n",
        "### Brake light\n\nAs <tyr-ref target=\"7712bd70-d5e9-4d9f-92a2-e1c40e5490e6\">[SYS-BRK-1](brake.md#brake-on-pedal-press)</tyr-ref> says.\n",
        1,
    );
    write_file(p, "requirements/system/brake.md", &sys);
    let r = tyr(p, &["info"]);
    assert!(
        r.stdout.contains(
            "References  11 (1 stale, 1 dangling), to 6 items\n  in items          3\n  outside items     8\n  lists             3\n  tables            1\n  queries           2\n"
        ),
        "{}",
        r.stdout
    );
    assert!(
        r.stdout
            .contains(": 5 with items, 2 with only references, lists or tables\n"),
        "{}",
        r.stdout
    );
    let j = tyr(p, &["info", "--format", "json"]).json();
    assert_eq!(
        j["refs"],
        json!({"total": 11, "in_items": 3, "outside_items": 8, "stale": 1, "dangling": 1,
               "items_referred_to": 6, "lists": 3, "tables": 1, "queries": 2, "stale_queries": 0,
               "invalid_queries": 0})
    );
    assert_eq!(j["documents"]["without_items"], 2);
    let j = tyr(p, &["info", "requirements/system", "--format", "json"]).json();
    assert_eq!(j["refs"]["total"], 1);
    assert_eq!(j["documents"]["without_items"], 0);
}

/// <tyr-item id="e65ca8f8-0b14-4080-b98c-091b09169d93" type="integrationtest">
/// In a project whose own folder is laid out as a repository with a program as
/// `core.fsmonitor`, `check --stamp` makes its report, says why there is no history and
/// starts nothing; `log`, `diff` and `impact` fail with that reason.
/// <tyr-link type="verifies" target="741b1eea-a2c6-4901-a8aa-e007f81da190"></tyr-link>
/// </tyr-item>
#[test]
fn a_hidden_repository_is_named_and_not_used() {
    let d = example();
    let p = d.path();
    if !git(p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let text = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), text).unwrap();
    assert!(git(p, &["init", "-q", "--bare", "."]));
    for (k, v) in [
        ("core.bare", "false"),
        ("core.worktree", "."),
        ("core.fsmonitor", "echo ran >> ran.txt; :"),
    ] {
        assert!(git(p, &["config", k, v]));
    }
    let _ = std::fs::remove_file(p.join("ran.txt"));
    let allowed = git(p, &["-c", "safe.bareRepository=explicit", "status"]);
    if allowed {
        eprintln!("git before 2.38 has no safe.bareRepository: skipped");
        return;
    }
    let r = tyr(p, &["check", "--stamp", "--format", "json"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let problem = r.json()["stamp"]["problem"].to_string();
    assert!(
        problem.contains("is laid out as a git repository"),
        "{problem}"
    );
    for args in [&["log"][..], &["log", "SW-BRK-1"], &["diff"], &["impact"]] {
        let r = tyr(p, args);
        assert_eq!(r.code, 2, "{args:?}: {}", r.stdout);
        assert!(
            r.stderr.contains("is laid out as a git repository"),
            "{}",
            r.stderr
        );
    }
    assert!(!p.join("ran.txt").exists(), "git started the program");
    assert!(git(p, &["-c", "safe.bareRepository=all", "status"]));
    assert!(p.join("ran.txt").exists(), "the trap works");
}

/// <tyr-item id="b3233341-bb14-4e76-bf24-3dc4d0074b51" type="integrationtest">
/// `--stamp` on `check`, `coverage`, `info` and `review --list` names tyr's version, the
/// model file with the SHA-256 of its bytes and, with `vcs: git`, the last commit and
/// whether the files differ (a file not added yet too, if it holds a tag), for the project and its external
/// project, as `stamp` in JSON and a last line `stamp: …` in text; without `vcs:` there is
/// no commit and nothing else is said; `vcs: git` outside a work tree is named as the
/// stamp's `problem` and the report is made all the same; without `--stamp` nothing
/// changes; marking links reviewed refuses it.
/// <tyr-link type="verifies" target="c1131a4c-4f89-4ee5-9c49-a23dc41875f0"></tyr-link>
/// </tyr-item>
#[test]
fn stamp_names_tyr_model_and_commit() {
    let d = example();
    let p = d.path();
    let version = env!("CARGO_PKG_VERSION");
    let model = tyr_core::model::sha256_hex(&std::fs::read(p.join("tyr-model.yaml")).unwrap());

    // Without version control: the tool and the models only.
    let mut plain = tyr(p, &["info", "--format", "json"]).json();
    assert!(plain.get("stamp").is_none(), "{plain}");
    let j = tyr(p, &["info", "--stamp", "--format", "json"]).json();
    plain["stamp"] = j["stamp"].clone();
    plain["timing"] = j["timing"].clone();
    assert_eq!(plain, j, "--stamp adds `stamp` and nothing else");
    let s = &j["stamp"];
    assert_eq!(s["tyr"], version);
    assert!(s.get("build").is_none(), "{s}");
    assert_eq!(
        s["model"],
        json!({"file": "tyr-model.yaml", "sha256": model})
    );
    assert!(s.get("vcs").is_none(), "{s}");
    let e = &s["externals"][0];
    assert_eq!(e["id"], "tyr/brake-customer-reqs");
    assert_eq!(e["model"]["file"], "tyr-model.yaml");
    assert!(e.get("vcs").is_none() && e.get("problem").is_none(), "{e}");
    let short = &model[..12];
    let r = tyr(p, &["check", "--stamp"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let last = r.stdout.lines().last().unwrap();
    assert!(
        last.starts_with(&format!(
            "stamp: tyr {version}, model tyr-model.yaml sha256 {short}; external tyr/brake-customer-reqs: model tyr-model.yaml sha256 "
        )) && !last.contains("commit"),
        "{last}"
    );
    assert!(!tyr(p, &["check"]).stdout.contains("stamp"));

    // With git: the last commit, and whether the files differ from it.
    if !git(p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let text = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), text).unwrap();
    let r = tyr(p, &["check", "--stamp", "--format", "json"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let s = r.json()["stamp"].clone();
    assert!(
        s.get("vcs").is_none()
            && s["problem"]
                .as_str()
                .is_some_and(|m| m.contains("not inside a git work tree")),
        "{s}"
    );
    let top = p.parent().unwrap();
    assert!(git(top, &["init", "-q"]));
    assert!(git(top, &["add", "-A"]));
    assert!(git(top, &["commit", "-q", "-m", "First"]));
    let head = tyr_core::vcs::command_outside_repository("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(top)
        .output()
        .unwrap();
    let head = String::from_utf8(head.stdout).unwrap().trim().to_string();
    for args in [
        vec!["check", "--stamp"],
        vec!["coverage", "--stamp"],
        vec!["info", "--stamp"],
        vec!["review", "--list", "--stamp"],
    ] {
        let mut a = args.clone();
        a.extend(["--format", "json"]);
        let s = tyr(p, &a).json()["stamp"].clone();
        assert_eq!(
            s["vcs"],
            json!({"commit": head, "dirty": false}),
            "{args:?}: {s}"
        );
        assert_eq!(s["externals"][0]["vcs"], s["vcs"], "{args:?}: {s}");
        let r = tyr(p, &args);
        let last = r.stdout.lines().last().unwrap_or_default();
        assert!(
            last.starts_with("stamp: tyr ")
                && last.contains(&format!(", commit {} (clean); external ", &head[..12])),
            "{args:?}: {}",
            r.stdout
        );
    }
    let sys = read(p, "requirements/system/brake.md") + "\n";
    std::fs::write(p.join("requirements/system/brake.md"), sys).unwrap();
    let s = tyr(p, &["coverage", "--stamp", "--format", "json"]).json()["stamp"].clone();
    assert_eq!(s["vcs"]["dirty"], true);
    assert_eq!(s["externals"][0]["vcs"]["dirty"], false, "{s}");
    let r = tyr(p, &["coverage", "--stamp"]);
    assert!(
        r.stdout.contains(&format!(
            ", commit {} (uncommitted changes); external ",
            &head[..12]
        )),
        "{}",
        r.stdout
    );
    // A file not added yet makes the files differ too when it holds a tag, and only then.
    assert!(git(top, &["commit", "-q", "-am", "Second"]));
    let clean = tyr(p, &["info", "--stamp", "--format", "json"]).json();
    assert_eq!(clean["stamp"]["vcs"]["dirty"], false);
    write_file(p, "requirements/new.md", "# New\n");
    let s = tyr(p, &["info", "--stamp", "--format", "json"]).json();
    assert_eq!(s["stamp"]["vcs"]["dirty"], false, "{s}");
    write_file(p, "requirements/new.md", "<tyr-ref target=\"SW-BRK-1\">\n");
    let s = tyr(p, &["info", "--stamp", "--format", "json"]).json()["stamp"].clone();
    assert_eq!(s["vcs"]["dirty"], true, "{s}");
    let r = tyr(p, &["review", "SW-BRK-1", "--stamp"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains("`tyr review --list --stamp`"),
        "{}",
        r.stderr
    );
}

/// <tyr-item id="164e2d70-072e-4153-9e3d-1400d1664d26" type="integrationtest">
/// `coverage`, `info`, `model`, `events` and `report` show the exceptions of a link rule
/// with their counts and reasons; with `severity: off` only `model` and `events` do.
/// <tyr-link type="verifies" target="2ac2b45d-aa32-49db-bff9-50c90feca33b"></tyr-link>
/// <tyr-link type="verifies" target="0c8b0838-a380-405e-8246-924c98c1b538"></tyr-link>
/// <tyr-link type="verifies" target="5d967953-a031-400b-a490-1960e7a52997"></tyr-link>
/// <tyr-link type="verifies" target="c45c2b5b-ca82-4af9-b793-141727e33326"></tyr-link>
/// </tyr-item>
#[test]
fn exceptions_on_the_command_line() {
    let d = tempfile::tempdir().unwrap();
    let p = &real_path(d.path());
    copy_dir(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../validation/cases/events-except"),
        p,
    );
    let out = tyr(p, &["coverage"]).stdout;
    assert!(
        out.contains(concat!(
            "  Every req needs a verifies link from test, with 1 exception: 1/2 (50%) (wanted)\n",
            "    not needed by 3 items:\n",
            "      (a) 3 items `verified_by == \"review\"`: Verified by a review, not by a test.\n",
            "      2 of them have the link all the same: R-4, R-5\n",
            "    missing: R-6 ",
        )),
        "{out}"
    );
    assert!(
        out.ends_with("gaps: 1 rule, 0 met; 1 missing link; 3 items need none\n"),
        "{out}"
    );
    let out = tyr(p, &["info"]).stdout;
    assert!(out.contains("    not needed by 3 items\n"), "{out}");
    let out = tyr(p, &["model"]).stdout;
    assert!(
        out.contains(concat!(
            "  Every req needs a verifies link from test, with 1 exception (wanted)\n",
            "    (a) not needed by `verified_by == \"review\"`: Verified by a review, not by a test.\n",
        )),
        "{out}"
    );
    let out = tyr(p, &["events", "run.log"]).stdout;
    for want in [
        "    no link needed:\n      (a) 1 item `verified_by == \"review\"`: Verified by a review, not by a test.\n",
        "    fail  R-4 ",
        "    no link  R-6 ",
        "    no link needed (a)  R-3 ",
        "1 no link, 1 no link needed, 1 pass\n",
    ] {
        assert!(out.contains(want), "{want}\n{out}");
    }
    let out = tyr(p, &["events", "run.log", "--summary"]).stdout;
    assert!(!out.contains("R-3") && out.contains("R-6"), "{out}");
    let out = tyr(p, &["report"]).stdout;
    assert!(
        out.contains("**Not needed (a) by 3 items**, items `verified_by == \"review\"`"),
        "{out}"
    );

    // Not required: nothing to cover, the exceptions still said.
    let model = p.join("tyr-model.yaml");
    let text = std::fs::read_to_string(&model).unwrap();
    std::fs::write(&model, text.replace("severity: warn", "severity: off")).unwrap();
    let out = tyr(p, &["coverage"]).stdout;
    assert!(out.starts_with("No coverage rule applies"), "{out}");
    let out = tyr(p, &["model"]).stdout;
    assert!(
        out.contains("incoming not required (off)")
            && out.contains("  req: verifies link from test\n    (a) not needed by"),
        "{out}"
    );
    let out = tyr(p, &["events", "run.log"]).stdout;
    assert!(out.contains("    no link needed (a)  R-3 "), "{out}");
}

/// A copy of the validation case `name`, to change.
fn case_copy(name: &str) -> tempfile::TempDir {
    fn copy(from: &std::path::Path, to: &std::path::Path) {
        std::fs::create_dir_all(to).unwrap();
        for e in std::fs::read_dir(from).unwrap().map(|e| e.unwrap()) {
            match e.path().is_dir() {
                true => copy(&e.path(), &to.join(e.file_name())),
                false => std::fs::write(to.join(e.file_name()), std::fs::read(e.path()).unwrap())
                    .unwrap(),
            }
        }
    }
    let cases = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../validation/cases");
    let d = tempfile::tempdir().unwrap();
    copy(&cases.join(name), d.path());
    d
}

/// <tyr-item id="3f8f1c0e-6a57-4d1b-b0b2-8e4c5f1d7a96" type="integrationtest">
/// Over a file that cannot be read `coverage --strict` and `events --strict` fail and say why, in
/// `coverage` also with paths, a gap beside it and no `--strict`, where both exit 0; `report`
/// says it beside the coverage and `info` before every number; saved as UTF-8, or without a tag
/// in it, nothing is said and both gates pass.
/// <tyr-link type="verifies" target="689d930b-f8b9-447d-a8f9-222d4b887329"></tyr-link>
/// <tyr-link type="verifies" target="164b5713-a9c1-40d3-a3e1-5405c81ffa03"></tyr-link>
/// <tyr-link type="verifies" target="b7db494a-6c49-43a6-a53b-d7472e08b1c4"></tyr-link>
/// </tyr-item>
#[test]
fn a_gate_is_not_green_over_an_unread_file() {
    let d = case_copy("events-unread");
    let p = d.path();
    let model = std::fs::read_to_string(p.join("tyr-model.yaml")).unwrap();
    let rule = model.replace("to: req}", "to: req, require_incoming: true}");
    assert_ne!(rule, model);
    std::fs::write(p.join("tyr-model.yaml"), rule).unwrap();
    let says = "1 place could not be read, so items may be missing here (`tyr check`)";
    let last = |args: &[&str]| {
        let r = tyr(p, args);
        (r.code, r.stdout.lines().last().unwrap().to_string())
    };
    let covered = "covered: 1 rule, every item has its links";
    for paths in [&[][..], &["r.md"]] {
        let with = |args: &[&'static str]| [args, paths].concat();
        assert_eq!(
            last(&with(&["coverage"])),
            (0, format!("{covered}; {says}"))
        );
        let strict = last(&with(&["coverage", "--strict"]));
        assert_eq!(strict, (1, format!("failed: {says}")));
    }
    let events = tyr(p, &["events", "run.log", "--strict"]);
    assert_eq!(events.code, 1, "{}", events.stdout);
    let warning = format!("latin1.md:2:1: warning[items-not-read]: {says}\n");
    assert_eq!(
        events.stdout.matches(&warning).count(),
        1,
        "{}",
        events.stdout
    );
    assert_eq!(tyr(p, &["events", "run.log"]).code, 0);
    let info = tyr(p, &["info"]).stdout;
    let lines: Vec<&str> = info.lines().take(3).collect();
    assert_eq!(
        lines[1],
        "Not read    1 place: the numbers below may lack items  (`tyr check`)"
    );
    assert!(lines[2].starts_with("Linked "), "{info}");
    let report = tyr(p, &["report", "--events", "run.log"]).stdout;
    let beside = format!("1 of 1 rule met, 0 missing links, **{says}** · **Events:**");
    assert!(report.contains(&beside), "{report}");

    // Two reasons at once: both are told, and JSON says the same.
    let r = std::fs::read_to_string(p.join("r.md")).unwrap();
    std::fs::write(p.join("r.md"), r.replace("<tyr-link", "link")).unwrap();
    let gap = format!("gaps: 1 rule, 0 met; 1 missing link; {says}");
    assert_eq!(last(&["coverage", "--strict"]), (1, gap));
    let v = tyr(p, &["coverage", "--strict", "--format", "json"]);
    assert_eq!(v.code, 1);
    let v = v.json();
    assert_eq!(v["doubts"]["not_read"][0]["places"], 1);
    assert_eq!(v["rules"][0]["covered"], 0);
    std::fs::write(p.join("r.md"), r).unwrap();

    // Read, or nothing of tyr's in it.
    let bytes = std::fs::read(p.join("latin1.md")).unwrap();
    let text = String::from_utf8_lossy(&bytes).into_owned();
    for text in [
        text.replace("type=\"req\"", "type=\"test\""),
        "20 °C\n".into(),
    ] {
        std::fs::write(p.join("latin1.md"), text).unwrap();
        assert_eq!(last(&["coverage", "--strict"]), (0, covered.to_string()));
        assert_eq!(tyr(p, &["events", "run.log", "--strict"]).code, 0);
        for args in [
            &["info"][..],
            &["report", "--events", "run.log"],
            &["check"],
        ] {
            let said = tyr(p, args).stdout;
            assert!(
                !said.contains("not be read") && !said.contains("Not read"),
                "{said}"
            );
        }
    }
}
