//! What a run says of a target or an item in words, the same in every front end.

use super::{Linking, TargetRow, letter};
use crate::api::ItemSummary;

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
