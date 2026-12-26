//! What retiring or deleting items means for the projects that use this one: the findings
//! `obsolete` and `delete` add about links written there. Only of the projects the opened
//! model lists (`users::Listed`).

use super::Workspace;
use crate::graph::{ItemRef, key_or_short, unique_name};
use crate::users::{Listed, in_unavailable};

/// How many linking items a finding names.
const NAMED: usize = 5;

impl Workspace {
    /// For the items `gone` (each an id and its name), which were just retired or deleted:
    /// one line per listed project with links to a retired one, and one for the listed
    /// projects that are not available, where links to any of them may be. The project that
    /// opened this one says its own (`home_findings`).
    pub(crate) fn findings_of_users(&self, gone: &[(String, String)]) -> Vec<String> {
        let mut out = Vec::new();
        // Without an id no other project can link here.
        if gone.is_empty() || self.project().model.id.is_none() {
            return out;
        }
        let w = self.snapshot().world();
        let listed = Listed::new(&w);
        for (id, name) in gone {
            let Some(&i) = self.graph().by_id.get(id) else {
                continue;
            };
            let from: Vec<ItemRef> = (w.edges(ItemRef::local(i)).into_iter())
                .filter(|e| !e.outgoing && !e.other.is_local() && !w.item(e.other).obsolete)
                .map(|e| e.other)
                .collect();
            for &k in &listed.loaded {
                let (Some(m), Some(pid)) = (w.member(k), w.ids[k]) else {
                    continue;
                };
                if self.home_dir() == Some(m.project.model.root.as_path()) {
                    continue;
                }
                let links = from.iter().filter(|r| r.project == k).count();
                let mut names: Vec<String> = Vec::new();
                for r in from.iter().filter(|r| r.project == k) {
                    let n = unique_name(m.project, m.graph, w.item(*r));
                    if !names.contains(&n) {
                        names.push(n);
                    }
                }
                let more = names.len().saturating_sub(NAMED);
                names.truncate(NAMED);
                let and = match more {
                    0 => String::new(),
                    n => format!(" and {n} more"),
                };
                let (links, are) = match links {
                    0 => continue,
                    1 => ("the link".to_string(), "is to an obsolete item now"),
                    n => (format!("{n} links"), "are to an obsolete item now"),
                };
                out.push(format!(
                    "warning[link-to-obsolete]: in project '{pid}', {links} to {name} {are}, from {}{and} (`tyr --project {pid} check`)",
                    names.join(", ")
                ));
            }
        }
        if !listed.unavailable.is_empty() {
            let names: Vec<&str> = gone.iter().map(|(_, n)| n.as_str()).collect();
            out.push(format!(
                "warning[external-unavailable]: links to {} may be {}",
                names.join(", "),
                in_unavailable(&listed.unavailable)
            ));
        }
        out
    }

    /// The item `r` as a message names it: another project's as `PROJECT:KEY`.
    pub(crate) fn name_across(&self, r: ItemRef) -> String {
        let w = self.snapshot().world();
        let Some(m) = w.member(r.project) else {
            return String::new();
        };
        let name = key_or_short(m.project, w.item(r));
        match w.ids[r.project].filter(|_| !r.is_local()) {
            None => name,
            Some(p) if Listed::new(&w).sees(r.project) => format!("{p}:{name}"),
            // One only an external lists is no business of this one.
            Some(_) => "an item of a project that this one's model does not list".into(),
        }
    }
}
