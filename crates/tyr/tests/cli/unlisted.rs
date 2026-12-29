//! Projects that only another one lists: the other customers of a product (SW-PROJ-15).

use super::*;
use std::path::{Path, PathBuf};

/// The customers of the product beside `app`.
const OTHERS: usize = 20;

/// Every command that a customer's evidence or its reviews come from.
const COMMANDS: &[&[&str]] = &[
    &["check", "--strict", "--stamp"],
    &["check", "--require-externals"],
    &["coverage", "--strict", "--stamp"],
    &["events", "run.log", "--strict"],
    &["events", "run.log", "--strict", "--head", "HEAD"],
    &["report", "--events", "run.log"],
    &["report", "--events", "run.log", "--head", "HEAD"],
    &["report", "--base", "HEAD~1"],
    &["report", "--base", "HEAD~1", "--head", "HEAD"],
    &["report", "--since", "HEAD~1"],
    &["diff", "--base", "HEAD~1"],
    &["diff", "--base", "HEAD~1", "-q", "linked_from(\"met_by\")"],
    &["impact", "--base", "HEAD~1"],
    &["log"],
    &["info", "--stamp"],
    &["review", "--list", "--stamp"],
    &[
        "list",
        "--project",
        "x/lib",
        "-q",
        "linked_from(\"met_by\")",
    ],
    &["list", "--project", "x/lib", "-q", "reached_by(\"N-1\")"],
    &["list", "--project", "x/lib", "--select", "key,linked_from"],
    &["list", "--search", "Wipe"],
];

/// What a customer's project holds: a need met by the product's requirement `req`, a rule that
/// asks for a link to what it uses, and events whose rule leaves out what it does not use.
fn customer(dir: &Path, name: &str, n: usize, req: usize, more: &str) {
    let model = format!(
        concat!(
            "id: x/{}\nvcs: git\nexternals:\n  - {{id: x/lib, path: ../lib, version: v1.0}}\n{}",
            "files:\n  - {{name: markdown, tags: hidden}}\n",
            "items:\n  - {{name: need, fields: [{{name: key, type: string, unique: true}}]}}\n",
            "links:\n  - {{name: met_by, from: need, to: 'x/lib:req', review: true}}\n",
            "  - name: allocates\n    from: need\n    to: 'x/lib:req'\n    require_incoming:\n",
            "      except: [{{items: '!linked_from(\"met_by\")', reason: Not used here.}}]\n",
            "event_sources:\n  - name: rig\n    default_event: result\n",
            "    fields: [{{name: commit, type: string, role: commit}}]\n",
            "events:\n  - name: result\n    targets: ['x/lib:test']\n",
            "    fields: [{{name: status, type: {{type: enum, values: [passed, failed]}}}}]\n",
            "    outcome: {{field: status, pass: [passed], fail: [failed], through: ['x/lib:verifies']}}\n",
            "    out_of_scope: [{{items: '!linked_from(\"met_by\")', reason: Not used here.}}]\n",
        ),
        name, more
    );
    let link = |ty: &str| {
        let to = used_id('a', req);
        format!("<tyr-link type=\"{ty}\" target=\"{to}\" project=\"x/lib\"/>\n")
    };
    let need = |text: &str| {
        format!(
            "<tyr-item id=\"{}\" type=\"need\" key=\"N-1\">\n{text}\n{}{}</tyr-item>\n",
            used_id('c', n),
            link("met_by"),
            link("allocates")
        )
    };
    write_file(dir, "tyr-model.yaml", &model);
    write_file(dir, "n.md", &need("Wash."));
    assert!(git(dir, &["init", "-q"]) && git(dir, &["add", "-A"]));
    assert!(git(dir, &["commit", "-qm", "one"]));
    write_file(dir, "n.md", &need("Wash the lens."));
    assert_eq!(tyr(dir, &["review", "."]).code, 0);
    assert!(git(dir, &["commit", "-qam", "two"]));
}

/// The product `lib`, which lists every customer: `app`, which needs its first requirement,
/// and the others, which need the second, that no test verifies. `None` without git.
fn family(more: &str) -> Option<(tempfile::TempDir, PathBuf)> {
    let d = tempfile::tempdir().unwrap();
    let top = common::real_path(d.path());
    let lib = top.join("lib");
    let others: String = (1..=OTHERS)
        .map(|n| format!("  - {{id: x/rival{n}, path: ../rival{n}}}\n"))
        .collect();
    let model = format!(
        concat!(
            "id: x/lib\nvcs: git\nexternals:\n  - {{id: x/app, path: ../app}}\n{}",
            "files:\n  - {{name: markdown, tags: hidden}}\nitems:\n",
            "  - {{name: req, fields: [{{name: key, type: string, unique: true}}]}}\n",
            "  - {{name: test, fields: [{{name: key, type: string, unique: true}}]}}\n",
            "links:\n  - {{name: verifies, from: test, to: req}}\n",
        ),
        others
    );
    write_file(&lib, "tyr-model.yaml", &model);
    let text = format!(
        concat!(
            "<tyr-item id=\"{0}\" type=\"req\" key=\"R-1\">\nWash.\n</tyr-item>\n\n",
            "<tyr-item id=\"{1}\" type=\"req\" key=\"R-2\">\nWipe.\n</tyr-item>\n\n",
            "<tyr-item id=\"{2}\" type=\"test\" key=\"T-1\">\nTry.\n",
            "<tyr-link type=\"verifies\" target=\"{0}\"/>\n</tyr-item>\n",
        ),
        used_id('a', 1),
        used_id('a', 2),
        used_id('b', 1)
    );
    write_file(&lib, "r.md", &text);
    if !(git(&lib, &["init", "-q"]) && git(&lib, &["add", "-A"])) {
        eprintln!("git is not installed: skipped");
        return None;
    }
    assert!(git(&lib, &["commit", "-qm", "one"]) && git(&lib, &["tag", "v1.0"]));
    let app = top.join("app");
    customer(&app, "app", 1, 1, more);
    for n in 1..=OTHERS {
        customer(
            &top.join(format!("rival{n}")),
            &format!("rival{n}"),
            n + 1,
            2,
            "",
        );
    }
    let run = format!(
        "<tyr-event-source type=\"rig\" commit=\"{}\"/>\n<tyr-event target=\"{}\" status=\"passed\"/>\n",
        git_out(&lib, &["rev-parse", "HEAD"]).trim(),
        used_id('b', 1)
    );
    write_file(&app, "run.log", &run);
    Some((d, top))
}

/// What each command prints in `dir`, as text and as JSON, without how long `info` took.
fn answers(dir: &Path) -> Vec<(String, i32, String)> {
    let mut out = Vec::new();
    for args in COMMANDS {
        for json in [false, true] {
            let mut all = args.to_vec();
            if json {
                all.extend(["--format", "json"]);
            }
            let r = tyr(dir, &all);
            assert!(r.code < 2, "{all:?}: {}", r.stderr);
            let mut text = r.stdout.clone() + &r.stderr;
            if args[0] == "info" && json {
                let mut v = r.json();
                v.as_object_mut().unwrap().remove("timing");
                text = v.to_string();
            }
            let timed = |l: &&str| args[0] != "info" || json || !l.contains(" ms");
            let text: Vec<&str> = text.lines().filter(timed).collect();
            out.push((all.join(" "), r.code, text.join("\n")));
        }
    }
    out
}

/// <tyr-item id="e2698f57-e424-4585-87dd-495dcf35f4ba" type="integrationtest">
/// In the project of one customer of a product that lists 21, no command that evidence or
/// reviews come from names another customer or its directory, in text or JSON, and each prints
/// the very same, with the same exit status, when the others are not on the machine: check,
/// coverage, events and reports of the working tree and of a version, change reports, diff,
/// impact, log, info, reviews and lists. A requirement that only others use is out of scope and
/// excused, so that the gates pass. The product's own project still names every customer and
/// counts their links, and warns of each that is gone.
/// <tyr-link type="verifies" target="d48497a5-428e-4091-8d19-c9c9f3660b80"></tyr-link>
/// <tyr-link type="verifies" target="ad2b3f7a-ad86-4006-8217-d183e52a3335"></tyr-link>
/// <tyr-link type="verifies" target="c1131a4c-4f89-4ee5-9c49-a23dc41875f0"></tyr-link>
/// </tyr-item>
#[test]
fn a_customer_takes_no_notice_of_the_others() {
    let Some((_d, top)) = family("") else { return };
    let (app, lib) = (top.join("app"), top.join("lib"));
    let there = answers(&app);
    for (what, _, text) in &there {
        assert!(!text.contains("rival"), "{what} names a stranger:\n{text}");
    }
    let code = |what: &str| there.iter().find(|a| a.0 == what).unwrap().1;
    for gate in [
        "check --require-externals",
        "coverage --strict --stamp",
        "events run.log --strict",
        "events run.log --strict --head HEAD",
    ] {
        assert_eq!(code(gate), 0, "{gate}");
    }

    let listed = |q: &str| tyr(&lib, &["list", "-q", q]).stdout;
    assert!(listed("linked_from(\"met_by\")").contains("R-2"));
    let stamp = tyr(&lib, &["check", "--stamp"]).stdout;
    let info = tyr(&lib, &["info"]).stdout;
    for n in 1..=OTHERS {
        let id = format!("x/rival{n}");
        assert!(stamp.contains(&id) && info.contains(&id), "{id}");
    }

    for n in 1..=OTHERS {
        std::fs::remove_dir_all(top.join(format!("rival{n}"))).unwrap();
    }
    for (a, b) in there.iter().zip(answers(&app)) {
        assert_eq!(*a, b, "{} differs with the others gone", a.0);
    }
    let r = tyr(&lib, &["check", "--strict"]);
    assert_eq!(r.code, 1);
    assert!(r.stdout.contains("external-unavailable"), "{}", r.stdout);
}

/// <tyr-item id="6d3f7410-edb3-4fb4-8746-d5dbc3677381" type="integrationtest">
/// A customer that lists another one itself takes it in: its link puts the requirement in
/// scope of the run and asks for the link the rule wants, so that `coverage --strict` and `events
/// --strict` fail; the stamp names it, a run judged at a version warns that this one's
/// version then is not known, and while it is not available, `check --strict`,
/// `coverage` and that run say so. The others stay unnamed.
/// <tyr-link type="verifies" target="d48497a5-428e-4091-8d19-c9c9f3660b80"></tyr-link>
/// <tyr-link type="verifies" target="ad2b3f7a-ad86-4006-8217-d183e52a3335"></tyr-link>
/// </tyr-item>
#[test]
fn a_customer_listed_here_counts() {
    let Some((_d, top)) = family("  - {id: x/rival7, path: ../rival7}\n") else {
        return;
    };
    let app = top.join("app");
    let named = |text: &str| {
        let text = text.replace("rival7", "");
        assert!(!text.contains("rival"), "{text}");
    };
    let r = tyr(&app, &["coverage", "--strict", "--stamp"]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(r.stdout.contains("missing: R-2") && r.stdout.contains("external x/rival7"));
    named(&r.stdout);
    let r = tyr(&app, &["events", "run.log", "--strict"]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(r.stdout.contains("no link  R-2"), "{}", r.stdout);
    let at = ["events", "run.log", "--strict", "--head", "HEAD"];
    let r = tyr(&app, &at);
    let warned = |text: &str| text.matches("external-version-unnamed").count();
    assert_eq!((r.code, warned(&r.stdout)), (1, 1), "{}", r.stdout);
    assert!(
        r.stdout
            .contains("project 'x/rival7' is judged as it is now")
    );
    named(&r.stdout);

    std::fs::remove_dir_all(top.join("rival7")).unwrap();
    let r = tyr(&app, &["check", "--strict"]);
    assert_eq!(r.code, 1);
    assert!(
        r.stdout.contains("project 'x/rival7' is not available"),
        "{}",
        r.stdout
    );
    named(&r.stdout);
    let r = tyr(&app, &at);
    assert_eq!((r.code, warned(&r.stdout)), (1, 1), "{}", r.stdout);
    named(&r.stdout);
}

/// <tyr-item id="f3c4b7bb-8c4e-4ef8-aba8-27a8ce447246" type="integrationtest">
/// A project that only the product lists, but whose items the run is judged by, is no
/// stranger: the product's test verifies a requirement of its supplier, which passes by it.
/// The report names the supplier in its manifest, and a run judged at a version warns that
/// the supplier's version then is not known; a report without events rests on nothing of
/// it and does not name it.
/// <tyr-link type="verifies" target="d48497a5-428e-4091-8d19-c9c9f3660b80"></tyr-link>
/// <tyr-link type="verifies" target="ad2b3f7a-ad86-4006-8217-d183e52a3335"></tyr-link>
/// <tyr-link type="verifies" target="14f064d0-edc7-499f-8e5d-2731fce958be"></tyr-link>
/// </tyr-item>
#[test]
fn a_project_the_run_is_judged_by_is_named() {
    let d = tempfile::tempdir().unwrap();
    let top = common::real_path(d.path());
    let key = "fields: [{name: key, type: string, unique: true}]";
    let files = "vcs: git\nfiles:\n  - {name: markdown, tags: hidden}\n";
    let (sup, lib, app) = (top.join("sup"), top.join("lib"), top.join("app"));
    let model = format!("id: x/sup\n{files}items:\n  - {{name: spec, {key}}}\n");
    write_file(&sup, "tyr-model.yaml", &model);
    let item = |c: char, ty: &str, key: &str, link: &str| {
        let id = used_id(c, 1);
        format!("<tyr-item id=\"{id}\" type=\"{ty}\" key=\"{key}\">\nWash.\n{link}</tyr-item>\n")
    };
    write_file(&sup, "s.md", &item('d', "spec", "S-1", ""));
    let model = format!(
        concat!(
            "id: x/lib\n{}externals:\n  - {{id: x/sup, path: ../sup}}\nitems:\n",
            "  - {{name: test, {}}}\nlinks:\n  - {{name: verifies, from: test, to: 'x/sup:spec'}}\n",
        ),
        files, key
    );
    write_file(&lib, "tyr-model.yaml", &model);
    let to = used_id('d', 1);
    let link = format!("<tyr-link type=\"verifies\" target=\"{to}\" project=\"x/sup\"/>\n");
    write_file(&lib, "t.md", &item('b', "test", "T-1", &link));
    let model = format!(
        concat!(
            "id: x/app\n{}externals:\n  - {{id: x/lib, path: ../lib}}\n",
            "items:\n  - {{name: need, {}}}\n",
            "event_sources:\n  - name: rig\n    default_event: result\n",
            "events:\n  - name: result\n    targets: ['x/lib:test']\n",
            "    fields: [{{name: status, type: {{type: enum, values: [passed, failed]}}}}]\n",
            "    outcome: {{field: status, pass: [passed], fail: [failed], through: ['x/lib:verifies']}}\n",
        ),
        files, key
    );
    write_file(&app, "tyr-model.yaml", &model);
    write_file(&app, "n.md", &item('c', "need", "N-1", ""));
    let event = format!(
        "<tyr-event target=\"{}\" status=\"passed\"/>",
        used_id('b', 1)
    );
    write_file(
        &app,
        "run.log",
        &format!("<tyr-event-source type=\"rig\"/>\n{event}\n"),
    );
    for dir in [&sup, &lib, &app] {
        if !git(dir, &["init", "-q"]) {
            eprintln!("git is not installed: skipped");
            return;
        }
        assert!(git(dir, &["add", "-A"]) && git(dir, &["commit", "-qm", "one"]));
    }
    let r = tyr(&app, &["events", "run.log", "--strict"]);
    assert_eq!(r.code, 0, "{}", r.stdout);
    assert!(r.stdout.contains("pass  S-1"), "{}", r.stdout);
    let r = tyr(&app, &["report", "--events", "run.log"]);
    assert!(
        r.stdout.contains("| external `x/sup` | model"),
        "{}",
        r.stdout
    );
    let r = tyr(&app, &["report"]);
    assert!(!r.stdout.contains("x/sup"), "{}", r.stdout);
    let r = tyr(&app, &["events", "run.log", "--strict", "--head", "HEAD"]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    let warned = r.stdout.contains("project 'x/sup' is judged as it is now");
    assert!(warned, "{}", r.stdout);
}

/// <tyr-item id="04b60d97-bd48-4688-92b1-bb570405ad52" type="integrationtest">
/// Of a supplier that only the product lists: a file of its items that also holds a run's
/// events is no mere result, so that a requirement changed there since the run makes
/// it one on another commit and fails `events --strict`; and a `diff` by a query is
/// complete though the product's first link into the supplier was written between the versions.
/// <tyr-link type="verifies" target="d48497a5-428e-4091-8d19-c9c9f3660b80"></tyr-link>
/// <tyr-link type="verifies" target="ad2b3f7a-ad86-4006-8217-d183e52a3335"></tyr-link>
/// </tyr-item>
#[test]
fn a_supplier_of_the_product_is_looked_at() {
    let d = tempfile::tempdir().unwrap();
    let top = common::real_path(d.path());
    let key = "fields: [{name: key, type: string, unique: true}]";
    let files = "vcs: git\nfiles:\n  - {name: markdown, tags: hidden}\n";
    let model = format!("id: x/sup\n{files}items:\n  - {{name: spec, {key}}}\n");
    write_file(&top, "sup/tyr-model.yaml", &model);
    let model = format!(
        "id: x/lib\n{files}externals:\n  - {{id: x/sup, path: ../sup}}\nitems:\n  \
         - {{name: test, {key}}}\nlinks:\n  - {{name: verifies, from: test, to: 'x/sup:spec'}}\n"
    );
    write_file(&top, "lib/tyr-model.yaml", &model);
    let model = format!(
        concat!(
            "id: x/app\n{}externals:\n  - {{id: x/lib, path: ../lib}}\n",
            "items:\n  - {{name: need, {}}}\nevent_sources:\n  - name: rig\n",
            "    default_event: result\n    fields: [{{name: commit, type: string, role: commit}}]\n",
            "events:\n  - name: result\n    targets: ['x/lib:test']\n",
            "    fields: [{{name: status, type: {{type: enum, values: [passed, failed]}}}}]\n",
            "    outcome: {{field: status, pass: [passed], fail: [failed], through: ['x/lib:verifies']}}\n",
        ),
        files, key
    );
    write_file(&top, "app/tyr-model.yaml", &model);
    let item = |c: char, ty: &str, key: &str, text: &str| {
        let id = used_id(c, 1);
        format!("<tyr-item id=\"{id}\" type=\"{ty}\" key=\"{key}\">\n{text}\n</tyr-item>\n")
    };
    write_file(&top, "app/n.md", &item('c', "need", "N-1", "Wash."));
    write_file(&top, "sup/s.md", &item('d', "spec", "S-1", "Wash."));
    write_file(&top, "lib/t.md", &item('b', "test", "T-1", "Try."));
    if !git(&top, &["init", "-q"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let commit = |tag: &str| {
        assert!(git(&top, &["add", "-A"]) && git(&top, &["commit", "-qm", tag]));
        assert!(git(&top, &["tag", tag]));
    };
    commit("v1");
    let to = used_id('d', 1);
    let link = format!("Try.\n<tyr-link type=\"verifies\" target=\"{to}\" project=\"x/sup\"/>");
    write_file(&top, "lib/t.md", &item('b', "test", "T-1", &link));
    commit("v2");
    let app = top.join("app");
    let q = "related(\"T-1\") || type == \"test\"";
    let r = tyr(&app, &["diff", "--base", "v1", "--head", "v2", "-q", q]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout.contains("T-1") && !r.stdout.contains("ncomplete"),
        "{}",
        r.stdout
    );

    let run = format!(
        "\n<tyr-event-source type=\"rig\" commit=\"{}\"/>\n<tyr-event target=\"{}\" status=\"passed\"/>\n",
        git_out(&top, &["rev-parse", "HEAD"]).trim(),
        used_id('b', 1)
    );
    write_file(
        &top,
        "sup/s.md",
        &(item('d', "spec", "S-1", "Wash twice.") + &run),
    );
    commit("v3");
    let r = tyr(&app, &["events", "../sup/s.md", "--strict"]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(r.stdout.contains("events-other-commit"), "{}", r.stdout);
}
