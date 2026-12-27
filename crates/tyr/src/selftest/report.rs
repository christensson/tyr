//! The self-test's report in Markdown: what ran, the verdict, each classified use with its
//! requirements and their cases, the known issues of its version, and every case with what
//! it shows.

use tyr_core::formats::title_as_markdown;

use super::{CaseResult, Report};

/// The report's head: what ran where, and the verdict.
pub(super) fn head(r: &Report) -> String {
    let (res, run) = (&r.results, &r.run);
    let tyr = crate::cli::version_text(&res.tyr, res.build.as_deref());
    let system = match &run.system_version {
        Some(v) => format!("{} ({v})", run.system),
        None => run.system.clone(),
    };
    let cases = res.passed + res.failed + res.not_run;
    let mut out = String::from("# tyr self-test report\n\n");
    out += &format!("- tyr {tyr}, {}\n", res.target);
    out += &format!(
        "- binary `{}`, sha256 `{}`\n",
        run.binary, res.binary_sha256
    );
    out += &format!(
        "- cases sha256 `{}` ({cases} cases and a control), index sha256 `{}`\n",
        res.cases_sha256, res.index_sha256
    );
    out += &format!(
        "- run {} on {system}, {} s, {} processes\n\n",
        run.date, run.seconds, run.processes
    );
    out += &format!("{}\n\n", verdict(r));
    out += &format!("Results sha256: `{}`\n", r.results_sha256);
    out
}

/// The verdict in a paragraph.
fn verdict(r: &Report) -> String {
    let res = &r.results;
    let ran = res.passed + res.failed;
    let mut parts = Vec::new();
    parts.push(match res.control.noticed {
        true => "the control was noticed".to_string(),
        false => "the control was NOT noticed: this run cannot tell a wrong report from a \
                  right one, and proves nothing"
            .to_string(),
    });
    parts.push(match res.failed {
        0 => format!(
            "{} of {ran} cases passed, each twice with the same report",
            res.passed
        ),
        n => {
            let failed: Vec<String> = (res.cases.iter())
                .filter(|c| c.verdict == "fail" && c.case != super::EVERY_CASE)
                .map(|c| format!("`{}`", c.case))
                .collect();
            format!("{n} of {ran} cases failed: {}", failed.join(", "))
        }
    });
    if res.not_run > 0 {
        parts.push(format!(
            "{} not run on this system (listed below)",
            res.not_run
        ));
    }
    if !res.team_cases.is_empty() {
        let count = |v: &str| res.team_cases.iter().filter(|c| c.verdict == v).count();
        let mut team = format!(
            "your {} cases: {} passed",
            res.team_cases.len(),
            count("pass")
        );
        if count("fail") > 0 {
            team += &format!(", {} failed", count("fail"));
        }
        if count("blessed") > 0 {
            team += &format!(
                ", {} got their expected report written (blessed: run again without --bless to check them)",
                count("blessed")
            );
        }
        parts.push(team);
        let errors: Vec<String> = (res.team_cases.iter())
            .filter(|c| c.expects_error)
            .map(|c| format!("`{}`", c.case))
            .collect();
        if !errors.is_empty() {
            parts.push(format!(
                "{} of your cases expect{} an error: {}",
                errors.len(),
                if errors.len() == 1 { "s" } else { "" },
                errors.join(", ")
            ));
        }
    }
    let open: Vec<String> = (res.uses.iter())
        .flat_map(|u| &u.requirements)
        .filter(|q| q.verdict != "pass")
        .map(|q| format!("{} ({})", q.key, q.verdict))
        .collect();
    parts.push(match open.is_empty() {
        true => "every classified requirement has a passing case".to_string(),
        false => format!("requirements without a passing case: {}", open.join(", ")),
    });
    let word = match res.verdict.as_str() {
        "pass" => "PASS",
        _ => "FAIL",
    };
    format!("**Verdict: {word}.** {}.", capitalised(&parts.join("; ")))
}

fn capitalised(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

/// Text for a table cell: `|` escaped, on one line.
fn cell(s: &str) -> String {
    s.replace('|', "\\|").replace('\n', " ")
}

/// The whole report.
pub(super) fn markdown(r: &Report) -> String {
    let res = &r.results;
    let mut out = head(r);
    {
        let mut parts = vec![
            "## The control".to_string(),
            "Its expected report is wrong on purpose (line 10 for 9): the run must find that \
             one line, and nothing else."
                .to_string(),
        ];
        parts.extend(differences(&res.control.differences));
        out += &format!("\n{}\n", parts.join("\n\n"));
    }
    for u in &res.uses {
        out += &format!(
            "\n## {}\n\n| Requirement | Cases | Verdict |\n|---|---|---|\n",
            u.name
        );
        for q in &u.requirements {
            let cases: Vec<String> = q.cases.iter().map(|c| format!("`{c}`")).collect();
            out += &format!(
                "| {} {} | {} | {} |\n",
                q.key,
                cell(&title_as_markdown(&q.title)),
                cases.join(", "),
                q.verdict
            );
        }
    }
    let not_run: Vec<&CaseResult> = (res.cases.iter())
        .filter(|c| c.verdict == "not run")
        .collect();
    if !not_run.is_empty() {
        out += "\n## Not run on this system\n\n";
        for c in not_run {
            out += &format!(
                "- `{}`: {}\n",
                c.case,
                c.reason.as_deref().unwrap_or_default()
            );
        }
    }
    if !res.team_cases.is_empty() {
        out += "\n## Team cases\n";
        if let Some(dir) = &r.run.team_cases {
            out += &format!("\nFrom `{dir}`.\n");
        }
        out += &cases(&res.team_cases);
    }
    out += &known_issues(r);
    out += concat!(
        "\n## Cases\n\n",
        "Each case's description (its fault, near miss, expected report and the malfunction ",
        "it would reveal) is its item in `validation/cases.md` at this version's tag (in a ",
        "release, its validation bundle); `validation/index.json`, whose SHA-256 is above, ",
        "gives each item's hash. ",
        "A difference shows the expected lines with `-`, those given with `+`.\n",
    );
    out += &cases(&res.cases);
    out
}

/// The known issues of this version, as known when it was built, and where the current
/// list is.
fn known_issues(r: &Report) -> String {
    let res = &r.results;
    let mut out = format!(
        "\n## Known issues of tyr {}, as known when it was built\n",
        res.tyr
    );
    if res.known_issues.is_empty() {
        out += "\nNone.\n";
    }
    for k in &res.known_issues {
        let mut about = format!(
            "A {} of {}, since {}",
            k.kind,
            k.uses.join(", "),
            k.found_in
        );
        if let Some(fixed) = &k.fixed_in {
            about += &format!(", fixed in {fixed}");
        }
        if !k.affects.is_empty() {
            about += &format!("; affects {}", k.affects.join(", "));
        }
        if let Some(issue) = &k.issue {
            about += &format!("; {issue}");
        }
        out += &format!(
            "\n### {}: {}\n\n{about}.\n\n{}\n",
            k.key,
            title_as_markdown(&k.title),
            k.text.trim_end()
        );
    }
    out += &format!(
        "\nIssues found after this build are added to the current list: {}\n",
        res.known_issues_list
    );
    out
}

/// Each case with its verdict, title, requirements and differences.
fn cases(list: &[CaseResult]) -> String {
    let mut out = String::new();
    for c in list {
        let mut parts = vec![format!("### `{}`: {}", c.case, c.verdict)];
        if !c.title.is_empty() {
            parts.push(format!("**{}**", title_as_markdown(&c.title)));
        }
        if !c.verifies.is_empty() {
            parts.push(format!("Verifies {}.", c.verifies.join(", ")));
        }
        parts.extend(differences(&c.differences));
        out += &format!("\n{}\n", parts.join("\n\n"));
    }
    out
}

/// What differed, as paragraphs: the report's name, and the lines in a `diff` block.
fn differences(list: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for d in list {
        let (first, rest) = d.split_once('\n').unwrap_or((d, ""));
        out.push(first.to_string());
        if !rest.is_empty() {
            out.push(format!("```diff\n{}\n```", rest.trim_end()));
        }
    }
    out
}
