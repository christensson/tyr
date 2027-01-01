//! What an edit made outside tyr, in the user's editor, did: the terminal UI's answer after
//! `e`, in the words of a write (what changed, and what `check` now says that it did not).

use std::collections::{HashMap, HashSet};

use super::delta::Delta;
use super::still_decided::{Looked, StillDecided};
use super::{Workspace, new_findings};
use crate::Result;
use crate::diagnostic::{Code, Diagnostic, Severity, line_after_write};

/// How many items are named; more are counted.
const NAMED: usize = 3;

/// The difference two reads of a project make ([`edited`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edited {
    /// `changed SW-3`, as the activity says it; none when no item nor document changed.
    pub changed: Option<String>,
    /// What `check --strict` says now and did not before, a line each: errors first, then
    /// the links that became suspect; the text out of date last.
    pub findings: Vec<String>,
    /// The items decided as before, with another content now.
    pub still: Option<StillDecided>,
}

/// What changed from `before` to `now`, two reads of one project.
pub fn edited(before: &Workspace, now: &Workspace) -> Result<Edited> {
    let delta = Delta::between(before.snapshot(), now.snapshot());
    let names = |ids: &[String]| {
        let named = |ws: &Workspace| names_in_order(ws, ids);
        // Removed items by the name they had.
        let mut names = match named(now) {
            names if names.is_empty() => named(before),
            names => names,
        };
        if names.len() > NAMED {
            let more = names.split_off(NAMED).len();
            names.push(format!("{more} more"));
        }
        names
    };
    let some =
        |ids: &[String]| -> Vec<Option<String>> { names(ids).into_iter().map(Some).collect() };
    let changed = (!delta.is_empty()).then(|| {
        super::activity::describe(
            &some(&delta.added),
            &some(&delta.changed),
            &some(&delta.removed),
            &delta.files,
            usize::MAX,
        )
    });
    // An item with another key now is the same one: what was said of it is known.
    let renamed: Vec<(String, String)> = {
        let was: HashMap<&str, String> = names_by_id(before).collect();
        (names_by_id(now))
            .filter_map(|(id, name)| Some((was.get(id)?.clone(), name)))
            .filter(|(was, name)| was != name)
            .collect()
    };
    // The links to the items changed and the text out of date, as every write tells them.
    let ids: Vec<&str> = delta.changed.iter().map(String::as_str).collect();
    let as_writes = |ws: &Workspace| -> Result<Vec<String>> {
        let (each, mut lines) = ws.findings_each(&ids, true, false)?;
        // Not the items' own links: `told` has them.
        let to_them = |l: &String| l.starts_with(SUSPECT) && l.contains(" suspect now");
        lines.extend(each.into_iter().flatten().filter(to_them));
        Ok(lines)
    };
    let known: Vec<String> = (as_writes(before)?.iter())
        .map(|l| with_names(l, &renamed))
        .collect();
    let counted = new_findings(&known, as_writes(now)?);
    let changed_ids: HashSet<&str> = ids.iter().copied().collect();
    let told_already: HashSet<(&str, usize, usize)> = (now.project().items.iter())
        .flat_map(|it| it.links.iter().map(move |l| (it, l)))
        .filter(|(_, l)| changed_ids.contains(l.target.as_str()))
        .map(|(it, l)| (it.file.as_str(), l.line, l.col))
        .collect();
    // The rest of the check, wherever it is. What is about another item than the one
    // changed names it.
    let only = match (&delta.changed[..], &delta.added[..]) {
        ([one], []) | ([], [one]) => names(std::slice::from_ref(one)).pop(),
        _ => None,
    };
    let told = |ws: &Workspace| -> Result<Vec<Diagnostic>> {
        let scope = super::scope::Scope::resolve(ws, &[])?;
        Ok(super::check::diagnostics(ws, &scope, true, false))
    };
    let full = |d: &Diagnostic| {
        let about = d.item.as_ref().unwrap_or(&d.file);
        format!("{about}: {}", line_after_write(d))
    };
    let was: HashSet<String> = (told(before)?.iter())
        .map(|d| no_lines(&with_names(&full(d), &renamed)))
        .collect();
    let (mut errors, mut rest) = (Vec::new(), Vec::new());
    for d in told(now)? {
        let counted = match d.code {
            Code::StaleRef | Code::StaleQuery | Code::StaleTable => true,
            Code::SuspectLink => told_already.contains(&(d.file.as_str(), d.line, d.col)),
            _ => false,
        };
        let full = full(&d);
        if counted || was.contains(&no_lines(&full)) {
            continue;
        }
        let to = match d.severity {
            Severity::Error => &mut errors,
            Severity::Warning => &mut rest,
        };
        let line = match d.item.is_some() && d.item == only {
            true => line_after_write(&d),
            false => full,
        };
        if !to.contains(&line) {
            to.push(line);
        }
    }
    // The links before the text out of date, which a command puts right.
    let (suspect, stale): (Vec<_>, Vec<_>) =
        (counted.into_iter()).partition(|l| l.starts_with(SUSPECT));
    Ok(Edited {
        changed,
        findings: [errors, suspect, rest, stale].concat(),
        still: still_of(before, now, &changed_ids),
    })
}

/// What of the items changed from `before` to `now` is decided as before, with another content. An id that two items
/// have says not which was which: `check` names it, and nothing is said here.
pub fn still(before: &Workspace, now: &Workspace) -> Option<StillDecided> {
    let delta = Delta::between(before.snapshot(), now.snapshot());
    still_of(
        before,
        now,
        &delta.changed.iter().map(String::as_str).collect(),
    )
}

/// [`still`] of the items `changed`.
fn still_of(before: &Workspace, now: &Workspace, changed: &HashSet<&str>) -> Option<StillDecided> {
    let by_id = |ws: &'_ Workspace| -> HashMap<String, Option<usize>> {
        let mut all = HashMap::new();
        for (i, it) in ws.project().items.iter().enumerate() {
            if changed.contains(it.id.as_str()) {
                all.entry(it.id.clone())
                    .and_modify(|at| *at = None)
                    .or_insert(Some(i));
            }
        }
        all
    };
    let was = by_id(before);
    let twice = by_id(now);
    let mut all = Looked::default();
    for (i, it) in now.project().items.iter().enumerate() {
        if twice.get(&it.id) == Some(&Some(i))
            && let Some(Some(was)) = was.get(&it.id)
        {
            all.look((before, before.item(*was)), (now, it), &[]);
        }
    }
    all.told()
}

/// The items of `ws` that have an id, each with its name, in the project's order.
fn names_by_id(ws: &Workspace) -> impl Iterator<Item = (&str, String)> {
    let p = ws.project();
    (p.items.iter())
        .filter(|it| !it.id.is_empty())
        .map(|it| (it.id.as_str(), crate::graph::key_or_short(p, it)))
}

fn names_in_order(ws: &Workspace, ids: &[String]) -> Vec<String> {
    let ids: HashSet<&str> = ids.iter().map(String::as_str).collect();
    (names_by_id(ws))
        .filter(|(id, _)| ids.contains(id))
        .map(|(_, name)| name)
        .collect()
}

/// `line` with the items `renamed` (from, to) by their new names, whole words only: `SW-1`
/// is not in `SW-12`.
fn with_names(line: &str, renamed: &[(String, String)]) -> String {
    if !renamed.iter().any(|(was, _)| line.contains(was.as_str())) {
        return line.to_string();
    }
    let in_name = |c: char| c.is_alphanumeric() || c == '-' || c == '_';
    let mut out = String::with_capacity(line.len());
    let mut left = line;
    while let Some(c) = left.chars().next() {
        let starts = !out.ends_with(in_name);
        let found = renamed.iter().find(|(was, _)| {
            let after = left.strip_prefix(was.as_str());
            starts && after.is_some_and(|a| !a.starts_with(in_name))
        });
        match found {
            Some((was, name)) => {
                out.push_str(name);
                left = &left[was.len()..];
            }
            None => {
                out.push(c);
                left = &left[c.len_utf8()..];
            }
        }
    }
    out
}

/// `line` without the numbers of lines in it (`a.md:12`, `line 12`): text added above a
/// problem known before makes no new one.
fn no_lines(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    for c in line.chars() {
        if !(c.is_ascii_digit() && (out.ends_with(':') || out.ends_with("line "))) {
            out.push(c);
        }
    }
    out
}

/// How [`Workspace::findings`] says that links to an item are suspect.
const SUSPECT: &str = "warning[suspect-link]: ";

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="fa104e34-7b8b-4ecf-96c3-a64e80697676" type="unittest">
    /// What the check said before an edit is known again when the item it names has another
    /// key now, a longer key that starts with it left alone, and when only a line number in
    /// it moved.
    /// <tyr-link type="verifies" target="14604f34-d425-4d96-bcc7-a04fc99494fa"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_known_problem_is_known_again() {
        let renamed = [("SW-1".to_string(), "SW-7".to_string())];
        assert_eq!(
            with_names("SW-1: the link from T-1 to SW-1 (SW-12, XSW-1)", &renamed),
            "SW-7: the link from T-1 to SW-7 (SW-12, XSW-1)"
        );
        assert_eq!(
            no_lines("a.md:12: opened at line 3, ends"),
            no_lines("a.md:9: opened at line 14, ends")
        );
        assert_ne!(no_lines("asil 4"), no_lines("asil 5"));
    }
}
