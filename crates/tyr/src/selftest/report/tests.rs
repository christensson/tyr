//! Tests of the self-test's report, on a run made up to hold each kind of thing it says.

use super::super::known::{self, KnownIssue};
use super::super::{Control, EVERY_CASE, RequirementResult, Run, UseResult};
use super::*;

fn strings(all: &[&str]) -> Vec<String> {
    all.iter().map(|s| s.to_string()).collect()
}

fn case(name: &str, title: &str, verdict: &str, differences: &[&str]) -> CaseResult {
    CaseResult {
        case: name.into(),
        title: title.into(),
        verifies: match title {
            "" => Vec::new(),
            _ => strings(&["SW-A-1", "SW-A-2"]),
        },
        verdict: verdict.into(),
        reason: (verdict == "not run").then(|| "git cannot be run: `git` is missing".into()),
        differences: strings(differences),
        expects_error: name == "about-it",
    }
}

/// A run with a failed case, cases that were not run, a team's cases and known issues.
fn failed() -> Report {
    let requirement = |key: &str, title: &str, cases: &[&str], verdict: &str| RequirementResult {
        key: key.into(),
        title: title.into(),
        cases: strings(cases),
        verdict: verdict.into(),
    };
    let untested = |reason: &str, keys: &[&str]| NotTested {
        reason: reason.into(),
        requirements: strings(keys),
    };
    let issue = KnownIssue {
        key: "KI-1".into(),
        title: "A `tag` in snake_case *is* read".into(),
        text: "An item behind a link (`>`) is not read: `check` says nothing.".into(),
        kind: "limit".into(),
        uses: strings(&["U2", "U3"]),
        found_in: "0.1.0".into(),
        fixed_in: Some("0.9.0".into()),
        issue: Some("https://example.com/1".into()),
        affects: strings(&["SW-A-1"]),
    };
    let lines = concat!(
        "check:\n  …\n         \"file\": \"r.md\",\n-       \"line\": 10,\n",
        "+       \"line\": 9,\n  …\n"
    );
    Report {
        results: Results {
            tyr: "0.2.0".into(),
            build: Some("0123456789ab".into()),
            target: "x86_64-unknown-linux-gnu".into(),
            binary_sha256: "b1".into(),
            cases_sha256: "c1".into(),
            index_sha256: "d1".into(),
            verdict: "fail".into(),
            not_tested: vec![
                untested("git cannot be run: `git` is missing", &["SW-A-3", "SW-A-4"]),
                untested("none of its cases is carried", &["SW-A-5"]),
            ],
            partly_tested: vec![untested("git cannot be run", &["SW-A-2"])],
            control: Control {
                noticed: true,
                differences: strings(&[lines]),
            },
            passed: 1,
            failed: 1,
            not_run: 1,
            uses: vec![UseResult {
                use_: "U2".into(),
                name: "U2 structure and fields".into(),
                requirements: vec![
                    requirement("SW-A-1", "Read `a|b` as it is", &["wrong", "right"], "fail"),
                    requirement("SW-A-2", "Two cases", &["right", "no-git"], "pass"),
                    requirement("SW-A-3", "No case", &["no-git"], "not run"),
                ],
            }],
            cases: vec![
                case(
                    EVERY_CASE,
                    "Each case twice",
                    "fail",
                    &["case wrong failed"],
                ),
                case("no-git", "A change", "not run", &[]),
                case("right", "A first line with `<`", "pass", &[]),
                case(
                    "wrong",
                    "A value that is not allowed",
                    "fail",
                    &[lines, "check: exit status 0, expected 1"],
                ),
            ],
            team_cases: vec![
                case("about-it", "", "pass", &[]),
                case(
                    "mistyped",
                    "",
                    "fail",
                    &[
                        "every command gave an error: no file 'nowhere'\nIf the case is about that \
                       error, add `\"expects\": \"error\"` to expected.json",
                    ],
                ),
                case(
                    "new",
                    "",
                    "blessed",
                    &["expected.json written from this run"],
                ),
                case("ours", "", "not run", &[]),
            ],
            known_issues: vec![issue],
            known_issues_list: known::CURRENT_LIST.into(),
        },
        results_sha256: "e1".into(),
        run: Run {
            date: "2027-01-01T00:00:00Z".into(),
            seconds: 1.5,
            binary: "/usr/bin/tyr".into(),
            work: "/tmp/w".into(),
            system: "linux x86_64".into(),
            system_version: Some("Ubuntu 26.04".into()),
            processes: 10,
            team_cases: Some("acceptance".into()),
        },
    }
}

/// <tyr-item id="866c0b1a-40b0-4541-9a32-189909b0a100" type="unittest">
/// The Markdown of a self-test that failed is byte for byte the one kept as a file: what was not
/// tested, the verdict, the control, a use, the cases not run, a team's cases, a known issue and
/// each case with what differed.
/// <tyr-link type="verifies" target="5823107c-48c2-4a00-a398-883acb6ff23e"></tyr-link>
/// </tyr-item>
#[test]
fn self_test_markdown_is_as_kept() {
    let text = markdown(&failed());
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src/selftest/report")
        .join("written.md");
    if std::env::var_os("TYR_BLESS").is_some() {
        return std::fs::write(&file, &text).unwrap();
    }
    let kept = std::fs::read_to_string(&file).unwrap();
    let differs = (kept.lines().zip(text.lines()).enumerate()).find(|(_, (a, b))| a != b);
    assert!(
        kept == text,
        "written.md is not as kept (`TYR_BLESS=1` writes it anew), first at {differs:?}"
    );
}
