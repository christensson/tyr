//! A merge conflict in a code block: an example in a guide, unless a merge left it there. Only
//! git can tell, by what the branches had; it is asked where such a block stands in a file.

use super::Scope;
use crate::Result;
use crate::api::Workspace;
use crate::diagnostic::{Code, Diagnostic, Severity};
use crate::scan::in_neither;
use crate::vcs::Vcs;

/// The conflicts in code that a merge under way left in the files of `scope`, as errors: none
/// without version control. Not kept with the snapshot's check: a commit ends the merge and
/// changes no file.
pub(super) fn left(ws: &Workspace, scope: &Scope) -> Vec<Diagnostic> {
    let there = || -> Result<Vec<Diagnostic>> {
        let mut out = Vec::new();
        let marked: Vec<String> = (marked(ws).iter())
            .filter(|f| scope.contains(f))
            .cloned()
            .collect();
        if marked.is_empty() {
            return Ok(out);
        }
        let vcs = ws.vcs()?;
        for (file, sides) in vcs.joined_files(&marked)? {
            for (line, to) in found(ws, &file, &sides) {
                out.push(Diagnostic {
                    item: None,
                    file: file.clone(),
                    line,
                    col: 1,
                    severity: Severity::Error,
                    code: Code::ConflictMarker,
                    message: format!(
                        "a merge conflict in code is not resolved (to line {to}): keep one side, \
                         or both joined, and delete the marker lines; an example of your own is \
                         none once the merge is committed"
                    ),
                });
            }
        }
        Ok(out)
    };
    // Without git, or where it cannot answer, it is an example, as without `vcs`.
    there().unwrap_or_default()
}

/// A file in which a merge committed a conflict in code, as the merge and the commits it was
/// made on have it.
#[derive(Clone)]
pub(in crate::api) struct Committed {
    file: String,
    text: String,
    sides: Vec<String>,
}

/// The files in which the merge `commit`, made on `sides`, committed a conflict in code: always
/// the same for the same files with such a block ([`marked`]). Not one that a branch does not
/// have by this name: it may have it by another. None where a branch's commit is not there.
pub(in crate::api) fn committed(
    ws: &Workspace,
    vcs: &dyn Vcs,
    commit: &str,
    sides: &[String],
) -> Result<Vec<Committed>> {
    let mut out = Vec::new();
    for file in marked(ws) {
        let mut had = Vec::new();
        for side in sides {
            had.extend(vcs.read_at(Some(side), file)?);
        }
        if had.len() < sides.len() {
            continue;
        }
        let text = vcs.read_at(Some(commit), file)?.unwrap_or_default();
        if !in_neither(&text, &had).is_empty() {
            out.push(Committed {
                file: file.clone(),
                text,
                sides: had,
            });
        }
    }
    Ok(out)
}

/// Those of `committed` that the files still hold: each file and line.
pub(in crate::api) fn still(ws: &Workspace, committed: &[Committed]) -> Vec<(String, usize)> {
    let mut out = Vec::new();
    for c in committed {
        let now = found(ws, &c.file, &c.sides);
        // One written since is no conflict of the merge.
        let since = [&c.sides[..], std::slice::from_ref(&c.text)].concat();
        let new = found(ws, &c.file, &since);
        out.extend(
            (now.into_iter())
                .filter(|l| !new.contains(l))
                .map(|(line, _)| (c.file.clone(), line)),
        );
    }
    out
}

/// The files that hold what looks like a conflict in code; none without version control, nor in
/// a version, whose files are not those that git joins.
pub(in crate::api) fn marked(ws: &Workspace) -> &[String] {
    match ws.project().model.vcs {
        Some(_) if ws.held.is_none() => &ws.project().marked,
        _ => &[],
    }
}

/// The conflicts of `file` as it is that no side had, but for those that the scan reports.
fn found(ws: &Workspace, file: &str, sides: &[String]) -> Vec<(usize, usize)> {
    let path = ws.project().model.root.join(file);
    let text = crate::store::read_if_present(&path).ok().flatten();
    let told = |line: usize| {
        (ws.project().diagnostics.iter())
            .any(|d| d.code == Code::ConflictMarker && d.file == file && d.line == line)
    };
    let mut out = in_neither(&text.unwrap_or_default(), sides);
    out.retain(|(line, _)| !told(*line));
    out
}
