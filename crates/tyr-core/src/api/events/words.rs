//! What a run says of a target or an item in words, the same in every front end.

use std::collections::BTreeMap;

use super::{EventsResult, Linking, Overall, Status, TargetRow, TypeSection, Verdict, letter};
use crate::api::ItemSummary;
use crate::api::report::{EventTypeVerdict, VersionInfo};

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

/// A target linking to an item, with its outcome, the expected runs it has no result in, and
/// why its pass is outdated: "T-1 pass (link suspect)"; `name` as the output writes it.
pub fn linking_words(l: &Linking, name: &str) -> String {
    let said = match l.out_of_scope {
        Some(r) => format!("{name} out of scope ({})", letter(r)),
        None => format!("{name} {}", l.outcome.word()),
    };
    let why = linking_reasons(l);
    match why.is_empty() {
        true => said,
        false => format!("{said} ({})", why.join("; ")),
    }
}

/// Why a target's outcome is not enough for an item it links to.
pub(super) fn linking_reasons(l: &Linking) -> Vec<String> {
    let mut why = Vec::new();
    why.extend(missing_words(&l.missing_in));
    if l.suspect {
        why.push("link suspect".to_string());
    }
    if !l.changed_since.is_empty() {
        let changed = l.changed.join(" and ");
        why.push(format!("{changed} {}", since_words(&l.changed_since)));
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
    let since = (!t.changed_since.is_empty()).then(|| since_words(&t.changed_since));
    missing_words(&t.missing_in)
        .into_iter()
        .chain(since)
        .collect()
}

/// "changed since the run, 1f731a1", or of several commits "since the runs, …".
fn since_words(commits: &[String]) -> String {
    let short: Vec<&str> = (commits.iter()).map(|c| c.get(..7).unwrap_or(c)).collect();
    let runs = if short.len() == 1 { "run" } else { "runs" };
    format!("changed since the {runs}, {}", short.join(", "))
}

/// An item's name, with its project's id for an external project's item.
pub fn qualified(it: &ItemSummary) -> String {
    match &it.project {
        Some(p) => format!("{p}:{}", it.name()),
        None => it.name(),
    }
}

/// The first of `names`, and how many more there are.
pub fn first_names(names: &[String]) -> String {
    const SHOWN: usize = 5;
    let mut out = names[..names.len().min(SHOWN)].join(", ");
    if names.len() > SHOWN {
        out.push_str(&format!(" and {} more", names.len() - SHOWN));
    }
    out
}

/// The targets without an event: "4 without a result, 1 of them linked to nothing: T-4".
pub fn without_result(t: &TypeSection) -> Option<String> {
    let w = t.without_result.as_ref()?;
    let names: Vec<String> = w.unlinked.iter().map(qualified).collect();
    Some(match names.len() {
        0 => format!("{} without a result", w.count),
        n if n == w.count => format!(
            "{n} without a result, linked to nothing: {}",
            first_names(&names)
        ),
        n => format!(
            "{} without a result, {n} of them linked to nothing: {}",
            w.count,
            first_names(&names)
        ),
    })
}

/// [`without_result`] of an event type in short: "6 without a result (1 linked to nothing)".
pub fn without_result_short(t: &EventTypeVerdict) -> Option<String> {
    let said = format!("{} without a result", t.without_result);
    match (t.without_result, t.unlinked) {
        (0, _) => None,
        (_, 0) => Some(said),
        (all, n) if n == all => Some(format!("{said} (linked to nothing)")),
        (_, n) => Some(format!("{said} ({n} linked to nothing)")),
    }
}

/// The counts of a section in one line: its targets per outcome (or in all) and those
/// without a result, then its items per status through each link.
pub fn section_counts(t: &TypeSection) -> String {
    let items: Vec<_> = (t.through.iter())
        .map(|x| (x.link.as_str(), x.item_count(), &x.counts))
        .collect();
    counts_text(
        (t.target_count(), &t.counts),
        without_result(t),
        &items,
        false,
    )
}

/// Targets, then the items through each link, each with how many per outcome or status;
/// `view`: of a filtered output, where the items out of scope are not listed.
pub fn counts_text(
    (targets, outcomes): (usize, &Counts<Verdict>),
    without: Option<String>,
    items: &[(&str, usize, &Counts<Status>)],
    view: bool,
) -> String {
    let per: Vec<String> = (outcomes.iter())
        .map(|(v, n)| format!("{n} {}", v.word()))
        .collect();
    let mut parts = vec![match per.is_empty() {
        true => count_of(targets, "target"),
        false => format!("{}: {}", count_of(targets, "target"), per.join(", ")),
    }];
    parts.extend(without);
    for (link, count, counts) in items {
        let per: Vec<String> = (Status::ALL.iter())
            .filter_map(|st| counts.get(st).map(|n| (st, n)))
            .map(|(st, n)| match view && *st == Status::OutOfScope {
                true => format!("{n} {} (not listed)", st.word()),
                false => format!("{n} {}", st.word()),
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
        (r.head.as_ref()).map_or(String::new(), |h| format!("; judged at {}", h.rev)),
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
            true => format!(" (`tyr review {test} --to {item}`)"),
            false => ", in the test's project".to_string(),
        };
        // Changed since the run too, only another run ends it.
        let then = match l.changed_since.is_empty() {
            true => "then run it again if it changed",
            false => "then run it again",
        };
        out.push(format!(
            "outdated: judge {test} against {item} again{how}, {then}{}",
            more(suspect.len())
        ));
    }
    if let Some((_, l)) = changed.first() {
        out.push(format!(
            "outdated: run {} again: {} changed since it passed{}",
            l.name,
            l.changed.join(" and "),
            more(changed.len())
        ));
    }
    out
}
