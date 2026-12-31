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
            for (line, to) in found(ws, vcs.as_ref(), &file, &sides)? {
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

/// The conflicts in code that the merge `commit`, made on `sides`, committed and that the files
/// still hold: each file and line. None where a branch's commit is not there.
pub(in crate::api) fn committed(
    ws: &Workspace,
    vcs: &dyn Vcs,
    commit: &str,
    sides: &[String],
) -> Result<Vec<(String, usize)>> {
    let mut out = Vec::new();
    if marked(ws).is_empty() {
        return Ok(out);
    }
    // A file that a missing commit cannot show would look like one it lacks.
    for other in &sides[1..] {
        if vcs.common(&sides[0], other)?.is_none() {
            return Ok(out);
        }
    }
    for file in marked(ws) {
        let mut had = Vec::new();
        for side in sides {
            had.extend(vcs.read_at(Some(side), file)?);
        }
        let Some(text) = vcs.read_at(Some(commit), file)?.filter(|_| !had.is_empty()) else {
            continue;
        };
        // One written since is no conflict of the merge.
        if in_neither(&text, &had).is_empty() {
            continue;
        }
        let mut since = had.clone();
        since.push(text);
        let now = found(ws, vcs, file, &had)?;
        let new = found(ws, vcs, file, &since)?;
        out.extend(
            (now.into_iter())
                .filter(|l| !new.contains(l))
                .map(|(line, _)| (file.clone(), line)),
        );
    }
    Ok(out)
}

fn marked(ws: &Workspace) -> &[String] {
    match ws.project().model.vcs {
        Some(_) => &ws.project().marked,
        None => &[],
    }
}

/// The conflicts of `file` as it is that no side had, but for those that the scan reports.
fn found(
    ws: &Workspace,
    vcs: &dyn Vcs,
    file: &str,
    sides: &[String],
) -> Result<Vec<(usize, usize)>> {
    let text = vcs.read_at(None, file)?.unwrap_or_default();
    let told = |line: usize| {
        (ws.project().diagnostics.iter())
            .any(|d| d.code == Code::ConflictMarker && d.file == file && d.line == line)
    };
    let mut out = in_neither(&text, sides);
    out.retain(|(line, _)| !told(*line));
    Ok(out)
}
