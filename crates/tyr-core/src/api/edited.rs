//! What an edit made outside tyr, in the user's editor, did: the terminal UI's answer after
//! `e`, in the words of a write (what changed, and what `check` now says that it did not).

use std::collections::HashSet;

use super::delta::Delta;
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
}

/// What changed from `before` to `now`, two reads of one project.
pub fn edited(before: &Workspace, now: &Workspace) -> Result<Edited> {
    let delta = Delta::between(before.snapshot(), now.snapshot());
    let names = |ids: &[String]| {
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        let mut names: Vec<String> = ([now, before].iter())
            .flat_map(|ws| ws.named(&ids))
            .map(|(_, name)| name)
            .collect();
        names.truncate(ids.len());
        if names.len() > NAMED {
            let more = names.split_off(NAMED).len();
            names.push(format!("{more} more"));
        }
        names
    };
    let changed = (!delta.is_empty()).then(|| {
        super::activity::describe(
            &names(&delta.added),
            &names(&delta.changed),
            &names(&delta.removed),
            &delta.files,
        )
    });
    // The links to the items changed and the text out of date, as every write tells them.
    let ids: Vec<&str> = delta.changed.iter().map(String::as_str).collect();
    let as_writes = |ws: &Workspace| -> Result<Vec<String>> {
        let (each, mut lines) = ws.findings_each(&ids, true, false)?;
        let suspect = each.into_iter().flatten();
        lines.extend(suspect.filter(|l| l.starts_with(SUSPECT)));
        Ok(lines)
    };
    let counted = new_findings(&as_writes(before)?, as_writes(now)?);
    let suspect = counted.iter().any(|l| l.starts_with(SUSPECT));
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
    let line = |d: &Diagnostic| match &d.item {
        Some(i) if Some(i) == only.as_ref() => line_after_write(d),
        Some(i) => format!("{i}: {}", line_after_write(d)),
        None => format!("{}: {}", d.file, line_after_write(d)),
    };
    let was: HashSet<String> = (told(before)?.iter()).map(|d| no_lines(&line(d))).collect();
    let (mut errors, mut rest) = (Vec::new(), Vec::new());
    for d in told(now)? {
        let counted = match d.code {
            Code::StaleRef | Code::StaleQuery | Code::StaleTable => true,
            Code::SuspectLink => suspect,
            _ => false,
        };
        let to = match d.severity {
            Severity::Error => &mut errors,
            Severity::Warning => &mut rest,
        };
        let line = line(&d);
        if !counted && !was.contains(&no_lines(&line)) && !to.contains(&line) {
            to.push(line);
        }
    }
    // The links before the text out of date, which a command puts right.
    let (suspect, stale): (Vec<_>, Vec<_>) =
        (counted.into_iter()).partition(|l| l.starts_with(SUSPECT));
    Ok(Edited {
        changed,
        findings: [errors, suspect, rest, stale].concat(),
    })
}

/// `line` without the numbers of lines in it (`a.md:12`): text added above a problem known
/// before makes no new one.
fn no_lines(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    for c in line.chars() {
        if !(c.is_ascii_digit() && out.ends_with(':')) {
            out.push(c);
        }
    }
    out
}

/// How [`Workspace::findings`] says that links to an item are suspect.
const SUSPECT: &str = "warning[suspect-link]: ";
