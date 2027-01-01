//! Eight Markdown reports compared byte for byte with the files in `report/written/`: a change
//! of how a report is made shows here as a diff to read. `TYR_BLESS=1` writes them anew.

use super::*;

/// The brake example and its customer's requirements in one repository, committed once; false
/// without git.
fn in_one_repository(d: &Example) -> bool {
    let (p, top) = (d.path(), d.top());
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    if !git(top, &["init", "-q"]) {
        eprintln!("git is not installed: skipped");
        return false;
    }
    assert!(git(top, &["add", "-A"]) && git(top, &["commit", "-q", "-m", "First"]));
    true
}

/// What the change report is of: each kind of change, and names and texts that hold what
/// Markdown and HTML would read as markup.
fn changed(d: &Example) {
    let p = d.path();
    let sw = "requirements/software/brake-sw.md";
    let sys = "requirements/system/brake.md";
    // A text with a list, a table, a code block and a note of its own.
    replace(p, sw, "within 10 ms[^budget]", "within 8 <ms> & *no* more");
    replace(p, sw, "sensor ISR -> filter", "sensor ISR -> median");
    replace(p, sw, "| filter | 3 |", "| filter | 2 |");
    replace(p, sw, "latency_ms=\"10\"", "latency_ms=\"8\"");
    replace(
        p,
        sw,
        "### Brake light output",
        "### Brake <b>light</b> | `on_off` *out*put",
    );
    replace(p, sys, "- while the pedal is pressed;", "- while pressed;");
    replace(p, sys, "ISO 26262 functional", "ISO `26262` | functional");
    replace(p, sys, "status=\"review\"", "status=\"approved\"");
    // A new link to another project's item; one within the project is below.
    let to = |id: &str| format!("satisfies\" target=\"{id}\" project=\"tyr/brake-customer-reqs\"");
    let (old, new) = (
        to("bb96ba9b-8eb4-426b-8120-42d1808688eb"),
        to("b87445d4-eba1-4e39-88c0-7eb57441c04c"),
    );
    let both = format!("{new}/>\n<tyr-link type=\"{old}");
    replace(p, sys, &old, &both);
    // An item gone, one new without a test, and a link whose target is another.
    let text = read(p, sw);
    let at = text.rfind("```xml tyr\n<tyr-item").unwrap();
    let new = concat!(
        "```xml tyr\n",
        "<tyr-item id=\"c0ffee00-0000-4000-8000-000000000001\" type=\"sw_req\" asil=\"QM\">\n",
        "```\n\n### Fade & <i>wear</i>\n\nThe software shall report a worn pad.\n\n",
        "1. once a day\n2. > to the | driver\n\n```xml tyr\n",
        "<tyr-field name=\"key\">SW-BRK-3</tyr-field>\n",
        "<tyr-link type=\"refines\" target=\"7712bd70-d5e9-4d9f-92a2-e1c40e5490e6\"/>\n",
        "</tyr-item>\n```\n",
    );
    std::fs::write(path(p, sw), format!("{}{new}", &text[..at])).unwrap();
    replace(
        p,
        "tests/test_light.py",
        "assert True",
        "assert light() == 1",
    );
    replace(p, "src/lib.rs", "pressure\n}", "pressure / 2\n}");
    // A file is told of for the events it holds.
    let event = "<tyr-event target=\"T-1\" status=\"passed\"/>\n";
    std::fs::write(p.join("src").join("new & old.c"), event).unwrap();
    // The model asks for less, and the customer for more.
    replace(
        p,
        "tyr-model.yaml",
        "require_incoming: true      # every requirement",
        "require_incoming: warn      # every requirement",
    );
    let customer = std::fs::read_dir(d.top().join("brake-customer-reqs").join("requirements"));
    let file = customer.unwrap().next().unwrap().unwrap().path();
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, text.replacen("150 ms", "120 ms", 1)).unwrap();
    assert!(git(d.top(), &["add", "-N", "."]));
}

/// The report with `args`, without what differs between two builds, two clones and two days: the
/// version of tyr, the commit, its day and the digest over them.
fn written(d: &Example, args: &[&str]) -> String {
    let r = tyr(d.path(), &[&["report"], args].concat());
    assert!(r.stdout.starts_with("<!-- tyr-report -->"), "{}", r.stderr);
    let commit = git_out(d.top(), &["rev-parse", "HEAD"]);
    let mut text = r.stdout;
    for (n, name) in [
        (commit.len(), "the-commit"),
        (12, "commit-in-12"),
        (8, "commit-8"),
    ] {
        text = text.replace(&commit[..n], name);
    }
    let day = git_out(d.top(), &["show", "-s", "--format=%cs", "HEAD"]);
    text = text.replace(&format!("commit-8 of {day}"), "commit-8 of the-day");
    (text.lines())
        .map(|l| {
            let l = match l.split_once("<!-- sha256 ") {
                Some((_, said)) => format!("<!-- sha256 DIGEST{}", &said[64..]),
                None if l.starts_with("| tyr | ") => "| tyr | VERSION |".to_string(),
                None => l.to_string(),
            };
            l + "\n"
        })
        .collect()
}

/// <tyr-item id="29298972-ca44-4c93-b659-afcb28202b23" type="integrationtest">
/// Eight Markdown reports are the files kept with the test, byte for byte: a baseline, one
/// cut and one of the numbers only, a run's results with a chosen field and counts, a change
/// in both kinds of marks with a new link to another project's item beside one within the project, a baseline since a version, and one with known gaps; of a project
/// whose titles, fields and texts hold what Markdown and HTML would read as markup.
/// <tyr-link type="verifies" target="14f064d0-edc7-499f-8e5d-2731fce958be"></tyr-link>
/// </tyr-item>
#[test]
fn eight_reports_are_as_kept() {
    let d = example();
    if !in_one_repository(&d) {
        return;
    }
    changed(&d);
    let run = [
        "--events",
        "test-results/hil.xml",
        "--events",
        "test-results/run.log",
    ];
    let fields = ["--field", "asil", "--field", "status", "--group-by", "asil"];
    let with_fields = [&run[..], &fields[..]].concat();
    let mut reports = vec![
        ("baseline", written(&d, &["--strict"])),
        (
            "limit",
            written(&d, &[&run[..], &["--limit", "1"]].concat()),
        ),
        ("summary", written(&d, &[&run[..], &["--summary"]].concat())),
        ("run", written(&d, &with_fields)),
        ("change", written(&d, &["--base", "HEAD"])),
        (
            "change-markdown",
            written(
                &d,
                &["--base", "HEAD", "--diff-marks", "markdown", "--limit", "2"],
            ),
        ),
        ("since", written(&d, &["--since", "HEAD"])),
    ];
    let known = tyr(
        d.path(),
        &[
            "known-gaps",
            "--add",
            "--rule",
            "verifies",
            "--reason",
            "No <bench> | yet.",
        ],
    );
    assert_eq!(known.code, 0, "{}{}", known.stdout, known.stderr);
    reports.push(("known-gaps", written(&d, &["--base", "HEAD"])));

    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/cli/report/written");
    for (name, text) in reports {
        let file = dir.join(format!("{name}.md"));
        if std::env::var_os("TYR_BLESS").is_some() {
            std::fs::write(&file, &text).unwrap();
            continue;
        }
        let kept = std::fs::read_to_string(&file).unwrap_or_default();
        let differs = (kept.lines().zip(text.lines()).enumerate()).find(|(_, (a, b))| a != b);
        assert!(
            kept == text,
            "{name}.md is not as kept (`TYR_BLESS=1` writes it anew), first at {differs:?}"
        );
    }
}
