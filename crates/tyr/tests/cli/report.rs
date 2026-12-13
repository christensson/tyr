//! `tyr report`: a baseline's and a change's evidence.

use super::*;

/// The brake example in a git repository of its own, committed once; false without git.
fn committed(d: &Example) -> bool {
    let p = d.path();
    if !git(p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return false;
    }
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    assert!(git(p, &["init", "-q"]));
    assert!(git(p, &["add", "-A"]));
    assert!(git(p, &["commit", "-q", "-m", "First"]));
    true
}

fn replace(p: &std::path::Path, rel: &str, from: &str, to: &str) {
    let text = read(p, rel);
    assert!(text.contains(from), "{rel} has no '{from}'");
    std::fs::write(path(p, rel), text.replacen(from, to, 1)).unwrap();
}

/// <tyr-item id="a2880e7e-34bd-499c-96cc-b6bf686b0a2e" type="integrationtest">
/// Report is the same twice: the baseline report of the example gives the same bytes on
/// a second run, in Markdown and JSON, opens with the marker line, holds the manifest,
/// the verdict, every item with its hash and the trace of every rule, exits 0 though the
/// check fails, and `--summary`, `--limit` and `--section` keep it small.
/// <tyr-link type="verifies" target="14f064d0-edc7-499f-8e5d-2731fce958be"></tyr-link>
/// <tyr-link type="verifies" target="c45c2b5b-ca82-4af9-b793-141727e33326"></tyr-link>
/// <tyr-link type="verifies" target="cdc32f90-0cbd-441f-b1aa-9d216a04b619"></tyr-link>
/// </tyr-item>
#[test]
fn report_is_the_same_twice() {
    let d = example();
    let p = d.path();
    // A finding, so that the check fails: the report still exits 0.
    replace(
        p,
        "requirements/system/brake.md",
        "asil=\"D\"",
        "asil=\"Z\"",
    );
    let a = tyr(p, &["report"]);
    let b = tyr(p, &["report"]);
    assert_eq!(a.code, 0, "{}", a.stderr);
    assert_eq!(a.stdout, b.stdout);
    let md = &a.stdout;
    assert!(md.starts_with("<!-- tyr-report -->\n"), "{md}");
    assert!(md.contains("<details><summary>Manifest</summary>"), "{md}");
    assert!(md.contains("**Check:** failed"), "{md}");
    assert!(
        md.contains("Every sw_req needs a refines link to sys_req"),
        "{md}"
    );
    assert!(
        md.trim_end().ends_with("warnings") || md.contains("\nfailed: "),
        "{md}"
    );
    assert!(!md.contains("\n\n\n"), "{md}");

    let j = tyr(p, &["report", "--format", "json"]);
    assert_eq!(j.stdout, tyr(p, &["report", "--format", "json"]).stdout);
    let v = j.json();
    assert_eq!(v["mode"], "baseline");
    assert!(v["manifest"]["model"]["sha256"].as_str().unwrap().len() == 64);
    let items = v["items"]["rows"].as_array().unwrap();
    let sys = items.iter().find(|i| i["key"] == "SYS-BRK-1").unwrap();
    let show = tyr(p, &["show", "SYS-BRK-1", "--format", "json"]).json();
    assert_eq!(
        sys["hash"], show["hash"],
        "the item's hash, as show and impact give it"
    );
    assert_eq!(v["verdict"]["check"]["ok"], false);
    assert!(!v["trace"].as_array().unwrap().is_empty());

    let s = tyr(p, &["report", "--summary", "--format", "json"]).json();
    assert!(
        s["items"]["rows"].as_array().is_none_or(|r| r.is_empty()),
        "{s}"
    );
    assert!(s["items"]["count"].as_u64().unwrap() > 3);
    let l = tyr(p, &["report", "--limit", "1", "--section", "items"]);
    assert!(
        l.stdout.contains("more: the full report has them all"),
        "{}",
        l.stdout
    );
    assert!(!l.stdout.contains("Trace ("), "{}", l.stdout);
    let wrong = tyr(p, &["report", "--section", "changed"]);
    assert_eq!(wrong.code, 2);
    assert!(wrong.stderr.contains("--base"), "{}", wrong.stderr);
}

/// <tyr-item id="01ccf11c-4ebc-439d-a288-afe54c1e61d8" type="integrationtest">
/// Report without vcs: without `vcs:` the baseline report is given, and `--since` and
/// `--base` are refused saying that the model sets no version control; with a git
/// repository, `--since` lists what changed since then.
/// <tyr-link type="verifies" target="81da46cc-e983-49fd-8f26-e4d2d36b19f1"></tyr-link>
/// <tyr-link type="verifies" target="9ec8ab73-e917-4fb4-9e1f-05e3c0e289a9"></tyr-link>
/// </tyr-item>
#[test]
fn report_without_vcs() {
    let d = example();
    let p = d.path();
    assert_eq!(tyr(p, &["report", "--summary"]).code, 0);
    for flag in ["--since", "--base"] {
        let r = tyr(p, &["report", flag, "HEAD"]);
        assert_eq!(r.code, 2, "{}", r.stdout);
        assert!(r.stderr.contains("vcs: git"), "{}", r.stderr);
    }
    if !committed(&d) {
        return;
    }
    replace(
        p,
        "requirements/system/brake.md",
        "when the driver presses the brake pedal",
        "within 50 ms of a press",
    );
    let r = tyr(p, &["report", "--since", "HEAD", "--format", "json"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let v = r.json();
    let rows = v["since"]["changed"]["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["item"]["key"], "SYS-BRK-1");
    assert_eq!(rows[0]["change"], "modified");
    assert!(v["since"]["affected"]["count"].as_u64().unwrap() >= 1);
}
