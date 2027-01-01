//! What retiring or deleting items means for the projects that use this one: the findings
//! `obsolete` and `delete` add about links written there. Only of the projects the opened
//! model lists (`users::Listed`). And what the project that opened this one says of its own links
//! here, after any write (`home_findings`).

use super::{Access, Workspace, point_command, unlink_command};
use crate::graph::{ItemRef, key_or_short, unique_name};
use crate::resolver::Locations;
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

    /// Opened as an external (`--project`): what the links of the project that opened it
    /// say about the items `targets` (each an id and how to name it), which cannot be seen from
    /// here (ADR 0013). The opening project alone is read, from its files as they are now, and
    /// none of the others it lists; this one stands for itself, so a caller that wrote refreshes
    /// it first. Nothing for a project opened by itself, or when the opening project cannot be
    /// read.
    pub(crate) fn home_findings(&self, targets: &[(String, String)]) -> Vec<String> {
        let (Some(dir), Some(pid)) = (&self.home_dir, self.project().model.id.as_deref()) else {
            return Vec::new();
        };
        if targets.is_empty() {
            return Vec::new();
        }
        let alone = Locations {
            skip: true,
            ..self.locations.clone()
        };
        match Workspace::open_in(dir, Access::ReadOnly, alone) {
            Ok(home) => said_by_home(&home, self, pid, targets),
            Err(_) => Vec::new(),
        }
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

/// What the links of `home`, the opened project, say about the items `targets` of `there`, its
/// external `pid`, each given as its id and its name: a link that is suspect, points to an item
/// that is gone, or to an obsolete one; as `findings` lines naming `home`.
fn said_by_home(
    home: &Workspace,
    there: &Workspace,
    pid: &str,
    targets: &[(String, String)],
) -> Vec<String> {
    let here = match home.project().model.id.as_deref() {
        Some(id) => format!("in project '{id}'"),
        None => "in the project that uses it".to_string(),
    };
    let mut out = Vec::new();
    for (id, name) in targets {
        let target = crate::scan::canonical_id(id);
        let mut suspect: Vec<String> = Vec::new();
        for it in home.project().items.iter().filter(|it| !it.obsolete) {
            let from = crate::graph::unique_name(home.project(), home.graph(), it);
            for l in it.links.iter().filter(|l| {
                l.project.as_deref() == Some(pid) && crate::scan::canonical_id(&l.target) == target
            }) {
                let Some(&t) = there.graph().by_id.get(&target) else {
                    out.push(crate::hint!(
                        "error[dangling-link]: {here}, {from}'s '{}' link points to {name}, \
                         which is gone: link what took its place, or remove the link, which ends \
                         that trace (`{}`)",
                        l.link_type,
                        unlink_command(&from, &l.link_type, &l.target)
                    ));
                    continue;
                };
                let t = &there.project().items[t];
                if t.obsolete {
                    let to = format!("{pid}:{name}");
                    out.push(crate::hint!(
                        "warning[link-to-obsolete]: {here}, the '{}' link from {from} to {name} \
                         is to an obsolete item: point it at the item that replaced it (`{}`); \
                         without a replacement, removing it (`{}`) ends that trace",
                        l.link_type,
                        point_command(std::slice::from_ref(&from), Some(&l.link_type), &to),
                        unlink_command(&from, &l.link_type, &to)
                    ));
                } else if crate::review::link_review(
                    &home.project().model,
                    l,
                    t,
                    &there.project().model,
                ) == Some(crate::review::LinkReview::Suspect)
                    && !suspect.contains(&from)
                {
                    suspect.push(from.clone());
                }
            }
        }
        suspect.sort();
        match suspect.as_slice() {
            [] => {}
            [one] => out.push(crate::hint!(
                "warning[suspect-link]: {here}, the link from {one} to {name} is suspect now \
                 (`tyr review {} --to {}` once it is checked)",
                super::name_word(one),
                super::name_word(name)
            )),
            many => out.push(format!(
                "warning[suspect-link]: {here}, {} links to {name} are suspect now, from {} \
                 (`tyr review --list`)",
                many.len(),
                many.join(", ")
            )),
        }
    }
    out
}

#[cfg(test)]
mod tests;
