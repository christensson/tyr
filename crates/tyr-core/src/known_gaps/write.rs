//! What tyr writes in the list of known gaps, as text: lines are taken out once their gap is
//! closed. Every other byte stays. Each change is read back before it is given: one that would
//! not say exactly what was meant is refused.

use std::collections::BTreeSet;

use super::{Entry, KnownGaps, Listed, Missing, parse};

/// What entries say, without their lines.
type Said<'a> = Vec<(&'a Missing, &'a str, Vec<(Option<&'a str>, &'a str)>)>;

fn said(entries: &[Entry]) -> Said<'_> {
    (entries.iter())
        .map(|e| {
            let items = (e.items.iter())
                .map(|l| (l.project.as_deref(), l.id.as_str()))
                .collect();
            (&e.missing, e.reason.as_str(), items)
        })
        .collect()
}

/// Whether `text` says exactly `wanted`.
fn says(text: &str, own: Option<&str>, wanted: &[Entry]) -> bool {
    parse(text, own).is_ok_and(|e| said(&e) == said(wanted))
}

/// `list` without its items `closed`, each by the place of its entry and in its items; an
/// entry left without items goes whole. `None` when the file is written in a form where that
/// is more than taking out lines.
pub(crate) fn take_out(
    list: &KnownGaps,
    own: Option<&str>,
    closed: &BTreeSet<(usize, usize)>,
) -> Option<String> {
    let text = list.text.as_deref()?;
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let mut out: BTreeSet<usize> = BTreeSet::new();
    let mut wanted = Vec::new();
    for (n, e) in list.entries.iter().enumerate() {
        let left: Vec<Listed> = (e.items.iter().enumerate())
            .filter(|(k, _)| !closed.contains(&(n, *k)))
            .map(|(_, l)| l.clone())
            .collect();
        if left.is_empty() {
            // Up to the next entry, whose comments above it stay.
            let next = (list.entries.get(n + 1)).map_or(lines.len() + 1, |x| x.start);
            let mut end = next - 1;
            while end > e.start && is_blank(lines.get(end - 1)?) {
                end -= 1;
            }
            out.extend(e.start..=end);
            continue;
        }
        let gone = e
            .items
            .iter()
            .enumerate()
            .filter(|(k, _)| closed.contains(&(n, *k)));
        out.extend(gone.map(|(_, l)| l.line));
        wanted.push(Entry {
            items: left,
            ..e.clone()
        });
    }
    let now: String = (lines.iter().enumerate())
        .filter(|(i, _)| !out.contains(&(i + 1)))
        .map(|(_, l)| *l)
        .collect();
    says(&now, own, &wanted).then_some(now)
}

/// Whether a line holds nothing, or only a comment.
fn is_blank(line: &str) -> bool {
    let line = line.trim();
    line.is_empty() || line.starts_with('#')
}
