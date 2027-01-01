//! `tyr review`: links marked, the reviewed version and what changed since.

use super::*;

/// <tyr-item id="500f3421-1ce4-42d6-b19e-11ea688837e2" type="integrationtest">
/// A changed item in an external project makes the reviewed link to it suspect here:
/// `check` names the `tyr review` command, `review --list` lists the link, the command
/// clears it; the external project's own check sees nothing (it cannot see its users).
/// <tyr-link type="verifies" target="c33ef0d1-5b0a-4dcb-8172-ee42547cc84e"></tyr-link>
/// </tyr-item>
#[test]
fn suspect_link_into_another_project() {
    let d = example();
    let p = d.path();
    let customer = d.top().join("brake-customer-reqs");
    let file = customer.join("requirements/customer.md");
    let text = std::fs::read_to_string(&file).unwrap();
    let changed = text.replace("no later than 150 ms", "no later than 120 ms");
    assert_ne!(text, changed);
    std::fs::write(&file, changed).unwrap();

    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains(concat!(
            "warning[suspect-link]: SYS-BRK-1: 'satisfies' link to CUS-BRK-2 is suspect: ",
            "CUS-BRK-2 reads otherwise in project 'tyr/brake-customer-reqs' as found here than ",
            "when the link was reviewed. Is that copy up to date (`tyr projects`)? Then see what ",
            "changed (`tyr review --list --to tyr/brake-customer-reqs:CUS-BRK-2`); if the link ",
            "still holds, confirm it ",
            "(`tyr review SYS-BRK-1 --to tyr/brake-customer-reqs:CUS-BRK-2`)"
        )),
        "{}",
        r.stdout
    );
    assert!(tyr(&customer, &["check"]).stdout.contains("0 warnings"));
    let r = tyr(p, &["review", "--list"]);
    assert!(
        r.stdout.contains("CUS-BRK-2 e2e3234d customer_req  Short reaction time  [tyr/brake-customer-reqs] (suspect)")
            && r.stdout.contains("1 link to review (1 suspect)"),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["review", "SYS-BRK-1", "--to", "CUS-BRK-2"]);
    assert!(
        r.stdout.contains("(was suspect)"),
        "{}{}",
        r.stdout,
        r.stderr
    );
    let r = tyr(p, &["check"]);
    assert!(r.stdout.contains("0 errors, 0 warnings"), "{}", r.stdout);
}

/// <tyr-item id="2a96f76f-4172-40da-9b81-825ca896f443" type="integrationtest">
/// `review --list --strict` is a gate: it exits 0 when no link waits for review and 1,
/// the list printed all the same, when one does, also without `--list`; while marking
/// links reviewed (ITEM without `--list`) `--strict` is refused and nothing is written.
/// <tyr-link type="verifies" target="2a01040d-e22d-40b0-8840-cda5175e8f33"></tyr-link>
/// </tyr-item>
#[test]
fn review_list_strict_is_a_gate() {
    let d = example();
    let p = d.path();
    let r = tyr(p, &["review", "--list", "--strict"]);
    assert_eq!(
        (r.code, r.stdout.as_str()),
        (0, "nothing to review\n"),
        "{}",
        r.stderr
    );

    let file = d.top().join("brake-customer-reqs/requirements/customer.md");
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(
        &file,
        text.replace("no later than 150 ms", "no later than 120 ms"),
    )
    .unwrap();
    let r = tyr(p, &["review", "--list", "--strict"]);
    assert_eq!(r.code, 1, "{}", r.stderr);
    assert!(
        r.stdout.contains("1 link to review (1 suspect)"),
        "{}",
        r.stdout
    );
    let j = tyr(p, &["review", "--strict", "--format", "json"]);
    assert_eq!(j.code, 1);
    assert_eq!(j.json()["links"][0]["state"], "suspect");

    let r = tyr(p, &["review", "SYS-BRK-1", "--strict"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("add --list"), "{}", r.stderr);
    assert_eq!(tyr(p, &["review", "--list", "--strict"]).code, 1);
    tyr(p, &["review", "SYS-BRK-1"]);
    assert_eq!(tyr(p, &["review", "--list", "--strict"]).code, 0);
}

/// <tyr-item id="f76cde9d-3c0d-430d-8906-2ec5b1c52707" type="integrationtest">
/// In a model that reviews no link type, nothing can wait for review: `review --list`
/// (and bare `review`) lists nothing, saying why and how to turn review on (`note` in
/// JSON), and `--strict` passes; marking links reviewed, and `--link`, are refused.
/// <tyr-link type="verifies" target="2a01040d-e22d-40b0-8840-cda5175e8f33"></tyr-link>
/// </tyr-item>
#[test]
fn review_list_without_reviewed_types() {
    let d = example_without_review();
    let p = d.path();
    let note = "no link type is reviewed: add `review: true` to a link type in tyr-model.yaml";
    for args in [
        &["review", "--list", "--strict"][..],
        &["review", "--strict"],
        &["review", "--list", "SW-BRK-1"],
    ] {
        let r = tyr(p, args);
        assert_eq!(
            (r.code, r.stdout.as_str(), r.stderr.as_str()),
            (0, format!("nothing to review ({note})\n").as_str(), ""),
            "{args:?}"
        );
    }
    let j = tyr(p, &["review", "--list", "--format", "json"]);
    assert_eq!(j.code, 0, "{}", j.stderr);
    let j = j.json();
    assert_eq!(j["note"], note, "{j}");
    assert_eq!(j["links"], serde_json::json!([]), "{j}");
    assert_eq!(j["reviewed"], false, "{j}");

    for args in [
        &["review", "SW-BRK-1"][..],
        &["review", "--list", "--link", "refines", "--strict"],
    ] {
        let r = tyr(p, args);
        assert_eq!(r.code, 2, "{args:?}: {}", r.stdout);
        assert!(r.stderr.contains(note), "{}", r.stderr);
    }
}

/// <tyr-item id="e64c66a1-6660-4e39-b264-c8d330de32fb" type="integrationtest">
/// A link the model does not allow, or one to an obsolete item, is not to be reviewed:
/// `check` reports it without asking for a review, `review` leaves it unchanged and lists
/// it under `not reviewed:` with the reason and the `tyr unlink` command (`skipped` in
/// JSON), and `show` does not mark it.
/// <tyr-link type="verifies" target="c33ef0d1-5b0a-4dcb-8172-ee42547cc84e"></tyr-link>
/// <tyr-link type="verifies" target="2a01040d-e22d-40b0-8840-cda5175e8f33"></tyr-link>
/// </tyr-item>
#[test]
fn review_skips_links_to_fix() {
    let d = market_project();
    let p = d.path();
    for (key, link) in [("T-1", "verifies=R-1"), ("T-2", "verifies=R-2")] {
        let k = format!("key={key}");
        let args = [
            "create", "test", "tests.md", "--title", key, "--text", "Text.", "-f", &k, "--link",
            link,
        ];
        assert_eq!(tyr(p, &args).code, 0);
    }
    // T-2 also `verifies` T-1: a test to a test is not allowed. Written by hand.
    let t1 = tyr(p, &["show", "T-1", "--format", "json"]).json()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let file = p.join("tests.md");
    let text = std::fs::read_to_string(&file).unwrap();
    let at = text.rfind("</tyr-item>").unwrap();
    let text = format!(
        "{}<tyr-link type=\"verifies\" target=\"{t1}\"/>\n{}",
        &text[..at],
        &text[at..]
    );
    std::fs::write(&file, &text).unwrap();
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains("error[link-not-allowed]: T-2"),
        "{}",
        r.stdout
    );
    assert!(!r.stdout.contains("unreviewed-link"), "{}", r.stdout);

    let r = tyr(p, &["review", "T-2"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.starts_with("not reviewed: T-2 "), "{}", r.stdout);
    assert!(
        r.stdout.contains(
            ": the model does not allow it (point it at the item meant (`tyr link T-2 verifies NEW \
             --instead-of T-1`), or remove the link, which ends this trace (`tyr unlink T-2 verifies \
             T-1`))"
        ),
        "{}",
        r.stdout
    );
    assert!(
        r.stdout.ends_with("\nnothing to review; 1 not reviewed\n"),
        "{}",
        r.stdout
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    let j = tyr(p, &["review", "--list", "--format", "json"]).json();
    assert_eq!(j["links"], json!([]), "{j}");
    assert_eq!(j["skipped"][0]["target"]["key"], "T-1", "{j}");
    assert_eq!(
        j["skipped"][0]["reason"], "the model does not allow it",
        "{j}"
    );
    let s = tyr(p, &["show", "T-2"]).stdout;
    assert!(!s.contains("(unreviewed)"), "{s}");

    // An obsolete target whose text changed: the link is retargeted, not reviewed.
    let r1 = p.join("reqs.md");
    let text = std::fs::read_to_string(&r1)
        .unwrap()
        .replacen("Text.", "Changed.", 1);
    std::fs::write(&r1, text).unwrap();
    assert!(tyr(p, &["review", "--list"]).stdout.contains("(suspect)"));
    assert_eq!(tyr(p, &["obsolete", "R-1"]).code, 0);
    let r = tyr(p, &["review", "T-1"]);
    assert!(
        r.stdout.contains("verifies → R-1 ") && r.stdout.contains(": its target is obsolete"),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains("warning[link-to-obsolete]: T-1"),
        "{}",
        r.stdout
    );
    assert!(!r.stdout.contains("suspect-link"), "{}", r.stdout);
}

/// <tyr-item id="b0b60c0a-f0ee-4c63-95cc-7570af8b945e" type="integrationtest">
/// Reviewed links are opt-in: without `review: true` a `reviewed` attribute is ignored and
/// nothing is reported; with it, a link without a fingerprint is `unreviewed-link`, one
/// whose fingerprint does not match `suspect-link`, a value that is no fingerprint a
/// malformed tag, links of other types and from obsolete items are left alone, `tyr
/// model` shows the settings, and `check --fix` writes no fingerprint.
/// <tyr-link type="verifies" target="c33ef0d1-5b0a-4dcb-8172-ee42547cc84e"></tyr-link>
/// <tyr-link type="verifies" target="3de47a3b-7f23-4153-80e3-4705e60047dc"></tyr-link>
/// </tyr-item>
#[test]
fn review_checks() {
    let d = example_without_review();
    let p = d.path();
    let sw = "requirements/software/brake-sw.md";
    let doc = read(p, sw);
    let codes = |code: &str| -> Vec<String> {
        let r = tyr(p, &["check"]);
        r.stdout
            .lines()
            .filter(|l| l.contains(&format!("[{code}]")))
            .map(String::from)
            .collect()
    };
    // Without review: true, a fingerprint is data and nothing is checked.
    let stale = doc.replacen(
        "<tyr-link type=\"refines\" target=",
        "<tyr-link type=\"refines\" reviewed=\"sha256:0000000000000000\" target=",
        1,
    );
    std::fs::write(path(p, sw), &stale).unwrap();
    let r = tyr(p, &["check", "--strict"]);
    assert_eq!(r.code, 0, "{}", r.stdout);

    // Opt in for refines; status is not part of fingerprints.
    let model = read(p, "tyr-model.yaml");
    let reviewed = model
        .replace(
            "    require_outgoing: true      # every",
            "    review: true\n    require_outgoing: true      # every",
        )
        .replace(
            "{name: status, type: status}",
            "{name: status, type: status, suspect: false}",
        );
    assert_ne!(reviewed, model);
    std::fs::write(path(p, "tyr-model.yaml"), &reviewed).unwrap();
    let m = tyr(p, &["model"]).stdout;
    assert!(
        m.contains("refines: sw_req → sys_req (target upstream, outgoing required, reviewed)"),
        "{m}"
    );
    assert!(
        m.contains(
            "status: enum [draft, review, approved] (not in review fingerprints, done approved)"
        ),
        "{m}"
    );
    let j = tyr(p, &["model", "--format", "json"]).json();
    assert_eq!(j["links"][1]["review"], true, "{j}");

    let suspect = codes("suspect-link");
    assert_eq!(suspect.len(), 1, "{suspect:?}");
    assert!(
        suspect[0].contains(&format!("{sw}:30:1: warning[suspect-link]: SW-BRK-1: 'refines' link to SYS-BRK-1 is suspect: SYS-BRK-1 changed since the link was reviewed. See what changed (`tyr review --list --to SYS-BRK-1`); if the link still holds, confirm it (`tyr review SW-BRK-1 --to SYS-BRK-1`)")),
        "{suspect:?}"
    );
    let unreviewed = codes("unreviewed-link");
    assert_eq!(unreviewed.len(), 1, "{unreviewed:?}");
    assert!(
        unreviewed[0]
            .contains("'refines' link to SYS-BRK-2 has not been reviewed: read both items, then confirm it (`tyr review SW-BRK-2 --to SYS-BRK-2`)"),
        "{unreviewed:?}"
    );
    // relates is not reviewed; verifies neither.
    assert!(!tyr(p, &["check"]).stdout.contains("'relates' link"));

    // A value that is no fingerprint.
    std::fs::write(
        path(p, sw),
        stale.replace("sha256:0000000000000000", "sha1:abc"),
    )
    .unwrap();
    let bad = codes("malformed-tag");
    assert!(
        bad.len() == 1 && bad[0].contains("reviewed=\"sha1:abc\" is not a fingerprint"),
        "{bad:?}"
    );

    // --fix writes no fingerprint.
    std::fs::write(path(p, sw), &stale).unwrap();
    tyr(p, &["check", "--fix"]);
    assert_eq!(read(p, sw), stale);
    assert_eq!(codes("unreviewed-link").len(), 1);

    // From an obsolete item: nothing.
    assert_eq!(tyr(p, &["obsolete", "SW-BRK-2"]).code, 0);
    assert!(codes("unreviewed-link").is_empty());
}

/// <tyr-item id="533d24db-0c34-4f16-beab-6847ee095259" type="integrationtest">
/// `show` and `trace` mark suspect and unreviewed links, in text and JSON. `tyr review`
/// lists them (bare, with a hint, or with `--list`) and changes nothing; with ITEM|PATH it writes the targets' fingerprints on the links
/// that need it, narrowed by `--link` and `--to`, after which `check` is clean and a
/// second run has nothing to review; it gives JSON, refuses a type that is not reviewed
/// and an item of another project, and explains how to opt in when no link type is
/// reviewed.
/// <tyr-link type="verifies" target="2a01040d-e22d-40b0-8840-cda5175e8f33"></tyr-link>
/// <tyr-link type="verifies" target="793fbe5e-46d2-452f-97af-031b20f455b0"></tyr-link>
/// </tyr-item>
#[test]
fn review_command() {
    let d = example();
    let p = d.path();
    let sys = "requirements/system/brake.md";
    let sw = "requirements/software/brake-sw.md";
    let ok = |args: &[&str]| -> String {
        let r = tyr(p, args);
        assert_eq!(r.code, 0, "{args:?}: {}{}", r.stdout, r.stderr);
        r.stdout
    };
    // The example is reviewed: nothing to do.
    assert_eq!(ok(&["review", "--list"]), "nothing to review\n");

    // SYS-BRK-1 changes: the links to it turn suspect; a status change does not count.
    let text = read(p, sys).replace(
        "apply the brakes when the driver presses",
        "apply the brakes within 100 ms when the driver presses",
    );
    std::fs::write(path(p, sys), text).unwrap();
    ok(&["set", "SYS-BRK-2", "status=approved"]);
    // And SW-BRK-2's refines link loses its fingerprint.
    let doc = read(p, sw);
    let i = doc.find("target=\"90d90628").unwrap();
    let a = i + doc[i..].find(" reviewed=").unwrap();
    let b = a + doc[a..].find("\"/>").unwrap() + 1;
    let doc = format!("{}{}", &doc[..a], &doc[b..]);
    std::fs::write(path(p, sw), &doc).unwrap();
    let before = (read(p, sw), read(p, "tests/test_latency.cpp"));

    // show and trace mark them, in text and JSON.
    let s = ok(&["show", "SYS-BRK-1", "--plain"]);
    assert!(
        s.contains("refines ← SW-BRK-1 8b8e724f sw_req  Pedal to actuator latency (suspect)  "),
        "{s}"
    );
    let s = ok(&["trace", "SW-BRK-2", "--up"]);
    assert!(s.contains("Brake light (unreviewed)"), "{s}");
    let j = tyr(p, &["show", "SW-BRK-1", "--format", "json"]).json();
    assert_eq!(j["links_out"][0]["review"], "suspect", "{j}");
    let j = tyr(p, &["trace", "SW-BRK-1", "--up", "--format", "json"]).json();
    let refines = j["upstream"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["link"] == "refines")
        .unwrap();
    assert_eq!(refines["review"], "suspect", "{j}");

    let r = tyr(p, &["review"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert_eq!(
        r.stdout,
        "SW-BRK-1 8b8e724f sw_req  Pedal to actuator latency\n  \
         refines → SYS-BRK-1 7712bd70 sys_req  Brake on pedal press (suspect)\n\
         SW-BRK-2 53f01fb8 sw_req  Brake light output\n  \
         refines → SYS-BRK-2 90d90628 sys_req  Brake light (unreviewed)\n\
         1cb97a70 test  Measures the time from a simulated pedal press to the actuator command and checks that it stays below 10 ms.\n  \
         verifies → SYS-BRK-1 7712bd70 sys_req  Brake on pedal press (suspect)\n\
         3 links to review (2 suspect, 1 unreviewed)\n"
    );
    assert!(
        r.stderr.contains(
            "hint: after reading both items, `tyr review ITEM --to TARGET` confirms one link, \
             `tyr review ITEM` all of ITEM's"
        ),
        "{}",
        r.stderr
    );
    assert_eq!(ok(&["review", "--list"]), r.stdout);
    assert!(!tyr(p, &["review", "--list"]).stderr.contains("hint"));
    // Without version control, no reviewed version and no diff to see.
    assert!(!r.stdout.contains("reviewed against") && !r.stderr.contains("tyr diff"));
    let j = tyr(p, &["review", "--list", "--format", "json"]).json();
    assert!(j["links"][0].get("reviewed_version").is_none(), "{j}");
    assert_eq!(j["reviewed"], false);
    assert_eq!(j["links"][0]["item"]["key"], "SW-BRK-1");
    assert_eq!(j["links"][0]["type"], "refines");
    assert_eq!(j["links"][0]["target"]["key"], "SYS-BRK-1");
    assert_eq!(j["links"][0]["state"], "suspect");
    assert_eq!(j["links"][1]["state"], "unreviewed");
    assert_eq!(before, (read(p, sw), read(p, "tests/test_latency.cpp")));

    // Narrowed: by type, by target, by path.
    let listed = |args: &[&str]| -> usize {
        let mut a = vec!["review", "--list", "--format", "json"];
        a.extend_from_slice(args);
        tyr(p, &a).json()["links"].as_array().unwrap().len()
    };
    assert_eq!(listed(&["--link", "verifies"]), 1);
    assert_eq!(listed(&["--to", "SYS-BRK-1"]), 2);
    assert_eq!(listed(&["tests"]), 1);
    assert_eq!(listed(&["SW-BRK-2"]), 1);

    // Refusals.
    for (args, msg) in [
        (
            &["review", "--link", "relates", "."][..],
            "'relates' links are not reviewed; the reviewed link types are satisfies, refines, verifies",
        ),
        (&["review", "CUS-BRK-1"][..], "CUS-BRK-1"),
        (
            &["review", "./nowhere.md"][..],
            "no file or directory './nowhere.md'",
        ),
    ] {
        let r = tyr(p, args);
        assert_ne!(r.code, 0, "{args:?}");
        assert!(r.stderr.contains(msg), "{args:?}: {}", r.stderr);
    }
    assert_eq!(before, (read(p, sw), read(p, "tests/test_latency.cpp")));

    // Mark SW-BRK-1's link to SYS-BRK-1 reviewed: one link, one attribute changed.
    let r = ok(&["review", "SW-BRK-1", "--to", "SYS-BRK-1"]);
    assert_eq!(
        r,
        "reviewed: SW-BRK-1 8b8e724f sw_req  Pedal to actuator latency\n  \
         refines → SYS-BRK-1 7712bd70 sys_req  Brake on pedal press (was suspect)\n\
         reviewed 1 link\n"
    );
    let after = read(p, sw);
    assert_eq!(after.lines().count(), before.0.lines().count());
    let changed: Vec<_> = after
        .lines()
        .zip(before.0.lines())
        .filter(|(a, b)| a != b)
        .collect();
    assert_eq!(changed.len(), 1, "{changed:?}");
    assert_eq!(ok(&["review", "SW-BRK-1"]), "nothing to review\n");

    // The rest, by path, as JSON; then check is clean.
    let j = tyr(p, &["review", ".", "--format", "json"]).json();
    assert_eq!(j["reviewed"], true);
    assert_eq!(j["links"].as_array().unwrap().len(), 2, "{j}");
    // Each link says where it stands now and where it stood before.
    assert_eq!(j["links"][0]["state"], "reviewed", "{j}");
    assert_eq!(j["links"][0]["was"], "unreviewed", "{j}");
    // --fix rewrites the overview's query, which an earlier edit left stale: --strict
    // fails on that warning too.
    let r = tyr(p, &["check", "--strict", "--fix"]);
    assert_eq!(r.code, 0, "{}", r.stdout);
    assert_eq!(ok(&["review", "."]), "nothing to review\n");

    // Opt-out: no reviewed link type.
    let d = example_without_review();
    let r = tyr(d.path(), &["review", "."]);
    assert_eq!(r.code, 2, "{}", r.stderr);
    assert!(
        r.stderr.contains(
            "no link type is reviewed: add `review: true` to a link type in tyr-model.yaml"
        ),
        "{}",
        r.stderr
    );
}

/// <tyr-item id="581e0be3-3e31-402f-90bb-66da457b50c8" type="integrationtest">
/// With version control, `tyr review --list` names the commit each suspect link was
/// reviewed against, found in the target's history (`reviewed against`, `reviewed_version` in
/// JSON), with a hint per target giving the `tyr diff --base` that shows what changed
/// since; a link reviewed while its target was uncommitted, then changed again, has
/// neither, while the others keep theirs.
/// <tyr-link type="verifies" target="2a01040d-e22d-40b0-8840-cda5175e8f33"></tyr-link>
/// </tyr-item>
#[test]
fn review_reviewed_version() {
    let d = example();
    let p = d.path();
    if !git(p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let sys = "requirements/system/brake.md";
    let edit = |from: &str, to: &str| {
        let text = read(p, sys);
        assert!(text.contains(from), "no '{from}'");
        std::fs::write(path(p, sys), text.replacen(from, to, 1)).unwrap();
    };
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    assert!(git(p, &["init", "-q"]));
    assert!(git(p, &["add", "-A"]));
    assert!(git(p, &["commit", "-q", "-m", "First"]));
    let first = tyr(p, &["log", "--format", "json"]).json()["commits"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let short = &first[..8];
    // SYS-BRK-1 changes in a second commit: its links were reviewed in the first.
    edit("when the driver presses", "once the driver presses");
    assert!(git(p, &["commit", "-q", "-am", "Second"]));

    let r = tyr(p, &["review", "--list"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout.contains(&format!(
            "refines → SYS-BRK-1 7712bd70 sys_req  Brake on pedal press (suspect: text) reviewed against {short}\n"
        )),
        "{}",
        r.stdout
    );
    let hint = format!(
        "hint: what changed in SYS-BRK-1 since {short}, the version reviewed: `tyr diff SYS-BRK-1 --base {short}`"
    );
    assert_eq!(r.stderr.matches(&hint).count(), 1, "{}", r.stderr);
    let j = tyr(p, &["review", "--list", "--format", "json"]).json();
    assert_eq!(j["links"][0]["reviewed_version"]["id"], first, "{j}");
    assert_eq!(j["links"][0]["reviewed_version"]["summary"], "First", "{j}");
    // The diff the hint names works.
    let r = tyr(p, &["diff", "SYS-BRK-1", "--base", short]);
    assert!(
        r.stdout.contains("once the driver"),
        "{}{}",
        r.stdout,
        r.stderr
    );

    // Reviewed while uncommitted, then changed again: that version is in no commit.
    edit("once the driver presses", "as soon as the driver presses");
    let r = tyr(p, &["review", "SW-BRK-1", "--to", "SYS-BRK-1"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    edit(
        "as soon as the driver presses",
        "whenever the driver presses",
    );
    let j = tyr(p, &["review", "--list", "--format", "json"]).json();
    let links = j["links"].as_array().unwrap();
    assert_eq!(links.len(), 2, "{j}");
    assert_eq!(links[0]["item"]["key"], "SW-BRK-1");
    assert!(links[0].get("reviewed_version").is_none(), "{j}");
    assert_eq!(links[1]["reviewed_version"]["id"], first, "{j}");
    let r = tyr(p, &["review", "--list"]);
    assert!(
        r.stdout.contains("Brake on pedal press (suspect)\n"),
        "{}",
        r.stdout
    );
    assert_eq!(r.stderr.matches(&hint).count(), 1, "{}", r.stderr);
}

/// <tyr-item id="def917bc-1e9d-4415-972e-fdfecd30b7ff" type="integrationtest">
/// After a chapter of the target's document moved, `review --list` still names the commit
/// that last changed the target before the review as the version reviewed, not the move,
/// and `tyr log` and `tyr diff` of the target name its own commits; a target moved to
/// another file, not committed yet, too.
/// <tyr-link type="verifies" target="6ba9c033-cbe8-4c91-93de-a2dcff3ed4af"></tyr-link>
/// <tyr-link type="verifies" target="913dddf3-1468-464f-b49e-7a8fe91f86e2"></tyr-link>
/// <tyr-link type="verifies" target="21aa8bf9-9dff-470c-9cf1-7958608f14f0"></tyr-link>
/// </tyr-item>
#[test]
fn a_moved_chapter_is_no_reviewed_version() {
    let d = tempfile::tempdir().unwrap();
    let p = &common::real_path(d.path());
    if !git(p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let id = |n: usize| format!("{n:08x}-1111-4111-8111-111111111111");
    let item = |n: usize, text: &str, link: &str| {
        format!(
            "<tyr-item id=\"{}\" type=\"req\" key=\"R-{n}\">\n\n### Item {n}\n\n{text}\n\n{link}</tyr-item>\n\n",
            id(n)
        )
    };
    let one = |text: &str| format!("## One\n\n{}", item(1, text, ""));
    let two = format!(
        "## Two\n\n{}{}",
        item(2, "Second.", ""),
        item(3, "Third.", "")
    );
    let write = |file: &str, text: String| std::fs::write(p.join(file), text).unwrap();
    let commit = |summary: &str| {
        assert!(git(p, &["add", "-A"]));
        assert!(git(p, &["commit", "-q", "-m", summary]));
    };
    write(
        "tyr-model.yaml",
        "vcs: git\nitems:\n  - name: req\n    fields:\n      - {name: key, type: string, unique: true}\nlinks:\n  - {name: refines, from: req, to: req, review: true}\n".into(),
    );
    assert!(git(p, &["init", "-q"]));
    write("t.md", one("Old.") + &two);
    let link = format!("<tyr-link type=\"refines\" target=\"{}\"/>\n", id(1));
    write("s.md", item(9, "Source.", &link));
    commit("Start");
    write("t.md", one("As reviewed.") + &two);
    commit("Edit");
    write("t.md", two.clone() + &one("As reviewed."));
    assert_eq!(tyr(p, &["review", "R-9"]).code, 0);
    commit("Move the chapter and review");
    let summaries = |args: &[&str]| -> Vec<String> {
        let mut args = args.to_vec();
        args.extend(["--format", "json"]);
        let j = tyr(p, &args).json();
        (j["commits"].as_array().unwrap().iter())
            .map(|c| c["summary"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(summaries(&["log", "R-1"]), ["Edit", "Start"]);
    let r = tyr(p, &["log", "R-1"]);
    assert!(
        r.stdout.contains("Edit") && !r.stdout.contains("Move the chapter"),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["diff", "R-1"]);
    assert!(
        r.stdout.contains("last changed in") && r.stdout.contains("Edit"),
        "{}",
        r.stdout
    );
    write("t.md", two.clone() + &one("Changed."));
    commit("Change");
    let reviewed = || {
        let j = tyr(p, &["review", "--list", "--format", "json"]).json();
        j["links"][0]["reviewed_version"]["summary"].clone()
    };
    assert_eq!(reviewed(), "Edit");
    // Moved to another file, in the working tree only.
    let r = tyr(p, &["move", "R-1", "--to", "u.md"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert_eq!(reviewed(), "Edit");
    let j = tyr(p, &["log", "R-1", "--format", "json"]).json();
    assert_eq!(j["uncommitted"], true, "{j}");
    commit("Move to u");
    assert_eq!(reviewed(), "Edit");
    assert_eq!(
        summaries(&["log", "R-1"]),
        ["Move to u", "Change", "Edit", "Start"]
    );
}

/// <tyr-item id="33c07080-7ac8-4aac-9504-9dbbd1e0810d" type="integrationtest">
/// `tyr review --list --no-reviewed-version` lists the suspect links without the version
/// each was reviewed against and without the diff hints, in text and JSON (`history`
/// still given), while the one-link form names the version; without version control the
/// flag changes nothing, and where links are marked it leaves out what was confirmed.
/// <tyr-link type="verifies" target="2a01040d-e22d-40b0-8840-cda5175e8f33"></tyr-link>
/// </tyr-item>
#[test]
fn review_list_without_versions() {
    let d = example();
    let p = d.path();
    let sys = "requirements/system/brake.md";
    let edit = |from: &str, to: &str| {
        let text = read(p, sys);
        assert!(text.contains(from), "no '{from}'");
        std::fs::write(path(p, sys), text.replacen(from, to, 1)).unwrap();
    };
    // Without version control: the same output with and without the flag.
    edit("when the driver presses", "once the driver presses");
    let plain = tyr(p, &["review", "--list"]);
    let bare = tyr(p, &["review", "--list", "--no-reviewed-version"]);
    assert_eq!((plain.code, &plain.stdout), (bare.code, &bare.stdout));
    edit("once the driver presses", "when the driver presses");
    if !git(p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    assert!(git(p, &["init", "-q"]));
    assert!(git(p, &["add", "-A"]));
    assert!(git(p, &["commit", "-q", "-m", "First"]));
    edit("when the driver presses", "once the driver presses");
    assert!(git(p, &["commit", "-q", "-am", "Second"]));

    let r = tyr(p, &["review", "--list", "--no-reviewed-version"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout.contains("Brake on pedal press (suspect)\n")
            && !r.stdout.contains("reviewed against"),
        "{}",
        r.stdout
    );
    assert!(!r.stderr.contains("tyr diff"), "{}", r.stderr);
    let j = tyr(
        p,
        &[
            "review",
            "--list",
            "--no-reviewed-version",
            "--format",
            "json",
        ],
    )
    .json();
    let links = j["links"].as_array().unwrap();
    assert_eq!(links.len(), 2, "{j}");
    for l in links {
        assert!(l.get("reviewed_version").is_none(), "{j}");
        assert_eq!(l["history"], true, "{j}");
    }
    let one = [
        "review",
        "--list",
        "SW-BRK-1",
        "--to",
        "SYS-BRK-1",
        "--link",
        "refines",
        "--format",
        "json",
    ];
    let j = tyr(p, &one).json();
    assert_eq!(j["links"][0]["reviewed_version"]["summary"], "First", "{j}");
    // Marked without a look at what was confirmed.
    let r = tyr(p, &["review", "SW-BRK-1", "--no-reviewed-version"]);
    assert_eq!((r.code, r.stderr.as_str()), (0, ""));
    assert!(r.stdout.contains("(was suspect)\n"), "{}", r.stdout);
}

/// <tyr-item id="7a2fa12c-f339-483c-87bf-cc5734adfd15" type="integrationtest">
/// `tyr review --list --format json` says of each link whether its target's history can
/// be read (`history`): true for a target in this project's repository, false for a
/// target of another project that is in no repository and sets no `vcs:`, and for every
/// target without version control.
/// <tyr-link type="verifies" target="2a01040d-e22d-40b0-8840-cda5175e8f33"></tyr-link>
/// </tyr-item>
#[test]
fn review_says_whether_the_target_has_history() {
    let d = example();
    let p = d.path();
    if !git(p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let cus = d.top().join("brake-customer-reqs/requirements/customer.md");
    let text = std::fs::read_to_string(&cus).unwrap();
    std::fs::write(&cus, text.replacen("150 ms", "120 ms", 1)).unwrap();
    let sys = "requirements/system/brake.md";
    let text = read(p, sys);
    std::fs::write(
        path(p, sys),
        text.replacen("when the driver", "once the driver", 1),
    )
    .unwrap();
    let histories = || {
        let j = tyr(p, &["review", "--list", "--format", "json"]).json();
        let mut h: Vec<(String, bool)> = j["links"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| {
                let key = l["target"]["key"].as_str().unwrap().to_string();
                (key, l["history"].as_bool().expect("history"))
            })
            .collect();
        h.sort();
        h.dedup();
        h
    };
    let none = |k: &str| (k.to_string(), false);
    assert_eq!(histories(), [none("CUS-BRK-2"), none("SYS-BRK-1")]);

    // Only this project is in a repository.
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    assert!(git(p, &["init", "-q"]));
    assert!(git(p, &["add", "-A"]));
    assert!(git(p, &["commit", "-q", "-m", "First"]));
    assert_eq!(
        histories(),
        [none("CUS-BRK-2"), ("SYS-BRK-1".to_string(), true)]
    );
}

/// <tyr-item id="2a9c6e81-5b3f-4d07-9e14-7c8b3f0a6d52" type="integrationtest">
/// `check` ends a list with suspect links with a hint naming the `tyr trace … --down`
/// command that lists the items further down from the item holding the link, in text and
/// as `hint` in JSON; without suspect links there is none.
/// <tyr-link type="verifies" target="c33ef0d1-5b0a-4dcb-8172-ee42547cc84e"></tyr-link>
/// </tyr-item>
#[test]
fn suspect_links_point_downstream() {
    let d = example();
    let p = d.path();
    let r = tyr(p, &["check"]);
    assert!(!r.stdout.contains("suspect"), "{}", r.stdout);
    let sys = read(p, "requirements/system/brake.md").replace(
        "when the driver presses the brake pedal",
        "as soon as the driver presses the brake pedal",
    );
    std::fs::write(p.join("requirements/system/brake.md"), sys).unwrap();
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains(
            "2 suspect links: items further down may need a look too \
             (`tyr trace KEY --down` for 1cb97a70, SW-BRK-1)"
        ),
        "{}",
        r.stdout
    );
    let j = tyr(p, &["check", "--format", "json"]).json();
    assert!(
        j["hint"]
            .as_str()
            .unwrap()
            .contains("for 1cb97a70, SW-BRK-1"),
        "{j}"
    );
}

/// <tyr-item id="9626e747-285e-4540-88b2-5f6b4f4e4f48" type="integrationtest">
/// A link of a reviewed type to an obsolete item, written by `link` or by `create`, gets no
/// fingerprint and is not said to be reviewed: `review` does not review one either.
/// <tyr-link type="verifies" target="793fbe5e-46d2-452f-97af-031b20f455b0"></tyr-link>
/// </tyr-item>
#[test]
fn no_fingerprint_on_a_link_to_an_obsolete_item() {
    let d = example();
    let p = d.path();
    let ok = |args: &[&str]| {
        let r = tyr(p, args);
        assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
        r.stdout
    };
    ok(&["obsolete", "SYS-BRK-2"]);
    let out = ok(&["link", "SW-BRK-1", "refines", "SYS-BRK-2"]);
    assert!(
        !out.contains("reviewed") && out.contains("warning[link-to-obsolete]"),
        "{out}"
    );
    let r = tyr(
        p,
        &[
            "create",
            "sw_req",
            "requirements/software/brake-sw.md",
            "-f",
            "key=SW-BRK-9",
            "-f",
            "asil=B",
            "--title",
            "Nine",
            "--text",
            "The software shall blink.",
            "-l",
            "refines=SYS-BRK-2",
        ],
    );
    assert_ne!(r.code, 2, "{}", r.stderr);
    let text = read(p, "requirements/software/brake-sw.md");
    let new = "<tyr-link type=\"refines\" target=\"90d90628-8b5a-426d-8caf-9f707e50f4ff\"/>";
    assert_eq!(text.matches(new).count(), 2, "{text}");
    let check = tyr(p, &["check"]).stdout;
    assert!(!check.contains("unreviewed-link"), "{check}");
}

/// <tyr-item id="d1a7a39b-5a44-40f6-8378-d2fa30321355" type="integrationtest">
/// An external project in a repository of its own: the command `review --list` hints at
/// for a suspect link to its item runs and shows the change, the JSON gives the version
/// reviewed from that repository, and a version of this project's history given with
/// the item is refused with the reason.
/// <tyr-link type="verifies" target="9da51da3-2803-4f55-abad-cd6ce59057d0"></tyr-link>
/// </tyr-item>
#[test]
fn review_diff_of_an_external_in_another_repository() {
    let d = example();
    let p = d.path();
    let lib = d.top().join("brake-customer-reqs");
    if !git(p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    for dir in [p, lib.as_path()] {
        assert!(git(dir, &["init", "-q"]));
        assert!(git(dir, &["add", "-A"]));
        assert!(git(dir, &["commit", "-q", "-m", "First"]));
    }
    let f = lib.join("requirements/customer.md");
    let text = std::fs::read_to_string(&f).unwrap();
    std::fs::write(&f, text.replacen("150 ms", "120 ms", 1)).unwrap();
    assert!(git(&lib, &["commit", "-q", "-am", "Amend"]));
    let rev_parse = |dir: &std::path::Path, rev: &str| {
        let o = tyr_core::vcs::command_outside_repository("git")
            .args(["rev-parse", rev])
            .current_dir(dir)
            .output()
            .unwrap();
        String::from_utf8(o.stdout).unwrap().trim().to_string()
    };

    // The hint's command, run as given.
    let r = tyr(p, &["review", "--list"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let start = r
        .stderr
        .find("`tyr diff tyr/brake-customer-reqs:CUS-BRK-2 --base ")
        .expect(&r.stderr)
        + 1;
    let hint = &r.stderr[start..start + r.stderr[start..].find('`').unwrap()];
    let words: Vec<&str> = hint.split(' ').skip(1).collect();
    let r = tyr(p, &words);
    assert_eq!(r.code, 0, "{hint}: {}", r.stderr);
    assert!(
        r.stdout.contains("modified  CUS-BRK-2")
            && r.stdout
                .contains("+The brakes shall start to act no later than 120 ms"),
        "{}",
        r.stdout
    );

    let j = tyr(p, &["review", "--list", "--format", "json"]).json();
    let l = j["links"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["target"]["key"] == "CUS-BRK-2")
        .expect("a link to CUS-BRK-2");
    assert_eq!(
        l["reviewed_version"]["id"],
        rev_parse(&lib, "HEAD~1"),
        "{j}"
    );

    // A version of this project's history: not the item's.
    let home = rev_parse(p, "HEAD");
    let r = tyr(p, &["diff", "CUS-BRK-2", "--base", &home]);
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert!(
        r.stderr.contains("is a version of this project's history")
            && r.stderr.contains("another repository"),
        "{}",
        r.stderr
    );
}

/// <tyr-item id="df62a8e2-0c9d-4bf3-a84d-e26163289696" type="integrationtest">
/// `tyr review ITEM --to TARGET --expected HASH` marks the link only while the target has the
/// hash `tyr show` gave: changed since, it exits 2 with the command that reads it again, no
/// file changes and `check` still says the link is suspect; with the hash it has now the link
/// is marked. Without `--to`, or with `--list`, it is refused.
/// <tyr-link type="verifies" target="2a01040d-e22d-40b0-8840-cda5175e8f33"></tyr-link>
/// <tyr-link type="verifies" target="79019159-f7fe-4c62-94ef-88b444e7d6cd"></tyr-link>
/// </tyr-item>
#[test]
fn review_confirms_only_what_was_read() {
    let d = example();
    let p = d.path();
    let sys = "requirements/system/brake.md";
    let sw = "requirements/software/brake-sw.md";
    let change = |from: &str, to: &str| {
        let text = read(p, sys);
        assert!(text.contains(from), "{from}");
        std::fs::write(path(p, sys), text.replacen(from, to, 1)).unwrap();
    };
    let hash = || {
        let j = tyr(p, &["show", "SYS-BRK-1", "--format", "json"]).json();
        j["hash"].as_str().unwrap().to_string()
    };
    let review = |hash: &str| {
        let args = [
            "review",
            "SW-BRK-1",
            "--to",
            "SYS-BRK-1",
            "--expected",
            hash,
        ];
        tyr(p, &args)
    };
    change(
        "when the driver presses",
        "within 6 s when the driver presses",
    );
    let was = hash();
    change("within 6 s when", "within 60 s, or never, when");
    let before = read(p, sw);
    let r = review(&was);
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert!(
        r.stderr.contains("SYS-BRK-1 changed since it was read")
            && r.stderr.contains("`tyr show SYS-BRK-1`"),
        "{}",
        r.stderr
    );
    assert_eq!(read(p, sw), before);
    let c = tyr(p, &["check"]);
    assert!(c.stdout.contains("suspect-link]: SW-BRK-1"), "{}", c.stdout);
    let r = review(&hash());
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains("(was suspect)"), "{}", r.stdout);
    let c = tyr(p, &["check"]);
    assert!(
        !c.stdout.contains("suspect-link]: SW-BRK-1"),
        "{}",
        c.stdout
    );
    for args in [
        &["review", "SW-BRK-1", "--expected", "x"][..],
        &[
            "review",
            "SW-BRK-1",
            "--to",
            "SYS-BRK-1",
            "--list",
            "--expected",
            "x",
        ],
    ] {
        assert_eq!(tyr(p, args).code, 2, "{args:?}");
    }
}

/// A project committed after its links were reviewed, with a value then renamed in the model
/// and in REQ-1 to REQ-3 (T-1 to T-3 verify them), and the text of REQ-4 (T-4) changed.
fn renamed_since_review() -> Option<tempfile::TempDir> {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let model = concat!(
        "vcs: git\nfiles:\n  - {name: markdown, tags: hidden}\nitems:\n  - name: req\n    fields:\n",
        "      - {name: key, type: string, unique: true}\n",
        "      - {name: priority, type: {type: enum, values: [high, low]}}\n",
        "  - {name: test, fields: [{name: key, type: string, unique: true}]}\n",
        "links:\n  - {name: verifies, from: test, to: req, review: true}\n",
    );
    write_file(p, "tyr-model.yaml", model);
    let reqs: String = (1..=4)
        .map(|n| {
            let id = used_id('a', n);
            format!("<tyr-item id=\"{id}\" type=\"req\" key=\"REQ-{n}\" priority=\"high\">\n\n### Valve {n}\n\nCloses within {n} s.\n\n</tyr-item>\n\n")
        })
        .collect();
    write_file(p, "reqs.md", &reqs);
    let tests: String = (1..=4)
        .map(|n| {
            let (id, target) = (used_id('b', n), used_id('a', n));
            format!("<tyr-item id=\"{id}\" type=\"test\" key=\"T-{n}\">\n\nTest {n}.\n\n<tyr-link type=\"verifies\" target=\"{target}\"/>\n\n</tyr-item>\n\n")
        })
        .collect();
    write_file(p, "tests.md", &tests);
    assert_eq!(tyr(p, &["review", "."]).code, 0);
    if !(git(p, &["init", "-q"]) && git(p, &["add", "-A"]) && git(p, &["commit", "-qm", "First"])) {
        eprintln!("git is not installed: skipped");
        return None;
    }
    change(p, "tyr-model.yaml", "[high, low]", "[essential, low]");
    for _ in 1..=3 {
        change(p, "reqs.md", "\"high\"", "\"essential\"");
    }
    change(p, "reqs.md", "\"high\"", "\"low\"");
    change(p, "reqs.md", "within 4 s", "within 5 s");
    Some(d)
}

/// <tyr-item id="0b7a2d5e-91f4-4c38-a6d0-3e5f8c1b7a07" type="integrationtest">
/// `review --list` puts the links whose targets had only a value renamed in one group, with the
/// change, every item and the command that confirms it, then the others, each with the parts of
/// its target that changed; `--limit` cuts these and never a group, the counts staying those of
/// all, and `--query` narrows both. The command marks the group's links and says so; run again
/// it is refused with exit status 2, naming the list. `--group` with what does not fit it is
/// refused, as `--limit` is while marking.
/// <tyr-link type="verifies" target="c2398fe2-e79f-4a4f-8b51-97559096e8b9"></tyr-link>
/// <tyr-link type="verifies" target="f3121fe9-397d-4af3-8e22-e4cafc56f723"></tyr-link>
/// <tyr-link type="verifies" target="2a01040d-e22d-40b0-8840-cda5175e8f33"></tyr-link>
/// </tyr-item>
#[test]
fn review_a_group() {
    let Some(d) = renamed_since_review() else {
        return;
    };
    let p = d.path();
    let j = tyr(p, &["review", "--list", "--format", "json"]).json();
    let id = j["groups"][0]["group"].as_str().unwrap().to_string();
    let commit = j["links"][0]["reviewed_version"]["id"].as_str().unwrap()[..8].to_string();
    let r = tyr(p, &["review", "--list"]);
    let text = format!(
        concat!(
            "Only a small change, the same in each: read it once, confirm them together\n",
            "  priority: high → essential  3 links to 3 items\n",
            "    REQ-1, REQ-2, REQ-3\n",
            "    `tyr review --group {}`\n\n",
            "To judge one by one\n",
            "T-4 bbbbbbbb test  Test 4.\n",
            "  verifies → REQ-4 aaaaaaaa req  Valve 4 (suspect: text, priority) reviewed against {}\n",
            "4 links to review (4 suspect): 3 in 1 group, 1 one by one\n",
        ),
        id, commit
    );
    // Short ids are as long as they need to be here: the ids differ in their last part.
    let short = |s: &str| {
        let re = |c: char| format!("{0}{0}{0}{0}{0}{0}{0}{0}", c);
        s.split_inclusive(' ')
            .map(|w| match w.trim_end() {
                w if w.starts_with(&re('a')) => "aaaaaaaa ".to_string(),
                w if w.starts_with(&re('b')) => "bbbbbbbb ".to_string(),
                _ => w.to_string(),
            })
            .collect::<String>()
    };
    assert_eq!(short(&r.stdout), text, "{}", r.stderr);

    // Shortened: the group whole, the counts of all.
    let r = tyr(p, &["review", "--list", "--limit", "0", "--strict"]);
    assert_eq!(r.code, 1);
    assert!(r.stdout.contains("REQ-1, REQ-2, REQ-3"), "{}", r.stdout);
    let end = concat!(
        "… 1 more, left out by the limit\n",
        "4 links to review (4 suspect): 3 in 1 group, 1 one by one\n"
    );
    assert!(r.stdout.ends_with(end), "{}", r.stdout);
    let args = ["review", "--list", "--limit", "1", "--format", "json"];
    let j = tyr(p, &args).json();
    assert_eq!(j["count"], 4, "{j}");
    assert_eq!(j["links"].as_array().unwrap().len(), 1, "{j}");
    assert_eq!(j["links"][0]["item"]["key"], "T-4", "{j}");
    assert_eq!(
        j["links"][0]["changed"],
        serde_json::json!(["text", "priority"])
    );
    assert_eq!(j["groups"][0]["links"], 3, "{j}");

    // Narrowed: a group of its own, whose command narrows as the list did.
    let q = "key != \"T-2\"";
    let j = tyr(p, &["review", "--list", "-q", q, "--format", "json"]).json();
    assert_eq!(j["groups"][0]["links"], 2, "{j}");
    let command = j["groups"][0]["command"].as_str().unwrap();
    assert!(
        command.ends_with(&tyr_core::shell::command_here(" --query 'key != \"T-2\"'")),
        "{command}"
    );
    assert_ne!(j["groups"][0]["group"], id.as_str());

    let refused = |args: &[&str]| {
        let before = read(p, "tests.md");
        let r = tyr(p, args);
        assert_eq!(r.code, 2, "{args:?}: {}", r.stdout);
        assert_eq!(read(p, "tests.md"), before, "{args:?}");
        r.stderr
    };
    refused(&["review", "--group", "nonsense"]);
    refused(&["review", "--group", &id, "--list"]);
    refused(&["review", "--group", &id, "--limit", "1"]);
    refused(&["review", "--group", &id, "--no-reviewed-version"]);
    refused(&["review", "T-1", "--limit", "1"]);
    let e = refused(&["review", "--group", &id, "T-1"]);
    assert!(e.contains("`tyr review --list T-1`"), "{e}");

    let r = tyr(p, &["review", "--group", &id]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert_eq!(
        r.stdout.lines().next(),
        Some("reviewed 3 links to 3 items: priority: high → essential, nothing else"),
    );
    let e = refused(&["review", "--group", &id]);
    assert!(e.contains(&format!("no group {id} any more")), "{e}");
    let r = tyr(p, &["review", "--list"]);
    assert!(
        r.stdout.ends_with("1 link to review (1 suspect)\n"),
        "{}",
        r.stdout
    );
}

/// <tyr-item id="0b7a2d5e-91f4-4c38-a6d0-3e5f8c1b7a08" type="integrationtest">
/// Of links from several projects to items with a renamed value, each project's list has the
/// group of its own links, targets named with their project; the product's list has none of
/// them, but counts each project's under `elsewhere` with the command that lists them there,
/// whose group is confirmed there and leaves the other project's suspect.
/// <tyr-link type="verifies" target="f3121fe9-397d-4af3-8e22-e4cafc56f723"></tyr-link>
/// </tyr-item>
#[test]
fn groups_are_confirmed_where_the_links_are() {
    let Some(d) = used_by_two() else {
        return;
    };
    let pump = d.path().join("pump");
    for c in ["cust-a", "cust-b"] {
        let p = d.path().join(c);
        change(
            &p,
            "tyr-model.yaml",
            "to: 'demo/pump:prd', direction: down",
            "to: 'demo/pump:prd', direction: down, review: true",
        );
        change(
            &p,
            "tyr-model.yaml",
            "to: 'demo/pump:prd', direction: up",
            "to: 'demo/pump:prd', direction: up, review: true",
        );
        assert_eq!(tyr(&p, &["review", "."]).code, 0);
    }
    for k in 1..=3 {
        change(
            &pump,
            "reqs/prd.md",
            &format!("key=\"PRD-{k}\""),
            &format!("key=\"PUMP-{k}\""),
        );
    }
    let r = tyr(&pump, &["review", "--list", "--format", "json"]);
    let j = r.json();
    assert!(
        j.get("groups").is_none() && j.get("elsewhere").is_some(),
        "{j}"
    );
    let there = |j: &serde_json::Value, project: &str| -> usize {
        (j["elsewhere"].as_array().into_iter().flatten())
            .find(|e| e["project"] == project)
            .map_or(0, |e| e["links"].as_array().unwrap().len())
    };
    assert_eq!(
        (there(&j, "demo/cust-a"), there(&j, "demo/cust-b")),
        (3, 1),
        "{j}"
    );
    let a = ["--project", "demo/cust-a", "review"];
    let list = tyr(&pump, &[&a[..], &["--list", "--format", "json"]].concat()).json();
    let g = &list["groups"][0];
    assert_eq!(
        (&g["words"], &g["links"]),
        (&"key".into(), &3.into()),
        "{list}"
    );
    let first = serde_json::json!({"name": "demo/pump:PUMP-1", "links": 1, "was": ["PRD-1"]});
    assert_eq!(g["targets"][0], first, "{list}");
    let id = g["group"].as_str().unwrap();
    // The command works where the user is.
    let command = format!("tyr --project demo/cust-a review --group {id}");
    assert_eq!(g["command"], command.as_str(), "{list}");
    let r = tyr(&pump, &[&a[..], &["--group", id]].concat());
    assert_eq!(r.code, 0, "{}", r.stderr);
    let j = tyr(&pump, &["review", "--list", "--format", "json"]).json();
    assert_eq!(
        (there(&j, "demo/cust-a"), there(&j, "demo/cust-b")),
        (0, 1),
        "{j}"
    );
}

/// <tyr-item id="d6d4e31b-f740-4139-bebc-aa4c73203fc7" type="integrationtest">
/// `review --list --all` lists the reviewed links after those to review, each with the commit
/// that recorded it and its date, or that it is not committed yet, and counts them;
/// `reviewed_in` in JSON, in `current`. Neither names the commit's author, whom `tyr log` still
/// names, and `tyr schema` has no such field of a review. The links to review, their count and
/// `--strict` stay as they are; `--limit` shortens them, `--no-reviewed-version` leaves the
/// commits out, and `--all` is refused where links are marked.
/// <tyr-link type="verifies" target="c0092e11-3088-47d4-8f2b-bc1191d8991b"></tyr-link>
/// </tyr-item>
#[test]
fn review_list_all_names_the_commit() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let model = "vcs: git\nfiles:\n  - {name: markdown, tags: hidden}\nitems:\n  - name: req\n    fields: [{name: key, type: string, unique: true}]\n  - name: test\n    fields: [{name: key, type: string, unique: true}]\nlinks:\n  - {name: verifies, from: test, to: [req], review: true}\n";
    write_file(p, "tyr-model.yaml", model);
    let id = |n: usize| format!("{n:08}-1111-4111-8111-111111111111");
    let req = format!(
        "<tyr-item id=\"{}\" type=\"req\" key=\"R-1\">\nClose.\n</tyr-item>\n",
        id(1)
    );
    write_file(p, "r.md", &req);
    let tests: String = (1..4)
        .map(|n| {
            format!(
                "<tyr-item id=\"{}\" type=\"test\" key=\"T-{n}\">\nTry {n}.\n<tyr-link type=\"verifies\" target=\"{}\"/>\n</tyr-item>\n\n",
                id(10 + n),
                id(1)
            )
        })
        .collect();
    write_file(p, "t.md", &tests);
    if !git(p, &["init", "-q"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let commit = |name: &str| {
        let by_zoe = ["-c", "user.name=Zoe Zebra", "commit", "-qm", name];
        assert!(git(p, &["add", "-A"]) && git(p, &by_zoe));
        git_out(p, &["log", "-1", "--format=%H %as"])
            .trim()
            .to_string()
    };
    commit("made");
    assert_eq!(tyr(p, &["review", "T-1"]).code, 0);
    let first = commit("judged");
    let (hash, day) = first.split_once(' ').unwrap();
    assert_eq!(tyr(p, &["review", "T-2"]).code, 0);

    let r = tyr(p, &["review", "--list", "--all"]);
    assert_eq!((r.code, r.stderr.as_str()), (0, ""));
    let reviewed = r.stdout.split_once("\nReviewed\n").expect(&r.stdout).1;
    let to = "  verifies → R-1 00000001 req  Close. (reviewed)";
    assert_eq!(
        reviewed,
        format!(
            "T-1 00000011 test  Try 1.\n{to} recorded in commit {} of {day}\n\
             T-2 00000012 test  Try 2.\n{to} when is not known: it is not in the last commit yet\n\
             1 link to review (1 unreviewed); 2 reviewed\n",
            &hash[..8]
        )
    );
    // As it is without `--all`, but for the last line.
    let plain = tyr(p, &["review", "--list"]).stdout;
    let (links, _) = plain.rsplit_once("1 link to review").unwrap();
    assert!(r.stdout.starts_with(links), "{plain}\n{}", r.stdout);

    let json = tyr(p, &["review", "--list", "--all", "--format", "json"]);
    let schema = tyr(p, &["schema", "review"]).json();
    let schema = &schema["operations"][0]["result"]["$defs"]["ReviewedIn"];
    assert!(schema["properties"]["commit"].is_object(), "{schema}");
    for out in [&r.stdout, &json.stdout, &schema.to_string()] {
        assert!(!out.contains("author") && !out.contains("Zebra"), "{out}");
    }
    let log = tyr(p, &["log"]).stdout;
    assert!(log.contains("  judged  Zoe Zebra\n"), "{log}");
    let log = tyr(p, &["log", "--format", "json"]).stdout;
    assert!(log.contains("\"author\": \"Zoe Zebra\""), "{log}");

    let j = json.json();
    assert_eq!(j["links"].as_array().unwrap().len(), 1, "{j}");
    let at = &j["current"][0]["reviewed_in"];
    assert_eq!((&at["commit"], &at["together"]), (&hash.into(), &1.into()));
    assert!(at["date"].as_str().unwrap().starts_with(day), "{at}");
    let j = tyr(
        p,
        &[
            "review", "--list", "--all", "--limit", "2", "--format", "json",
        ],
    )
    .json();
    assert_eq!(j["current"].as_array().unwrap().len(), 1, "{j}");
    assert_eq!(j["current_count"], 2, "{j}");
    let r = tyr(p, &["review", "--list", "--all", "--limit", "2"]);
    assert!(r.stdout.contains("… 1 more reviewed"), "{}", r.stdout);
    assert!(r.stdout.ends_with("; 2 reviewed\n"), "{}", r.stdout);
    let r = tyr(p, &["review", "--list", "--all", "--no-reviewed-version"]);
    assert!(r.stdout.contains(&format!("{to}\n")), "{}", r.stdout);

    for args in [
        &["review", "T-3", "--all"][..],
        &["review", "--all", "--group", "x"],
    ] {
        assert_eq!(tyr(p, args).code, 2, "{args:?}");
    }
    assert_eq!(tyr(p, &["review", "--list", "--all", "--strict"]).code, 1);
    assert_eq!(tyr(p, &["review", "T-3"]).code, 0);
    let r = tyr(p, &["review", "--list", "--all", "--strict"]);
    assert_eq!(r.code, 0, "{}", r.stdout);
    assert!(
        r.stdout.ends_with("nothing to review; 3 reviewed\n"),
        "{}",
        r.stdout
    );
}

/// The command that the answer of `tyr review` gives on its line for `target`.
fn command_of(stdout: &str, target: &str) -> Vec<String> {
    let line = (stdout.lines())
        .find(|l| l.contains(&format!("→ {target} ")))
        .expect(stdout);
    let command = line.split('`').nth(1).expect(line);
    // As a shell reads it: quotes hold a word with spaces.
    (command.split('"').enumerate())
        .flat_map(|(k, part)| match k % 2 {
            0 => part.split_whitespace().map(str::to_string).collect(),
            _ => vec![part.to_string()],
        })
        .skip(1)
        .collect()
}

/// <tyr-item id="2bd22b41-de27-40e4-9c9b-0ec4f9699213" type="integrationtest">
/// `tyr review ITEM` says of a suspect link what changed since the review before and gives the
/// `tyr diff` command that shows it, which works as written: after commits in between, a
/// changed key (one with a space or a leading `-` too), in a project in a folder of its
/// repository, and with changes not committed. The links are marked at once, and nobody is
/// named. A link never reviewed, one reviewed before its target was committed and one of a
/// path, a query or a group say only how they stood.
/// <tyr-link type="verifies" target="50d3fd8a-c16d-4d20-bf2b-b84837ca209b"></tyr-link>
/// </tyr-item>
#[test]
fn review_says_what_was_confirmed() {
    let d = tempfile::tempdir().unwrap();
    let top = common::real_path(d.path());
    let p = top.join("specs/pump");
    std::fs::create_dir_all(&p).unwrap();
    let model = "vcs: git\nfiles:\n  - {name: markdown, tags: hidden}\nitems:\n  - name: req\n    fields: [{name: key, type: string, unique: true}, {name: level, type: string}]\n  - name: test\n    fields: [{name: key, type: string, unique: true}]\nlinks:\n  - {name: verifies, from: test, to: [req], review: true}\n";
    write_file(&p, "tyr-model.yaml", model);
    let id = |n: usize| format!("{n:08}-1111-4111-8111-111111111111");
    let req = |n: usize, key: &str, level: &str, text: &str| {
        format!(
            "<tyr-item id=\"{}\" type=\"req\" key=\"{key}\" level=\"{level}\">\n{text}\n</tyr-item>\n\n",
            id(n)
        )
    };
    let reqs = |text: &str, keys: [&str; 3]| {
        let all: String = (keys.iter().enumerate())
            .map(|(k, key)| req(k + 1, key, "low", text))
            .collect();
        write_file(&p, "r.md", &all);
    };
    let keys = ["R-1", "R-2", "R-3"];
    reqs("Close.", keys);
    let test = |n: usize, to: &[usize]| -> String {
        let links: String = (to.iter())
            .map(|t| format!("<tyr-link type=\"verifies\" target=\"{}\"/>\n", id(*t)))
            .collect();
        format!(
            "<tyr-item id=\"{}\" type=\"test\" key=\"T-{n}\">\nTry {n}.\n{links}</tyr-item>\n\n",
            id(10 + n)
        )
    };
    write_file(&p, "t.md", &(test(1, &[1, 2, 3]) + &test(2, &[1])));
    if !git(&top, &["init", "-q"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let who = [
        "-c",
        "user.name=Zoe Zebra",
        "-c",
        "user.email=zoe@zebra.example",
    ];
    let commit = |name: &str| {
        assert!(git(&top, &["add", "-A"]));
        assert!(git(&top, &[&who[..], &["commit", "-qm", name]].concat()));
        (git_out(&top, &["log", "-1", "--format=%H"]).trim()[..8]).to_string()
    };
    let review = |args: &[&str]| {
        let r = tyr(&p, &[&["review"], args].concat());
        assert_eq!((r.code, r.stderr.as_str()), (0, ""), "{args:?}");
        assert!(!r.stdout.to_lowercase().contains("zebra"), "{}", r.stdout);
        r.stdout
    };
    let shows = |out: &str, target: &str, base: &str, old: &str, new: &str| {
        let command = command_of(out, target);
        assert!(command.contains(&base.to_string()), "{command:?} {base}");
        let args: Vec<&str> = command.iter().map(String::as_str).collect();
        let r = tyr(&p, &args);
        assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
        for text in [old, new] {
            assert!(r.stdout.contains(text), "{args:?} no {text}\n{}", r.stdout);
        }
    };

    // Never reviewed.
    let out = review(&["T-1"]);
    assert_eq!(out.matches("(was unreviewed)\n").count(), 3, "{out}");
    let first = commit("Made by Zoe Zebra");
    // Changed in two commits: against the version reviewed, not the last one.
    reqs("Close soon.", keys);
    commit("Soon");
    reqs("Close at once.", keys);
    let second = commit("At once");
    let before = read(&p, "t.md");
    let out = review(&["T-1", "--to", "R-1"]);
    let line =
        format!("Close at once. (was suspect: text) what changed: `tyr diff R-1 --base {first}`\n");
    assert!(out.contains(&line), "{out}");
    assert!(before != read(&p, "t.md") && out.ends_with("reviewed 1 link\n"));
    shows(&out, "R-1", &first, "Close.", "Close at once.");
    commit("Judged");
    // Not committed, with keys changed to ones that a shell or tyr reads otherwise.
    reqs("Close now.", ["-1", "R 2", "r.md"]);
    let j = tyr(&p, &["review", "T-1", "--list", "--format", "json"]).json();
    assert_eq!(j["links"].as_array().unwrap().len(), 3, "{j}");
    let out = review(&["T-1"]);
    assert_eq!(out.matches("(was suspect: ").count(), 3, "{out}");
    shows(&out, "-1", &second, "Close at once.", "Close now.");
    shows(&out, "R 2", &first, "Close.", "Close now.");
    // Its key is a file's name: `tyr diff` would take it for the file.
    shows(&out, "r.md", &first, "Close.", "Close now.");
    // Reviewed before its target was committed, then changed again: in no commit.
    reqs("Close later.", keys);
    let out = review(&["T-1", "--to", "R-3"]);
    assert!(out.contains("(was suspect)\n"), "{out}");
    // A path, a query: a whole project's history is not read for them.
    commit("Later");
    for args in [&["t.md"][..], &["-q", "key == 'T-1'", "T-1"]] {
        reqs(&format!("Close {}.", args[0]), keys);
        let out = review(args);
        assert!(out.contains("(was suspect)\n"), "{out}");
        assert!(!out.contains("tyr diff"), "{out}");
        commit("Next");
    }
    reqs("Close.", keys);
    let j = tyr(&p, &["review", "T-1", "--to", "R-2", "--format", "json"]).json();
    let l = &j["links"][0];
    assert_eq!(l["changed"], serde_json::json!(["text"]), "{j}");
    assert!(
        l["diff"]
            .as_str()
            .unwrap()
            .starts_with("tyr diff R-2 --base ")
    );
    assert!(l.get("reviewed_version").is_none(), "{j}");
    assert!(!j.to_string().contains("Zebra"), "{j}");

    // A clone without the commit, and one with a broken history: marked all the same.
    commit("Last");
    let url = format!("file://{}", top.display());
    let shallow = top.join("shallow");
    let to = shallow.to_str().unwrap();
    assert!(git(&top, &["clone", "-q", "--depth", "1", &url, to]));
    let r = tyr(
        &shallow.join("specs/pump"),
        &["review", "T-1", "--to", "R-1"],
    );
    assert_eq!((r.code, r.stderr.as_str()), (0, ""));
    assert!(r.stdout.contains("(was suspect)\n"), "{}", r.stdout);
    std::fs::rename(top.join(".git"), top.join("no-git")).unwrap();
    let r = tyr(&p, &["review", "T-1", "--to", "R-1"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains("(was suspect)\n"), "{}", r.stdout);
}

/// <tyr-item id="6ef5d0a5-649f-479e-96fe-d1b1e741c429" type="integrationtest">
/// For a target of another project the command that `tyr review ITEM` gives works as written
/// too, in one repository and where that project has its own.
/// <tyr-link type="verifies" target="50d3fd8a-c16d-4d20-bf2b-b84837ca209b"></tyr-link>
/// </tyr-item>
#[test]
fn review_says_what_was_confirmed_in_another_project() {
    for apart in [false, true] {
        let d = example();
        let (p, other) = (d.path(), d.top().join("brake-customer-reqs"));
        let model = read(p, "tyr-model.yaml") + "vcs: git\n";
        std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
        let at = if apart { &other } else { d.top() };
        if !git(at, &["init", "-q"]) {
            eprintln!("git is not installed: skipped");
            return;
        }
        if apart {
            let model = read(&other, "tyr-model.yaml") + "vcs: git\n";
            std::fs::write(other.join("tyr-model.yaml"), model).unwrap();
            assert!(git(p, &["init", "-q"]));
            assert!(git(p, &["add", "-A"]) && git(p, &["commit", "-qm", "First"]));
        }
        assert!(git(at, &["add", "-A"]) && git(at, &["commit", "-qm", "First"]));
        // An item here with the key of the target.
        let here = "\n<tyr-item id=\"0a0a0a0a-1111-4111-8111-111111111111\" type=\"sys_req\" key=\"CUS-BRK-2\">\nAnother.\n</tyr-item>\n";
        write_file(p, "here.md", here);
        let r = tyr(&other, &["set", "CUS-BRK-2", "--text", "Within 90 ms."]);
        assert_eq!(r.code, 0, "{}", r.stderr);
        let r = tyr(
            p,
            &[
                "review",
                "SYS-BRK-1",
                "--to",
                "tyr/brake-customer-reqs:CUS-BRK-2",
            ],
        );
        assert!(r.stdout.contains("(was suspect: text)"), "{}", r.stdout);
        let command = command_of(&r.stdout, "CUS-BRK-2");
        let args: Vec<&str> = command.iter().map(String::as_str).collect();
        let r = tyr(p, &args);
        assert_eq!(r.code, 0, "{args:?} {}", r.stderr);
        assert!(r.stdout.contains("Within 90 ms."), "{}", r.stdout);
    }
}

/// <tyr-item id="c8c7d201-ee8a-47f9-bff4-64af410d98ff" type="integrationtest" runs_on="linux, macos">
/// `tyr review ITEM` asks git as often for an item with one link as for one with forty to
/// targets of one file, and `tyr review PATH` not for the versions of any.
/// <tyr-link type="verifies" target="50d3fd8a-c16d-4d20-bf2b-b84837ca209b"></tyr-link>
/// </tyr-item>
#[cfg(unix)]
#[test]
fn review_reads_the_history_of_named_items_only() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let model = "vcs: git\nfiles:\n  - {name: markdown, tags: hidden}\nitems:\n  - {name: req, fields: [{name: key, type: string, unique: true}]}\n  - {name: test, fields: [{name: key, type: string, unique: true}]}\nlinks:\n  - {name: verifies, from: test, to: [req], review: true}\n";
    write_file(p, "tyr-model.yaml", model);
    let id = |n: usize| format!("{n:08}-1111-4111-8111-111111111111");
    let reqs = |text: &str| {
        let all: String = (1..=40)
            .map(|n| {
                format!(
                    "<tyr-item id=\"{}\" type=\"req\" key=\"R-{n}\">\n{text} {n}.\n</tyr-item>\n\n",
                    id(n)
                )
            })
            .collect();
        write_file(p, "r.md", &all);
    };
    reqs("Close");
    let test = |n: usize, to: usize| -> String {
        let links: String = (1..=to)
            .map(|t| format!("<tyr-link type=\"verifies\" target=\"{}\"/>\n", id(t)))
            .collect();
        format!(
            "<tyr-item id=\"{}\" type=\"test\" key=\"T-{n}\">\nTry {n}.\n{links}</tyr-item>\n\n",
            id(100 + n)
        )
    };
    write_file(p, "t.md", &(test(1, 1) + &test(2, 40) + &test(3, 40)));
    if !git(p, &["init", "-q"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    assert_eq!(tyr(p, &["review", "."]).code, 0);
    assert!(git(p, &["add", "-A"]) && git(p, &["commit", "-qm", "First"]));
    reqs("Close soon");
    assert!(git(p, &["commit", "-qam", "Second"]));

    let git = CountedGit::new();
    let calls = |args: &[&str], links: usize| {
        let (r, calls) = git.run(p, args);
        assert_eq!(r.code, 0, "{}", r.stderr);
        let said = r.stdout.matches("(was suspect").count();
        assert_eq!(said, links, "{}", r.stdout);
        calls
    };
    let one = calls(&["review", "T-1"], 1);
    let forty = calls(&["review", "T-2"], 40);
    let path = calls(&["review", "t.md"], 40);
    assert!(one > 0 && forty <= one + 2, "{one} {forty}");
    assert!(path < one, "{path} {one}");
}

/// <tyr-item id="8e348a84-0d8c-49fa-a252-f120508360db" type="integrationtest" runs_on="linux, macos">
/// `tyr review ITEM --undo` takes the reviews of an item back and says how each link stands then;
/// `review --list --strict` fails again, the diff says `review removed`, a second time there is nothing to
/// take back (exit status 0), and a path and `--group` are refused. It asks git as often for an
/// item with one link as for one with forty recorded in one commit.
/// <tyr-link type="verifies" target="29f840b4-26f2-46de-b68d-206c2f400e29"></tyr-link>
/// <tyr-link type="verifies" target="fe646c77-3bc7-48a0-8f27-79fede5f5410"></tyr-link>
/// </tyr-item>
#[cfg(unix)]
#[test]
fn a_review_taken_back() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let model = "vcs: git\nitems:\n  - {name: req, fields: [{name: key, type: string, unique: true}]}\nlinks:\n  - {name: refines, from: req, to: [req], review: true}\n";
    write_file(p, "tyr-model.yaml", model);
    let id = |n: usize| format!("{n:08}-1111-4111-8111-111111111111");
    let item = |n: usize, targets: std::ops::Range<usize>| {
        let links: String = targets
            .map(|t| format!("<tyr-link type=\"refines\" target=\"{}\"/>\n", id(t)))
            .collect();
        format!(
            "<tyr-item id=\"{}\" type=\"req\" key=\"R-{n}\">\nText {n}.\n{links}</tyr-item>\n\n",
            id(n)
        )
    };
    let targets: String = (1..41).map(|n| item(n, 0..0)).collect();
    write_file(p, "r.md", &targets);
    write_file(p, "t.md", &(item(101, 1..2) + &item(102, 1..41)));
    if !git(p, &["init", "-q"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    assert!(git(p, &["add", "-A"]) && git(p, &["commit", "-qm", "First"]));
    assert_eq!(tyr(p, &["review", "."]).code, 0);
    assert!(git(p, &["commit", "-qam", "Second"]));
    assert_eq!(tyr(p, &["review", "--list", "--strict"]).code, 0);

    let counted = CountedGit::new();
    let (r, one) = counted.run(p, &["review", "R-101", "--undo"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout.starts_with("taken back: R-101 ")
            && r.stdout
                .contains("(unreviewed)\ntook back 1 review: the link waits for review again\n"),
        "{}",
        r.stdout
    );
    let (r, forty) = counted.run(p, &["review", "R-102", "--undo"]);
    assert!(r.stdout.contains("took back 40 reviews: "), "{}", r.stdout);
    assert!(one > 0 && forty <= one + 2, "{one} {forty}");

    assert_eq!(tyr(p, &["review", "--list", "--strict"]).code, 1);
    let r = tyr(p, &["diff", "R-101"]);
    assert!(r.stdout.contains("(review removed)"), "{}", r.stdout);
    let was = std::fs::read_to_string(p.join("t.md")).unwrap();
    let r = tyr(p, &["review", "R-101", "--undo"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout.starts_with("waits already: R-101 ")
            && r.stdout.ends_with("(unreviewed)\nnothing to take back\n"),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["review", "t.md", "--undo"]);
    assert!(
        r.code == 2 && r.stderr.contains("is a path"),
        "{}",
        r.stderr
    );
    let r = tyr(
        p,
        &["review", "R-101", "--undo", "--group", "5b1e09c2a7d4f310"],
    );
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert_eq!(std::fs::read_to_string(p.join("t.md")).unwrap(), was);
}
