//! `tyr events` on passes from before an item was changed (ADR 0054).

use super::*;

/// The validation case `name`, copied.
fn case(name: &str) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    let cases = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../validation/cases");
    common::copy_dir(&cases.join(name), &real_path(d.path()));
    d
}

/// <tyr-item id="f43257c2-1a08-4386-b252-d32d0f0e6e7d" type="integrationtest">
/// A requirement that every test passed is an `outdated pass` when the link of one is
/// suspect: the text marks that test, counts the status and gives the command that reviews
/// the link; `--strict` exits 1, `--summary` lists it, and `tyr report --events` has the
/// same words and is `not all pass`. After the review the requirement passes.
/// <tyr-link type="verifies" target="d70f20f2-70b5-4d71-be94-32ede97ae148"></tyr-link>
/// <tyr-link type="verifies" target="c44b2a0b-1b50-41bf-84ab-7183ffd6b9b5"></tyr-link>
/// </tyr-item>
#[test]
fn a_pass_over_a_suspect_link() {
    let d = case("events-outdated-strict");
    let p = &real_path(d.path());
    let said = "← T-1 pass, T-2 pass (link suspect)\n";
    let r = tyr(p, &["events", "run.log"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    for want in [
        "    outdated pass  R-1 ",
        said,
        "5 targets: 5 pass; 1 without a result; 5 items through verifies: 1 outdated pass, 1 out of scope, 3 pass\n",
        "  outdated: judge T-2 against R-1 again (`tyr review T-2 --to R-1`), then run it again if it changed\n",
        "not all pass: 5 events in 1 file; 0 errors, 0 warnings; --strict fails on it\n",
    ] {
        assert!(r.stdout.contains(want), "{want}\n{}", r.stdout);
    }
    let strict = tyr(p, &["events", "run.log", "--strict", "--summary"]);
    assert_eq!(strict.code, 1);
    assert!(strict.stdout.contains(said), "{}", strict.stdout);
    assert!(!strict.stdout.contains("  R-2 "), "{}", strict.stdout);
    let report = tyr(p, &["report", "--events", "run.log"]).stdout;
    for want in [
        "| outdated pass | T-1 pass, T-2 pass (link suspect) |",
        "\nnot all pass: ",
    ] {
        assert!(report.contains(want), "{want}\n{report}");
    }
    assert_eq!(tyr(p, &["review", "T-2", "--to", "R-1"]).code, 0);
    let after = tyr(p, &["events", "run.log", "--strict"]);
    assert_eq!(after.code, 0, "{}", after.stdout);
}
