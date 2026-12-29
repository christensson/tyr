//! What tyr writes in the list of known gaps, as text: entries added by a person's command,
//! and lines taken out once their gap is closed. Every other byte stays. Each change is read back before it is given: one that would
//! not say exactly what was meant is refused.

use std::collections::BTreeSet;

use super::{Entry, FILE, KnownGaps, Listed, Missing, parse};
use crate::{Result, bail};

/// What a new file begins with.
const HEADER: [&str; 2] = [
    "# Known gaps: accepted with a reason, counted by `tyr coverage`. Any other gap fails the check.",
    "# Add with `tyr known-gaps --add`; `tyr check --fix` takes out those that are closed.",
];

/// Gaps to add under one `missing:` and one reason: each item with what stands behind it as a
/// comment.
pub(crate) struct Added {
    pub missing: Missing,
    pub reason: String,
    pub items: Vec<(Listed, String)>,
}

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

/// `value` as YAML that reads as this text: plain where it can be.
fn scalar(value: &str) -> String {
    let opts = serde_saphyr::options! { strict_booleans: true };
    let read = serde_saphyr::from_str_with_options::<
        std::collections::BTreeMap<String, serde_json::Value>,
    >(&format!("x: {value}\n"), opts);
    match read.is_ok_and(|m| m.get("x").and_then(|v| v.as_str()) == Some(value)) {
        true => value.to_string(),
        false => serde_json::to_string(value).unwrap_or_default(),
    }
}

/// The text of the list with `added`: joined to the entry of the same `missing:` and reason,
/// else as entries after the others. Refused when the file has a mistake in it, or is written
/// in a form that takes no lines.
pub(crate) fn add(list: &KnownGaps, own: Option<&str>, added: &[Added]) -> Result<String> {
    if let Some(p) = list.problems.first() {
        bail!(
            InvalidInput,
            "{FILE}:{}: {}; mend it first (`tyr check` lists what is wrong)",
            p.line,
            p.message
        );
    }
    let text = list.text.as_deref().unwrap_or_default();
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text.split_inclusive('\n').map(str::to_string).collect();
    if let Some(last) = lines.last_mut().filter(|l| !l.ends_with('\n')) {
        last.push_str(eol);
    }
    let mut wanted = list.entries.clone();
    let item = |indent: &str, (l, note): &(Listed, String)| {
        let id = match &l.project {
            Some(p) => format!("{p}:{}", l.id),
            None => l.id.clone(),
        };
        let note: String = (note.chars())
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        match note.trim() {
            "" => format!("{indent}- {id}{eol}"),
            note => format!("{indent}- {id}  # {note}{eol}"),
        }
    };
    let indent_of = |line: &str| -> String { (line.chars().take_while(|c| *c == ' ')).collect() };
    // Lines to put after a line of the text, by its number.
    let mut after: Vec<(usize, Vec<String>)> = Vec::new();
    let mut new = Vec::new();
    if list.sha256.is_none() || text.trim().is_empty() {
        new.extend(HEADER.iter().map(|l| format!("{l}{eol}")));
    }
    if !lines.iter().any(|l| l.starts_with("gaps:")) {
        new.push(format!("gaps:{eol}"));
    }
    let entry = (list.entries.first().and_then(|e| lines.get(e.start - 1)))
        .map_or("  ".to_string(), |l| indent_of(l));
    for a in added {
        let same =
            (list.entries.iter()).position(|e| e.missing.same(&a.missing) && e.reason == a.reason);
        let listed = a.items.iter().map(|(l, _)| l.clone());
        match same {
            Some(n) => {
                let last = list.entries[n].items.iter().map(|l| l.line).max();
                let last = last.unwrap_or(list.entries[n].line);
                let indent = lines.get(last - 1).map_or(String::new(), |l| indent_of(l));
                after.push((last, a.items.iter().map(|i| item(&indent, i)).collect()));
                wanted[n].items.extend(listed);
            }
            None => {
                new.push(format!(
                    "{entry}- missing: {}{eol}",
                    scalar(&a.missing.words())
                ));
                new.push(format!("{entry}  reason: {}{eol}", scalar(&a.reason)));
                new.push(format!("{entry}  items:{eol}"));
                let indent = format!("{entry}    ");
                new.extend(a.items.iter().map(|i| item(&indent, i)));
                wanted.push(Entry {
                    missing: a.missing.clone(),
                    reason: a.reason.clone(),
                    items: listed.collect(),
                    line: 0,
                    start: 0,
                });
            }
        }
    }
    after.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    for (at, more) in after {
        lines.splice(at..at, more);
    }
    lines.extend(new);
    let now = lines.concat();
    if !says(&now, own, &wanted) {
        bail!(
            NotAllowed,
            "{FILE} is written in a form that no lines can be added to; write each item on a \
             line of its own (`- ID`) under `items:`, or add these by hand"
        );
    }
    Ok(now)
}
