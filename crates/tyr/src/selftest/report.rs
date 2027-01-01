//! The self-test's report: what ran, the verdict, each classified use with its requirements and
//! their cases, the known issues of its version, and every case with what it shows. It is a tree
//! of blocks, as `tyr report`'s is, which the core's writers turn into Markdown or a page
//! (ADR 0074).
//!
//! The dangerous error is a case that failed or did not run and reads as passed: a verdict's
//! colour comes from its word alone ([`word`]), and every case is listed whatever it is.

use std::collections::BTreeSet;

use tyr_core::diff::Op;
use tyr_core::written::tree::{
    self, Block, Inline, Line, Section, State, Table, code, say, strong,
};
use tyr_core::written::{html, markdown};

use super::{CaseResult, NotTested, Report, Results};
use crate::render::plural;

/// What the verdict says nothing of, with its reason, and what that is by name: the
/// requirements of which no case ran, and a team's cases that did not.
pub(super) fn not_tested(res: &Results) -> Option<String> {
    let team: Vec<&CaseResult> = (res.team_cases.iter())
        .filter(|c| c.verdict == "not run")
        .collect();
    let mut what = Vec::new();
    match keys(&res.not_tested).count() {
        0 => {}
        n => what.push(format!("{n} requirement{} not tested", plural(n))),
    }
    if !team.is_empty() {
        what.push(format!("{} of your cases not run", team.len()));
    }
    if what.is_empty() {
        return None;
    }
    let mut reasons: Vec<&str> = Vec::new();
    let all = (res.not_tested.iter().map(|n| n.reason.as_str()))
        .chain(team.iter().filter_map(|c| c.reason.as_deref()));
    for r in all {
        if !reasons.contains(&r) {
            reasons.push(r);
        }
    }
    let verdict = match res.verdict.as_str() {
        "pass" => "passed, but",
        _ => "failed, and",
    };
    let mut out = format!("{verdict} {}: {}\n", what.join(" and "), reasons.join("; "));
    for n in &res.not_tested {
        let why = match res.not_tested.len() {
            1 => String::new(),
            _ => format!(" ({})", n.reason),
        };
        out += &format!("not tested: {}{why}\n", n.requirements.join(", "));
    }
    if !team.is_empty() {
        let names: Vec<String> = team.iter().map(|c| format!("`{}`", c.case)).collect();
        out += &format!("not run: {}\n", names.join(", "));
    }
    Some(out.trim_end().to_string())
}

fn keys(list: &[NotTested]) -> impl Iterator<Item = &str> {
    list.iter()
        .flat_map(|n| n.requirements.iter().map(String::as_str))
}

/// The whole report as Markdown.
pub(super) fn markdown(r: &Report) -> String {
    let all = head_blocks(r).into_iter().chain(sections(r));
    markdown::document(&of(all.collect()))
}

/// The report's head as Markdown: what ran where, and the verdict.
pub(super) fn head(r: &Report) -> String {
    markdown::document(&of(head_blocks(r)))
}

/// The whole report as one page of HTML, which needs no other file.
pub(super) fn page(r: &Report) -> String {
    let all = head_blocks(r).into_iter().chain(sections(r));
    html::page(&of(all.collect()))
}

fn of(blocks: Vec<Block>) -> tree::Report {
    let title = "tyr self-test report".to_string();
    tree::Report {
        page_title: title.clone(),
        title,
        shared: BTreeSet::new(),
        blocks,
        last: None,
    }
}

fn section(title: String, body: Vec<Block>) -> Block {
    Block::Section(Section {
        folded: false,
        title: say(title),
        count: Line::default(),
        body,
    })
}

/// A sentence whose code stands between backticks; as it is where one of them has no other, as
/// in the words of another program.
fn prose(t: &str) -> Line {
    match t.matches('`').count() % 2 {
        0 => Line::default().sentence(t),
        _ => Line::default().said(t),
    }
}

/// A verdict as the status it is; a word that is none of them as text, which claims nothing.
fn word(verdict: &str) -> Line {
    let (word, state) = match verdict {
        "pass" => ("pass", State::Good),
        "fail" => ("fail", State::Bad),
        "not run" => ("not run", State::Open),
        "blessed" => ("blessed", State::Open),
        other => return say(other),
    };
    Line(vec![Inline::Status(word, state)])
}

/// The names of items or cases, each as `one` writes it.
fn names(all: &[String], one: impl Fn(&str) -> Line) -> Line {
    Line::join(all.iter().map(|n| one(n)), ", ")
}

fn item(key: &str) -> Line {
    Line::default().item(key)
}

fn head_blocks(r: &Report) -> Vec<Block> {
    let (res, run) = (&r.results, &r.run);
    let tyr = crate::cli::version_text(&res.tyr, res.build.as_deref());
    let system = match &run.system_version {
        Some(v) => format!("{} ({v})", run.system),
        None => run.system.clone(),
    };
    let cases = res.passed + res.failed + res.not_run;
    let mut out = Vec::new();
    // Before anything else: a pass is not the whole answer then.
    if let Some(note) = not_tested(res) {
        let (first, rest) = note.split_once('\n').unwrap_or((&note, ""));
        out.push(Block::Para(strong(prose(&format!(
            "{}.",
            capitalised(first)
        )))));
        if !rest.is_empty() {
            let lines = rest.lines().map(|l| prose(&capitalised(l)).into());
            out.push(Block::List(lines.collect()));
        }
    }
    let ran = [
        say(format!("tyr {tyr}, {}", res.target)),
        say("binary ")
            .code(&run.binary)
            .say(", sha256 ")
            .code(&res.binary_sha256),
        say("cases sha256 ")
            .code(&res.cases_sha256)
            .say(format!(" ({cases} cases and a control), index sha256 "))
            .code(&res.index_sha256),
        Line::default().said(format!(
            "run {} on {system}, {} s, {} processes",
            run.date, run.seconds, run.processes
        )),
    ];
    out.push(Block::List(ran.into_iter().map(Into::into).collect()));
    out.push(Block::Para(verdict(r)));
    out.push(Block::Para(say("Results sha256: ").code(&r.results_sha256)));
    out
}

/// The verdict in a paragraph.
fn verdict(r: &Report) -> Line {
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
        if count("not run") > 0 {
            team += &format!(", {} not run", count("not run"));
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
    let mut failed: Vec<&str> = Vec::new();
    for q in res.uses.iter().flat_map(|u| &u.requirements) {
        if q.verdict == "fail" && !failed.contains(&q.key.as_str()) {
            failed.push(&q.key);
        }
    }
    if !failed.is_empty() {
        parts.push(format!(
            "requirements with a failed case: {}",
            failed.join(", ")
        ));
    }
    match keys(&res.not_tested).count() {
        0 if failed.is_empty() => {
            parts.push("every classified requirement has a passing case".to_string());
        }
        0 => {}
        n => parts.push(format!(
            "{n} requirement{} not tested (named above)",
            plural(n)
        )),
    }
    let partly: Vec<&str> = keys(&res.partly_tested).collect();
    if !partly.is_empty() {
        parts.push(format!(
            "requirements tested only by the cases that ran here: {}",
            partly.join(", ")
        ));
    }
    let word = match res.verdict.as_str() {
        "pass" => Inline::Status("PASS", State::Good),
        _ => Inline::Status("FAIL", State::Bad),
    };
    let mut out = strong(say("Verdict: ").status(word).say(".")).say(" ");
    out += prose(&format!("{}.", capitalised(&parts.join("; "))));
    out
}

fn capitalised(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

/// What follows the head, a section each.
fn sections(r: &Report) -> Vec<Block> {
    let res = &r.results;
    let mut control = vec![Block::Para(say(
        "Its expected report is wrong on purpose (line 10 for 9): the run must find that one \
         line, and nothing else.",
    ))];
    control.extend(differences(&res.control.differences));
    let mut out = vec![section("The control".into(), control)];
    for u in &res.uses {
        let rows = (u.requirements.iter()).map(|q| {
            let name = item(&q.key).say(" ").title(&q.title);
            vec![name, names(&q.cases, |c| code(c)), word(&q.verdict)]
        });
        let table = Table::new(["Requirement", "Cases", "Verdict"], rows.collect());
        out.push(section(u.name.clone(), vec![Block::Table(table)]));
    }
    let not_run: Vec<tree::Entry> = (res.cases.iter())
        .filter(|c| c.verdict == "not run")
        .map(|c| {
            let mut line = code(&c.case).say(": ");
            line += prose(c.reason.as_deref().unwrap_or_default());
            line.into()
        })
        .collect();
    if !not_run.is_empty() {
        out.push(section(
            "Not run on this system".into(),
            vec![Block::List(not_run)],
        ));
    }
    if !res.team_cases.is_empty() {
        let from =
            (r.run.team_cases.iter()).map(|dir| Block::Para(say("From ").code(dir).say(".")));
        let body = from.chain(cases(&res.team_cases)).collect();
        out.push(section("Team cases".into(), body));
    }
    out.push(known_issues(r));
    let mut all = vec![Block::Para(prose(
        "Each case's description (its fault, near miss, expected report and the malfunction it \
         would reveal) is its item in `validation/cases.md` at this version's tag (in a \
         release, its validation bundle); `validation/index.json`, whose SHA-256 is above, \
         gives each item's hash. A difference shows the expected lines with `-`, those given \
         with `+`.",
    ))];
    all.extend(cases(&res.cases));
    out.push(section("Cases".into(), all));
    out
}

/// The known issues of this version, as known when it was built, and where the current
/// list is.
fn known_issues(r: &Report) -> Block {
    let res = &r.results;
    let mut body = Vec::new();
    if res.known_issues.is_empty() {
        body.push(Block::Para(say("None.")));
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
        let heading = item(&k.key).say(": ").title(&k.title);
        body.push(Block::Heading(3, heading));
        body.push(Block::Para(prose(&format!("{about}."))));
        body.push(Block::Para(prose(k.text.trim_end())));
    }
    let list = say("Issues found after this build are added to the current list: ");
    body.push(Block::Para(list.status(Inline::KnownIssues)));
    let title = format!(
        "Known issues of tyr {}, as known when it was built",
        res.tyr
    );
    section(title, body)
}

/// Each case with its verdict, title, requirements and differences.
fn cases(list: &[CaseResult]) -> Vec<Block> {
    let mut out = Vec::new();
    for c in list {
        let mut heading = code(&c.case).say(": ");
        heading += word(&c.verdict);
        out.push(Block::Heading(3, heading));
        if !c.title.is_empty() {
            out.push(Block::Para(strong(Line::default().title(&c.title))));
        }
        if !c.verifies.is_empty() {
            let mut line = say("Verifies ");
            line += names(&c.verifies, item);
            out.push(Block::Para(line.say(".")));
        }
        out.extend(differences(&c.differences));
    }
    out
}

/// What differed: the report's name as a paragraph, and the lines below it.
fn differences(list: &[String]) -> Vec<Block> {
    let mut out = Vec::new();
    for d in list {
        let (first, rest) = d.split_once('\n').unwrap_or((d, ""));
        out.push(Block::Para(prose(first)));
        if !rest.is_empty() {
            let lines = rest.trim_end().split('\n').map(|l| {
                let op = match l.as_bytes().first() {
                    Some(b'-') => Op::Delete,
                    Some(b'+') => Op::Insert,
                    _ => Op::Equal,
                };
                (op, l.to_string())
            });
            out.push(Block::Diff(lines.collect()));
        }
    }
    out
}

#[cfg(test)]
mod tests;
