//! Tests of the self-test's report, on a run made up to hold each kind of thing it says.

use super::super::known::KnownIssue;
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
            known_issues_list: tyr_core::written::tree::KNOWN_ISSUES.into(),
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

/// The text between tags of `html`, a space for each tag, its entities read.
fn text_of(html: &str) -> String {
    let mut out = String::new();
    for part in html.split('<') {
        out.push_str(part.split_once('>').map_or(part, |(_, text)| text));
        out.push(' ');
    }
    for (entity, c) in [
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&#39;", "'"),
    ] {
        out = out.replace(entity, c);
    }
    out.replace("&amp;", "&")
}

/// The words of `text`, in order.
fn words(text: &str) -> Vec<&str> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect()
}

/// The words of the page `html` below its title, but for the contents.
fn body(html: &str) -> String {
    let (_, rest) = html.split_once("</h1>").unwrap();
    let (head, rest) = rest.split_once("<nav").unwrap();
    text_of(head) + &text_of(rest.split_once("</nav>").unwrap().1)
}

/// The run of [`failed`] with markup in each text that is not tyr's own.
fn hostile() -> Report {
    let mut r = failed();
    let bad = "<script>alert(1)</script> & \"><img src=x onerror='a'> | `";
    let team = &mut r.results.team_cases;
    team[1].case = format!("a{bad}");
    team[1].differences = vec![format!("{bad}\n{bad}\n-{bad}\n```\n<tyr-item id=\"x\">")];
    team[3].reason = Some(bad.into());
    r.results.cases[3].differences = vec![bad.into(), "[a](javascript:alert(2))".into()];
    r.run.binary = format!("C:\\tyr{bad}");
    r.run.team_cases = Some(bad.into());
    r.run.system_version = Some(bad.into());
    r
}

/// <tyr-item id="fba340c3-c741-4a50-a758-65734f3df349" type="unittest">
/// The page of a self-test that failed says the words of its Markdown in the same order, so none
/// of its cases, requirements, differences and known issues is left out; each has the word of its
/// verdict, `pass` alone in the colour of a pass, and a verdict that tyr does not know has none. It
/// links to the sections and to tyr's known issues, and to no address from the run.
/// <tyr-link type="verifies" target="5823107c-48c2-4a00-a398-883acb6ff23e"></tyr-link>
/// </tyr-item>
#[test]
fn the_page_says_what_the_markdown_says() {
    let mut r = failed();
    let html = page(&r);
    let md: String = (markdown(&r).lines().skip(1))
        .filter(|l| !l.starts_with("```"))
        .map(|l| format!("{l}\n"))
        .collect();
    assert_eq!(words(&md), words(&body(&html)));
    for part in [
        "<b>Verdict: <b class=\"err\">FAIL</b>.</b>",
        "<h3><code>wrong</code>: <b class=\"err\">fail</b></h3>",
        "<h3><code>no-git</code>: <b class=\"warn\">not run</b></h3>",
        "<h3><code>right</code>: <b class=\"ok\">pass</b></h3>",
        "<h3><code>new</code>: <b class=\"warn\">blessed</b></h3>",
        "<h3><code>ours</code>: <b class=\"warn\">not run</b></h3>",
        "<code>no-git</code></td><td><b class=\"warn\">not run</b></td>",
        "<code>right</code></td><td><b class=\"err\">fail</b></td>",
        "<del>-       &quot;line&quot;: 10,</del>\n<ins>+       &quot;line&quot;: 9,</ins>\n",
    ] {
        assert!(html.contains(part), "{part} in\n{html}");
    }
    let good = html.matches("class=\"ok\"").count();
    assert_eq!(good, html.matches("class=\"ok\">pass</b>").count());
    // A requirement and two cases.
    assert_eq!(good, 3);
    for address in html.split("href=\"").skip(1) {
        let address = address.split('"').next().unwrap();
        assert!(
            address.starts_with("#s.") || address == tyr_core::written::tree::KNOWN_ISSUES,
            "{address}"
        );
    }
    r.results.cases[3].verdict = "unheard of".into();
    assert!(page(&r).contains("<h3><code>wrong</code>: unheard of</h3>"));
    r.results.verdict = "pass".into();
    assert!(page(&r).contains("<b class=\"ok\">PASS</b>"));
}

/// <tyr-item id="d0d78d43-02f3-42d7-853a-bec410f67347" type="unittest">
/// Markup in the name of a case, a difference, a reason, a path and the system's version is text in
/// the self-test's page and starts no HTML in its Markdown, and neither holds a tag of tyr's.
/// <tyr-link type="verifies" target="ab94c9f6-adff-429c-bd06-31b46c26a437"></tyr-link>
/// <tyr-link type="verifies" target="5823107c-48c2-4a00-a398-883acb6ff23e"></tyr-link>
/// </tyr-item>
#[test]
fn markup_in_a_run_is_text() {
    let (html, md) = (page(&hostile()), markdown(&hostile()));
    assert!(
        !html.contains("<script") && !html.contains("<img"),
        "{html}"
    );
    assert!(!html.contains("href=\"java"));
    let text = body(&html);
    let script = "<script>alert(1)</script> & \"><img src=x onerror='a'> |";
    // A case's name, its difference three times, a reason, one of tyr's cases, and the binary,
    // the system and the folder.
    assert_eq!(text.matches(script).count(), 9, "{text}");
    assert!(text.contains(&format!("C:\\tyr{script}")), "{text}");
    // Outside of its blocks of code, quoted tags in one of HTML.
    let mut block = None;
    for (k, l) in md.lines().enumerate() {
        match block {
            Some(end) if l.trim_start().starts_with(end) => block = None,
            Some(_) => {}
            None if l.starts_with("```") => block = Some("```"),
            None if l.starts_with("<pre") => block = Some("</pre>"),
            None => assert!(
                !l.split('`').step_by(2).any(|t| t.contains("<script")),
                "{k}: {l}"
            ),
        }
    }
    assert!(block.is_none(), "{md}");
    for text in [&html, &md] {
        assert!(!tyr_core::written::no_tags::holds_tag(text));
    }
}

/// <tyr-item id="02804d03-4f3d-46ff-9de8-69ddb60b2d65" type="unittest">
/// The Markdown of the self-test's report holds the text of every known issue of the index as it
/// is written, but for a tag it quotes, and the page its words: none has markup that the report would change.
/// <tyr-link type="verifies" target="5a329f26-be7f-4500-bfe6-656ca9917729"></tyr-link>
/// </tyr-item>
#[test]
fn known_issues_are_told_as_written() {
    let index: super::super::Index = serde_json::from_str(super::super::embedded::INDEX).unwrap();
    let mut r = failed();
    r.results.known_issues = index.known_issues;
    let (md, html) = (markdown(&r), body(&page(&r)));
    for k in &r.results.known_issues {
        let text = k.text.trim_end();
        let written = tyr_core::written::no_tags::without_tags(text.to_string());
        assert!(
            md.contains(&format!("\n\n{written}\n\n")),
            "{}: {text}",
            k.key
        );
        assert!(
            !text.contains('\n'),
            "{}: paragraphs need blocks of their own",
            k.key
        );
        let said = words(&html).join(" ");
        assert!(said.contains(&words(text).join(" ")), "{}: {text}", k.key);
    }
}
