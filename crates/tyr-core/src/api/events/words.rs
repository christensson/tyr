//! What a run says of a target or an item in words, the same in every front end.

use std::collections::{BTreeMap, HashMap};

use super::{
    EventRow, EventsResult, Linking, Made, OpenRow, Overall, ScopeRule, SourceRow, Status,
    TargetRow, TypeSection, Verdict, letter,
};
use crate::api::report::{EventTypeVerdict, VersionInfo};
use crate::api::{ItemSummary, name_word};

/// How many there are of each outcome or status.
pub type Counts<K> = BTreeMap<K, usize>;

/// "1 file", "2 files".
pub fn count_of(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

/// That `other` of a run's `all` sources name another commit than the project's; `None` when
/// none does.
pub fn made_elsewhere(other: usize, all: usize) -> Option<String> {
    (other > 0).then(|| match all {
        1 => "made on another commit".to_string(),
        n => format!("{other} of {n} sources made on another commit"),
    })
}

impl Status {
    /// As the line that says how far a project is writes it: beside a count of requirements
    /// "none" would read as a number.
    pub fn of_a_project(self) -> &'static str {
        match self {
            Status::None => "not run",
            s => s.word(),
        }
    }
}

/// What stands at a pass over a link that has none.
pub const NO_REVIEW: &str = "no review recorded";

/// Of items that pass, how many do so over a link that may be doubted.
#[derive(Debug, Clone, Copy, Default)]
pub struct Doubts {
    /// With no review recorded.
    pub unreviewed: usize,
    /// Of the others: younger than the run.
    pub younger: usize,
}

impl Doubts {
    /// Of the items through `link`.
    pub fn of(t: &EventTypeVerdict, link: &str) -> Doubts {
        let n = |of: &BTreeMap<String, usize>| of.get(link).copied().unwrap_or(0);
        Doubts {
            unreviewed: n(&t.pass_unreviewed),
            younger: n(&t.pass_younger),
        }
    }

    /// What stands beside the count of `pass` items: "2 of them over a link with no review
    /// recorded", else "1 of them linked since the run", one doubt at a time; `None` for none.
    /// The only place that says it.
    pub fn beside(self, pass: usize) -> Option<String> {
        let (n, what) = match self.unreviewed {
            0 => (self.younger, "linked since the run"),
            n => (n, "over a link with no review recorded"),
        };
        (n > 0).then(|| match (n == pass, pass) {
            (true, 1) => what.to_string(),
            (true, _) => format!("all {what}"),
            (false, _) => format!("{n} of them {what}"),
        })
    }
}

/// What stands beside the count of `pass` targets: "2 of them outdated"; `None` for none. That is
/// said of them alone, the doubts of a link stand at the items; the only place that says it.
pub fn outdated_beside(outdated: usize, pass: usize) -> Option<String> {
    (outdated > 0).then(|| match (outdated == pass, pass) {
        (true, 1) => "outdated".to_string(),
        (true, _) => "all outdated".to_string(),
        (false, _) => format!("{outdated} of them outdated"),
    })
}

/// The targets per outcome, in order: "1 fail, 3 pass, 2 of them outdated".
pub fn outcome_counts(outcomes: &Counts<Verdict>, outdated: usize) -> String {
    let per: Vec<String> = (outcomes.iter())
        .map(|(v, n)| {
            let beside = outdated_beside(outdated, *n).filter(|_| *v == Verdict::Pass);
            let said = format!("{n} {}", v.word());
            beside.map_or(said.clone(), |b| format!("{said}, {b}"))
        })
        .collect();
    per.join(", ")
}

/// The items per status, in order: "1 fail, 6 pass (2 of them over a link with no review recorded)".
pub fn status_counts(counts: &Counts<Status>, doubts: Doubts) -> Vec<(Status, String)> {
    (Status::ALL.iter())
        .filter_map(|s| counts.get(s).map(|n| (*s, *n)))
        .map(|(s, n)| {
            let said = format!("{n} {}", s.word());
            let beside = doubts.beside(n).filter(|_| s == Status::Pass);
            (s, beside.map_or(said.clone(), |b| format!("{said} ({b})")))
        })
        .collect()
}

/// A target linking to an item, with its outcome, the expected runs it has no result in, and
/// why its pass is outdated: "T-1 pass (link suspect)"; `name` as the output writes it.
pub fn linking_words(l: &Linking, name: &str) -> String {
    let said = match l.out_of_scope {
        Some(r) => out_of_scope(r),
        None => l.outcome.word().to_string(),
    };
    format!("{name} {said}{}", linking_why(l))
}

/// The rule that excuses a target, by its letter: "out of scope (a)".
pub(crate) fn out_of_scope(rule: usize) -> String {
    format!("out of scope ({})", letter(rule))
}

/// What a reader must know of a target beside its outcome: " (link suspect)", or nothing.
pub(crate) fn linking_why(l: &Linking) -> String {
    let why = linking_reasons(l);
    match why.is_empty() {
        true => String::new(),
        false => format!(" ({})", why.join("; ")),
    }
}

/// Why a target's outcome is not enough for an item it links to.
pub(super) fn linking_reasons(l: &Linking) -> Vec<String> {
    let mut why = Vec::new();
    why.extend(missing_words(&l.missing_in));
    why.extend(pass_reasons(l));
    if l.suspect {
        why.push("link suspect".to_string());
    }
    if !l.changed_since.is_empty() {
        let changed = l.changed.join(" and ");
        why.push(format!(
            "{changed} {}",
            since_words("changed", &l.changed_since)
        ));
    }
    why
}

/// What a reader must know of a link that a pass counts over: that it has no review, and that it
/// is younger than the run.
pub(super) fn pass_reasons(l: &Linking) -> Vec<String> {
    let mut why = Vec::new();
    // A report has a column for it.
    if l.unreviewed && l.review.is_none() {
        why.push(NO_REVIEW.to_string());
    }
    if !l.linked_since.is_empty() {
        why.push(match &l.linked_as {
            Some(was) => format!("its link was {was} at {}", the_runs(&l.linked_since)),
            None => since_words("linked", &l.linked_since),
        });
    }
    why
}

/// "missing in bench-2 pro": the expected runs without a result, if any.
fn missing_words(runs: &[String]) -> Option<String> {
    (!runs.is_empty()).then(|| format!("missing in {}", first_names(runs)))
}

/// What is wrong with a target beside its outcome, in brackets: where it has no result, and
/// what changed since it passed.
pub fn target_words(t: &TargetRow) -> Option<String> {
    let why = target_reasons(t);
    (!why.is_empty()).then(|| format!("({})", why.join("; ")))
}

/// [`target_words`], each by itself.
pub(super) fn target_reasons(t: &TargetRow) -> Vec<String> {
    let since = (!t.changed_since.is_empty()).then(|| since_words("changed", &t.changed_since));
    // Changed itself, it is outdated for every item.
    let items = (since.is_none() && !t.outdated_for.is_empty())
        .then(|| format!("outdated for {}", first_names(&t.outdated_for)));
    missing_words(&t.missing_in)
        .into_iter()
        .chain(since)
        .chain(items)
        .collect()
}

/// "changed since the run, 1f731a1", or of several commits "since the runs, …".
fn since_words(what: &str, commits: &[String]) -> String {
    format!("{what} since {}", the_runs(commits))
}

/// "the run, 1f731a1", "the runs, 1f731a1, 52ab90c".
fn the_runs(commits: &[String]) -> String {
    let short: Vec<&str> = (commits.iter()).map(|c| c.get(..7).unwrap_or(c)).collect();
    let runs = if short.len() == 1 { "run" } else { "runs" };
    format!("the {runs}, {}", short.join(", "))
}

/// An item's name, with its project's id for an external project's item.
pub fn qualified(it: &ItemSummary) -> String {
    match &it.project {
        Some(p) => format!("{p}:{}", it.name()),
        None => it.name(),
    }
}

/// How many names a line says before "and N more".
const FIRST: usize = 5;

/// The first of `names`, and how many more there are.
pub fn first_names(names: &[String]) -> String {
    let mut out = names[..names.len().min(FIRST)].join(", ");
    if names.len() > FIRST {
        out.push_str(&format!(" and {} more", names.len() - FIRST));
    }
    out
}

/// What stands beside the targets of an item and is no part of its status: the failed ones
/// that link to it otherwise, "T-9 fail (verifies_part)", and the rule that it is judged in
/// spite of, "out of scope (a), judged by its result".
pub fn beside_words(i: &super::StatusRow) -> Vec<String> {
    let mut by: BTreeMap<(&str, Verdict), Vec<String>> = BTreeMap::new();
    for b in &i.beside {
        (by.entry((&b.link, b.outcome)).or_default()).push(b.name.clone());
    }
    (by.iter())
        .map(|((link, v), names)| format!("{} {} ({link})", first_names(names), v.word()))
        .chain((i.matched_by).map(|r| format!("{}, judged by its result", out_of_scope(r))))
        .collect()
}

/// What a target lacks that no status counts: "no verifies link".
pub(super) fn no_link_words<'a>(links: impl IntoIterator<Item = &'a String>) -> String {
    let links: Vec<&str> = links.into_iter().map(String::as_str).collect();
    format!("no {} link", links.join(" or "))
}

/// The targets without an event: "4 without a result, 1 of them with no verifies link: T-4".
pub fn without_result(t: &TypeSection) -> Option<String> {
    let w = t.without_result.as_ref()?;
    let names: Vec<String> = w.unlinked.iter().map(qualified).collect();
    let none = no_link_words(t.outcome.iter().flat_map(|o| &o.through));
    Some(match names.len() {
        0 => format!("{} without a result", w.count),
        n if n == w.count => format!("{n} without a result, with {none}: {}", first_names(&names)),
        n => format!(
            "{} without a result, {n} of them with {none}: {}",
            w.count,
            first_names(&names)
        ),
    })
}

/// [`without_result`] of an event type in short: "6 without a result (1 with no verifies link)".
pub fn without_result_short(t: &EventTypeVerdict) -> Option<String> {
    let said = format!("{} without a result", t.without_result);
    let none = no_link_words(t.through.keys());
    match (t.without_result, t.unlinked) {
        (0, _) => None,
        (_, 0) => Some(said),
        (all, n) if n == all => Some(format!("{said} (with {none})")),
        (_, n) => Some(format!("{said} ({n} with {none})")),
    }
}

/// The counts of a section in one line: its targets per outcome (or in all) and those
/// without a result, then its items per status through each link.
pub fn section_counts(t: &TypeSection) -> String {
    let items: Vec<_> = (t.through.iter())
        .map(|x| (x.link.as_str(), x.item_count(), &x.counts, x.doubts()))
        .collect();
    counts_text(
        (t.target_count(), &t.counts, t.pass_outdated),
        without_result(t),
        &items,
        false,
    )
}

/// Targets, with how many of those that pass are outdated, then the items through each link, each with how many per outcome or status;
/// and how many pass over a link that may be doubted; `view`: of a filtered output, where the items out of scope are not listed.
pub fn counts_text(
    (targets, outcomes, outdated): (usize, &Counts<Verdict>, usize),
    without: Option<String>,
    items: &[(&str, usize, &Counts<Status>, Doubts)],
    view: bool,
) -> String {
    let per = outcome_counts(outcomes, outdated);
    let mut parts = vec![match per.is_empty() {
        true => count_of(targets, "target"),
        false => format!("{}: {per}", count_of(targets, "target")),
    }];
    parts.extend(without);
    for (link, count, counts, doubts) in items {
        let per: Vec<String> = (status_counts(counts, *doubts).into_iter())
            .map(|(st, said)| match view && st == Status::OutOfScope {
                true => format!("{said} (not listed)"),
                false => said,
            })
            .collect();
        parts.push(format!(
            "{} through {link}: {}",
            count_of(*count, "item"),
            if per.is_empty() {
                "none".to_string()
            } else {
                per.join(", ")
            }
        ));
    }
    parts.join("; ")
}

/// The version a run is judged at, and the version of each other project then: "judged at v0.9
/// (2ab7576c0d1e): its requirements, tests and model; demo/lib at 0427f7fd3b1c (version v2.0)".
pub fn judged_line(h: &VersionInfo) -> String {
    let short = |c: &str| c.get(..12).unwrap_or(c).to_string();
    let commit = (h.commit.as_deref()).map_or(String::new(), |c| format!(" ({})", short(c)));
    let others: String = (h.externals.iter())
        .map(|e| match (&e.commit, &e.version) {
            (Some(c), Some(v)) => format!("; {} at {} ({})", e.id, short(c), v.words(Some(c))),
            (Some(c), None) => format!("; {} at {}", e.id, short(c)),
            (None, _) => format!("; {}: version then not known", e.id),
        })
        .collect();
    let what = "its requirements, tests and model";
    format!("judged at {}{commit}: {what}{others}", h.rev)
}

/// "3 of 7 sources made on another commit"; "known to be" where others name a commit of which
/// it is not known, which are not counted.
fn sources_elsewhere(made: &Made) -> Option<String> {
    let known = if made.unknown > 0 { "known to be " } else { "" };
    (made.elsewhere > 0).then(|| match made.elsewhere == made.sources {
        true => format!(
            "{} made on another commit",
            count_of(made.sources, "source")
        ),
        false => format!(
            "{} of {} sources {known}made on another commit",
            made.elsewhere, made.sources
        ),
    })
}

/// In a report on a version: whether the run's results are of that commit.
pub(crate) fn made_for_report(made: &Made) -> Option<String> {
    match (made.none_here, made.sources) {
        (true, 1) => Some("the run was not made on this commit".to_string()),
        (true, _) => Some("none of the runs was made on this commit".to_string()),
        (false, _) => sources_elsewhere(made),
    }
}

/// The last line of `tyr events` after its verdict's word: "5 events in 2 files; 0 errors, 1
/// warning; not all pass".
pub fn verdict_words(r: &EventsResult) -> String {
    let said_first = matches!(r.overall(), Overall::NotAllPass | Overall::NoEvents);
    let not_pass = r.strict && !r.all_pass;
    format!(
        "{} in {}; {}, {}{}{}{}",
        count_of(r.event_count(), "event"),
        count_of(r.files.len(), "file"),
        count_of(r.errors, "error"),
        count_of(r.warnings, "warning"),
        match (not_pass, r.query.is_some() && r.matching_pass()) {
            (false, true) if said_first => "; all that match pass, --strict fails on the rest",
            (false, _) if said_first => "; --strict fails on it",
            (false, _) => "",
            (true, false) => "; not all pass",
            (true, true) => "; not all pass, though all that match do",
        },
        if r.query.is_some() {
            "; filtered, judged as a whole"
        } else {
            ""
        },
        (r.head.as_ref()).map_or(String::new(), |h| {
            let beside = match r.made.none_here {
                true => Some("on which no run was made".to_string()),
                false => sources_elsewhere(&r.made),
            };
            let beside = beside.map_or(String::new(), |b| format!(", {b}"));
            format!("; judged at {}{beside}", h.rev)
        }),
    )
}

/// What to do about the outdated passes listed: a line per reason, the first one named.
pub fn outdated_lines(t: &TypeSection) -> Vec<String> {
    let rows = (t.through.iter())
        .flat_map(|x| x.items.iter())
        .filter(|i| i.status == Status::OutdatedPass);
    let (suspect, changed): (Vec<_>, Vec<_>) = rows
        .flat_map(|i| i.targets.iter().map(move |l| (qualified(&i.item), l)))
        .filter(|(_, l)| l.outdated())
        .partition(|(_, l)| l.suspect);
    let more = |n: usize| match n {
        0 | 1 => String::new(),
        n => format!(" (and {} more)", n - 1),
    };
    let mut out = Vec::new();
    if let Some((item, l)) = suspect.first() {
        let test = &l.name;
        let how = match l.is_local() {
            true => crate::hint!(
                " (`tyr review {} --to {}`)",
                name_word(test),
                name_word(item)
            ),
            false => ", in the test's project".to_string(),
        };
        // Changed since the run too, only another run ends it.
        let then = match l.changed_since.is_empty() {
            true => "then run it again if it changed",
            false => "then run it again on a later commit",
        };
        out.push(format!(
            "outdated: judge {test} against {item} again{how}, {then}{}",
            more(suspect.len())
        ));
    }
    if let Some((_, l)) = changed.first() {
        out.push(format!(
            "outdated: run {} again on a later commit: {} changed since it passed{}",
            l.name,
            l.changed.join(" and "),
            more(changed.len())
        ));
    }
    out
}

/// The links younger than the run that items pass over, and what to do about them, in one line.
pub fn linked_since_line(t: &TypeSection) -> Option<String> {
    let l = t.linked_since.as_ref()?;
    let names = l.links.join(", ");
    Some(match l.count - l.links.len() {
        _ if l.count == 1 => format!(
            "linked since the run{}: {names}: read whether {} tested it, or run {} again on a later commit",
            if l.runs > 1 { "s" } else { "" },
            if l.runs > 1 { "those runs" } else { "that run" },
            l.target
        ),
        more => format!(
            "linked since the run: {names}{}: read whether the runs tested these items, or run the tests again on a later commit",
            if more > 0 {
                format!(" and {more} more")
            } else {
                String::new()
            }
        ),
    })
}

/// "no test in a": the expected runs in which no test of an item that passes was expected.
pub(super) fn untested_words(i: &super::StatusRow) -> Option<String> {
    (!i.untested_in.is_empty()).then(|| format!("no test in {}", first_names(&i.untested_in)))
}

/// The items that pass without a target expected for them in some of the runs: a line for the
/// runs that leave out the same ones, whose length does not grow with them.
pub fn untested_lines(t: &TypeSection) -> Vec<String> {
    let line = |u: &super::Untested| {
        let runs = first_names(&u.runs);
        match &u.by {
            Some((targets, rules)) => {
                let letters: Vec<String> = (rules.iter())
                    .map(|&r| format!("({})", letter(r)))
                    .collect();
                format!(
                    "no test in {runs}: {} ({} {} out of scope there by rule{} {}); if it holds for {}, it is not verified there by these results",
                    u.items[0],
                    first_names(targets),
                    if targets.len() == 1 { "is" } else { "are" },
                    if letters.len() == 1 { "" } else { "s" },
                    letters.join(", "),
                    if u.runs.len() == 1 {
                        runs.as_str()
                    } else {
                        "one of them"
                    },
                )
            }
            None => {
                let more = match u.count - u.items.len() {
                    0 => String::new(),
                    n => format!(" and {n} more"),
                };
                format!(
                    "no test in {runs}: {}, {}{more}, as their tests are out of scope there",
                    count_of(u.count, "item"),
                    u.items.join(", "),
                )
            }
        }
    };
    t.untested.iter().map(line).collect()
}

/// The sources a rule holds for, and the expected runs without a file, and the items it puts
/// out of scope, in one line.
pub fn rule_counts(r: &ScopeRule) -> String {
    let absent = match r.absent_runs.is_empty() {
        true => String::new(),
        false => format!("{} (no source)", first_names(&r.absent_runs)),
    };
    let sources = match (r.applies_to.is_empty(), absent.is_empty()) {
        (true, true) => "holds for no source read".to_string(),
        (true, false) => format!("holds for {absent}"),
        (false, _) => {
            let n: Vec<String> = r
                .applies_to
                .iter()
                .map(|k| format!("[{}]", k + 1))
                .collect();
            let and = if absent.is_empty() { "" } else { " and " };
            format!("holds for sources {}{and}{absent}", n.join(" "))
        }
    };
    let judged = match r.judged {
        0 => String::new(),
        1 => ", 1 more has a result and is judged".to_string(),
        n => format!(", {n} more have a result and are judged"),
    };
    let out = count_of(r.items_out, "item");
    format!("{sources}; {out} out of scope{judged}")
}

/// What stands of an event's source and of itself beside its result: "2026-12-20, sheet 27".
pub fn beside_result(t: &TypeSection, e: &EventRow) -> String {
    let source = e.source.map_or("", |k| &*t.sources[k].said.beside);
    let said: Vec<&str> = ([source, &e.beside].into_iter())
        .filter(|w| !w.is_empty())
        .collect();
    said.join(", ")
}

/// What a source holds of the section's type: "3 events on 2 targets".
pub fn source_counts(src: &SourceRow) -> String {
    format!(
        "{} on {}",
        count_of(src.events, "event"),
        count_of(src.targets, "target")
    )
}

/// What stands below an item in [`crate::api::events::open`]'s rows, as parts of one line:
/// "T-1, T-2 partly (missing in bench-2 pro)", those of one outcome and reason together. A
/// failed one is always named.
pub fn below_words(rows: &[&OpenRow]) -> Vec<String> {
    (below(rows).iter())
        .map(|b| {
            let more = b.more_words();
            let names = b.names.join(", ");
            match b.text {
                "" => format!("{names}{more} {}", b.word),
                text => format!("{names}{more} {} ({text})", b.word),
            }
        })
        .collect()
}

/// Targets of one outcome for one reason, as [`below_words`] says them.
pub(crate) struct Below<'a> {
    pub names: Vec<&'a str>,
    /// How many are not among `names`.
    pub more: usize,
    pub word: &'a str,
    pub text: &'a str,
}

impl Below<'_> {
    pub(crate) fn more_words(&self) -> String {
        match self.more {
            0 => String::new(),
            n => format!(" and {n} more"),
        }
    }
}

/// `rows` by their outcome and reason, each where its first one is: of the failed ones all the
/// names, of the others the first.
pub(crate) fn below<'a>(rows: &[&'a OpenRow]) -> Vec<Below<'a>> {
    let mut groups: Vec<Below> = Vec::new();
    let mut at: HashMap<(&str, &str), usize> = HashMap::new();
    for r in rows {
        let k = *at.entry((&r.word, &r.text)).or_insert(groups.len());
        match groups.get_mut(k) {
            Some(g) => g.names.push(&r.name),
            None => groups.push(Below {
                names: vec![&r.name],
                more: 0,
                word: &r.word,
                text: &r.text,
            }),
        }
    }
    for g in &mut groups {
        if g.word != Verdict::Fail.word() {
            g.more = g.names.len().saturating_sub(FIRST);
            g.names.truncate(FIRST);
        }
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::cases::{case_names, cases_dir, event_paths};
    use crate::api::events::{EventsArgs, judge_with};
    use crate::api::{Access, Workspace};
    use crate::review::LinkReview;

    /// <tyr-item id="a4e0b7d2-96c3-4f18-8b5d-c1f2703e6a59" type="unittest">
    /// Of every validation case with a run, an item is counted as passing over a link with no
    /// review recorded where it passes and one of its targets that passes links so, and nowhere
    /// else: never where the model reviews no link, nor of an item with another status, nor
    /// beside an outdated pass. The status, and with it the verdict, is a pass all the same. Such
    /// a pass is said in the counts and at the target, any other with nothing beside it.
    /// <tyr-link type="verifies" target="46d19a0e-b4e6-4cfb-8013-08f5f32c7894"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_pass_over_a_link_without_review_is_told() {
        let (mut told, mut others) = (0, 0);
        for case in case_names() {
            let dir = cases_dir().join(&case);
            let expected = std::fs::read_to_string(dir.join("expected.json")).unwrap();
            let expected: serde_json::Value = serde_json::from_str(&expected).unwrap();
            let args: Vec<String> = serde_json::from_value(expected["args"].clone()).unwrap();
            let args = EventsArgs {
                paths: event_paths(&args),
                ..Default::default()
            };
            // Some cases hold a model or a run that cannot be read.
            let Ok(ws) = Workspace::open(&dir, Access::ReadOnly) else {
                continue;
            };
            if args.paths.is_empty() {
                continue;
            }
            let Ok(r) = judge_with(&ws, &args, &mut Default::default()) else {
                continue;
            };
            let reviews = !ws.project().model.reviewed_types().is_empty();
            for t in &r.types {
                let mut n = 0;
                for x in &t.through {
                    let mut of_x = 0;
                    for i in &x.items {
                        let mut some = false;
                        for l in &i.targets {
                            let open = l.link.is_some_and(|(_, r)| r == LinkReview::Unreviewed);
                            let passes = l.outcome == Verdict::Pass && l.out_of_scope.is_none();
                            assert_eq!(l.unreviewed, open && passes && !l.outdated(), "{case}");
                            assert_eq!(linking_words(l, "T").contains(NO_REVIEW), l.unreviewed);
                            some |= l.unreviewed;
                        }
                        of_x += usize::from(some && i.status == Status::Pass);
                        others += usize::from(some && i.status != Status::Pass);
                    }
                    assert_eq!(x.pass_unreviewed, of_x, "{case}");
                    n += of_x;
                }
                assert!(reviews || n == 0, "{case}");
                assert_eq!(section_counts(t).contains("no review recorded"), n > 0);
                told += n;
            }
        }
        assert!(told > 0 && others == 0, "{told} {others}");
        let both = |unreviewed, younger, pass| {
            let doubts = Doubts {
                unreviewed,
                younger,
            };
            doubts.beside(pass)
        };
        let of = |unreviewed, pass| both(unreviewed, 0, pass);
        assert_eq!(of(0, 3), None);
        let link = "over a link with no review recorded";
        assert_eq!(of(1, 1).unwrap(), link);
        assert_eq!(of(3, 3).unwrap(), format!("all {link}"));
        assert_eq!(of(2, 3).unwrap(), format!("2 of them {link}"));
        // One doubt, that there is no review first.
        assert_eq!(both(1, 2, 3).unwrap(), format!("1 of them {link}"));
        assert_eq!(both(0, 2, 3).unwrap(), "2 of them linked since the run");
        assert_eq!(both(0, 3, 3).unwrap(), "all linked since the run");
    }
}
