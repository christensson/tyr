//! The first lines of a report: what the check, the coverage, the run and the change come to,
//! and its last line.

use super::tree::*;
use super::{at_base, count, kept_line, outside_words};
use crate::api::check::shown::beside_strict;
use crate::api::events::words::{Doubts, outcome_counts, status_counts, without_result_short};
use crate::api::events::{Overall, TypeSection};
use crate::api::known_gaps;
use crate::api::report::{
    ChangeVerdict, CheckVerdict, EventTypeVerdict, EventsVerdict, ReportResult, Verdict,
};

/// The blocks above the report's sections.
pub(super) fn blocks(r: &ReportResult, v: &Verdict) -> Vec<Block> {
    let mut out = vec![Block::Verdict(first(r, v))];
    if let Some(e) = &v.events
        && (!e.open.is_empty() || e.without_events.is_some() || !e.untested.is_empty())
    {
        let listed = |t: &TypeSection| {
            !t.targets.is_empty() || t.through.iter().any(|x| !x.items.is_empty())
        };
        let below = (r.events.iter()).any(|e| e.types.iter().any(listed));
        out.push(Block::Para(strong(say("The run in short:"))));
        let mut entries = super::events::open(&e.open, below);
        let lines = e.without_events.iter().chain(&e.untested);
        entries.extend(lines.map(|l| data(l).into()));
        out.push(Block::List(entries));
    }
    if let Some(ch) = &v.change {
        change(&mut out, r, ch);
    }
    out
}

/// `words` under `label`, which a colon ends.
fn labelled(label: Line, words: Line) -> Labelled {
    Labelled {
        label,
        sign: ":",
        words,
    }
}

fn first(r: &ReportResult, v: &Verdict) -> Vec<Labelled> {
    let (c, cov) = (&v.check, &v.coverage);
    let strict = if c.strict { " --strict" } else { "" };
    let mut out: Vec<Labelled> = only_said(&r.scope).into_iter().collect();
    out.push(labelled(say(format!("Check{strict}")), check_said(c)));
    let mut l = say(format!(
        "{} of {} met, {}{}",
        cov.met,
        count(cov.rules, "rule"),
        count(cov.gaps, "missing link"),
        known_gaps::of_missing(cov.gaps, cov.known_gaps)
    ));
    for (n, what, said) in [
        (cov.no_items, "rule", " with no items yet"),
        (cov.none_needed, "rule", " no item needs"),
        (cov.excepted, "item", " excepted"),
        (cov.not_checked, "rule", " not checked"),
    ] {
        if n > 0 {
            l = l.say(format!(", {}{said}", count(n, what)));
        }
    }
    for line in cov.doubts.lines() {
        l = l.say(", ").strong(data(&line));
    }
    out.push(labelled(say("Coverage"), l));
    if !v.decided.is_empty() {
        out.push(labelled(say("Decided"), decided_said(&v.decided)));
    }
    if let (Some(sus), Some(un)) = (v.suspect, v.unreviewed) {
        let sus = count(sus, "link");
        let words = say(format!("{sus} suspect, {un} unreviewed"));
        out.push(labelled(say("Review"), words));
    }
    if v.events_not_given {
        out.push(labelled(say("Events"), say("none given")));
    }
    if let Some(e) = &v.events {
        let mut l = events_said(e, "none found");
        if let Some(made) = &e.made {
            l = l.say(", ").data(made);
        }
        out.push(labelled(say(format!("Events{strict}")), l));
        out.extend((e.types.iter()).map(|t| labelled(data(&t.label), type_said(t))));
    }
    out
}

/// The outcomes of an event type's targets, and the statuses through each link.
fn type_said(t: &EventTypeVerdict) -> Line {
    let mut out = match outcome_counts(&t.outcomes, t.pass_outdated) {
        none if none.is_empty() => say(count(t.targets, "target")),
        outcomes => say(outcomes),
    };
    if let Some(none) = without_result_short(t) {
        out = out.say(", ").data(&none);
    }
    for (link, per) in &t.through {
        let st: Vec<String> = (status_counts(per, Doubts::of(t, link)).into_iter())
            .map(|(_, said)| said)
            .collect();
        let st = match st.is_empty() {
            true => "none".to_string(),
            false => st.join(", "),
        };
        out = out.say("; through ").data(link).say(format!(": {st}"));
    }
    out
}

/// What a change comes to, beside what the head does.
fn change(out: &mut Vec<Block>, r: &ReportResult, ch: &ChangeVerdict) {
    let mut parts = Vec::new();
    if ch.compared {
        parts.push(say(format!(
            "findings {} introduced, {} closed{}{}",
            ch.findings_introduced,
            ch.findings_closed,
            not_asked(ch.findings_no_longer_asked),
            accepted(ch.findings_accepted)
        )));
        parts.push(say(format!(
            "gaps {} introduced, {} closed{}{}{}",
            ch.gaps_introduced,
            ch.gaps_closed,
            not_asked(ch.gaps_no_longer_asked),
            excepted(ch.gaps_now_excepted),
            accepted(ch.gaps_accepted)
        )));
    } else {
        parts.push(say("findings and gaps not compared"));
    }
    parts.push(say(format!(
        "{} made suspect",
        count(ch.made_suspect, "link")
    )));
    let after: Vec<String> = (ch.reviews_after.iter())
        .map(|(after, n)| after.count(*n))
        .collect();
    let after = match after.is_empty() {
        true => String::new(),
        false => format!(" ({})", after.join(", ")),
    };
    parts.push(say(format!(
        "{} done{after}",
        count(ch.reviews_done, "review")
    )));
    if ch.reviews_removed > 0 {
        let n = count(ch.reviews_removed, "review");
        parts.push(strong(say(format!("{n} removed"))));
    }
    if ch.model_changed {
        parts.push(strong(say(ch.model_what)));
    }
    if ch.inputs_changed {
        parts.push(strong(say("inputs changed")));
    }
    if !ch.inputs_unknown.is_empty() {
        let of = Line::join(ch.inputs_unknown.iter().map(code), ", ");
        parts.push(strong(say("not known: what changed in ").and(of)));
    }
    let all = Line::join(parts, " · ");
    let mut put = |label: Line, words: Line| {
        out.push(Block::Verdict(vec![labelled(label, words)]));
    };
    put(say("The change"), all);
    // Said too when nothing did: silence would read as if nobody had looked.
    let none = match r.scope.is_empty() {
        true => "no file with items or events changed in the project's folder",
        false => "no file with items or events changed under the paths given",
    };
    let outside = (ch.outside.as_ref()).map_or(say(none), outside_words);
    put(say("Outside of items"), outside);
    for d in ch.decided.iter().filter(|d| !d.all_the_same()) {
        let decided = say("Decided at ").and(at_base(r.base.as_ref()));
        put(decided, data(&d.item_type).say(" ").data(&d.words()));
    }
    if ch.reviews_kept > 0 {
        let first = Line::join(ch.first_kept.iter().map(|k| kept(k)), ", ");
        let more = match ch.reviews_kept > ch.first_kept.len() {
            true => ", …",
            false => "",
        };
        let kept = kept_line(ch.reviews_kept, r.base.as_ref());
        out.push(Block::Para(kept.say(": ").and(first).say(more)));
    }
}

/// A review that stands, from its words `ITEM → TARGET (what changed)`: its two names and the rest.
fn kept(words: &str) -> Line {
    let parts =
        (words.split_once(" → ")).and_then(|(from, rest)| Some((from, rest.rsplit_once(" (")?)));
    match parts {
        Some((from, (to, why))) => item(from).say(" → ").and(item(to)).say(" (").data(why),
        None => data(words),
    }
}

/// `(2 errors, 1 warning)`.
fn problems(errors: usize, warnings: usize) -> String {
    format!(
        "({}, {})",
        count(errors, "error"),
        count(warnings, "warning")
    )
}

fn overall(c: &CheckVerdict) -> Overall {
    if c.ok { Overall::Ok } else { Overall::Failed }
}

/// The check's verdict, in the words of the report's first and last line.
fn check_said(c: &CheckVerdict) -> Line {
    Line::default().status(overall(c)).say(format!(
        " ({}, {}{})",
        count(c.errors, "error"),
        count(c.warnings, "warning"),
        beside_problems(c)
    ))
}

/// What stands beside the check's errors and warnings and is neither.
fn beside_problems(c: &CheckVerdict) -> String {
    let known = match c.known_gaps {
        0 => String::new(),
        n => format!(", {}", known_gaps::counted(n)),
    };
    known + &beside_strict(c.only_strict)
}

/// `, 2 accepted`: what a change put on the list of known gaps, beside what it closed; nothing
/// for none.
pub(super) fn accepted(n: usize) -> String {
    match n {
        0 => String::new(),
        n => format!(", {n} accepted"),
    }
}

/// `, 1 excepted now`: missing links that an exception excuses, beside what a change closed.
pub(super) fn excepted(n: usize) -> String {
    match n {
        0 => String::new(),
        n => format!(", {n} excepted now"),
    }
}

/// `, 1 no longer asked for`: what is gone and nobody repaired, beside what a change closed.
pub(super) fn not_asked(n: usize) -> String {
    match n {
        0 => String::new(),
        n => format!(", {n} no longer asked for"),
    }
}

/// How many items are decided, in the report's first line: at most three of the fields counted.
fn decided_said(all: &[String]) -> Line {
    const SHOWN: usize = 3;
    let said = data(&all[..all.len().min(SHOWN)].join(", "));
    match all.len().saturating_sub(SHOWN) {
        0 => said,
        n => said.say(format!(" and {n} more")),
    }
}

/// The run's verdict, in the words of the report's first line and, but for a run without
/// events, which is `none` there, its last.
fn events_said(e: &EventsVerdict, none: &str) -> Line {
    let problems = problems(e.errors, e.warnings);
    if e.events > 0 || e.errors > 0 {
        return (Line::default().status(e.overall)).say(format!(" {problems}"));
    }
    // What was found says it all, but for a warning.
    let mut said = match e.overall {
        Overall::Failed => Line::default().status(e.overall).say(": "),
        _ => Line::default(),
    };
    said = said.say(format!("{none} in {}", count(e.files, "file")));
    match e.warnings {
        0 => said,
        _ => said.say(format!(" {problems}")),
    }
}

/// The paths a report is limited to, before its verdict: at most three, all are in the
/// manifest. Nothing for a report of the whole project.
fn only_said(scope: &[String]) -> Option<Labelled> {
    const SHOWN: usize = 3;
    if scope.is_empty() {
        return None;
    }
    let shown = Line::join(scope.iter().take(SHOWN).map(code), ", ");
    let more = match scope.len().saturating_sub(SHOWN) {
        0 => String::new(),
        n => format!(" and {n} more"),
    };
    Some(Labelled {
        label: say("Only"),
        sign: "",
        words: shown.say(more),
    })
}

/// The report's last line: the check's verdict, and with a run's events the worst of both,
/// then each.
pub(super) fn last_line(v: &Verdict) -> Line {
    let c = &v.check;
    let Some(e) = &v.events else {
        return Line::default().status(overall(c)).say(format!(
            ": {}, {}{}",
            count(c.errors, "error"),
            count(c.warnings, "warning"),
            beside_problems(c)
        ));
    };
    let strict = if c.strict { " --strict" } else { "" };
    let run = match e.overall {
        Overall::NoEvents => events_said(e, "no events"),
        _ => say(format!("events{strict} ")).and(events_said(e, "none found")),
    };
    (Line::default().status(overall(c).min(e.overall)))
        .say(format!(": check{strict} "))
        .and(check_said(c))
        .say("; ")
        .and(run)
}
