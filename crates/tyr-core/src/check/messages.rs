//! What `check` says of links, references' targets and copies, and what to do about them:
//! a text per diagnostic, for links within the project and into another alike.

use std::collections::BTreeMap;

use super::diag;
use crate::diagnostic::{Code, Diagnostic, Severity};
use crate::graph::World;
use crate::scan::{Item, Project};

/// The files with an unresolved merge conflict, of each project of the world: found once
/// for a check. While one is open, no message gives a command that takes the reader's word
/// for what stands there.
pub(crate) struct Conflicts<'a>(Vec<BTreeMap<&'a str, usize>>);

impl<'a> Conflicts<'a> {
    pub(crate) fn of(w: &World<'a>) -> Conflicts<'a> {
        Conflicts(
            (w.members.iter())
                .map(|m| m.map(|m| m.project.open_conflicts()).unwrap_or_default())
                .collect(),
        )
    }

    /// The end of a message on an item that project `k` lacks, when a conflict there may
    /// hide it; `pid`: its id, when it is not the opened project.
    pub(crate) fn hiding(&self, k: usize, pid: Option<&str>) -> Option<String> {
        let files = self.0.get(k)?;
        let first = files.keys().next()?;
        let (what, there) = match pid {
            Some(pid) => (
                format!("is not in project '{pid}' as found here"),
                " of that project",
            ),
            None => ("is not read".to_string(), ""),
        };
        Some(match files.len() - 1 {
            0 => format!(
                "which {what}: {first}{there} holds an unresolved merge conflict, which may \
                 hide it. Resolve that first"
            ),
            n => format!(
                "which {what}: {first} and {n} more{there} hold unresolved merge conflicts, \
                 which may hide it. Resolve them first"
            ),
        })
    }

    /// The end of a message on a link to `target` (as the message names it: `to`) of
    /// project `k`, when its file holds a conflict; `pid` as for [`Conflicts::hiding`].
    fn around(&self, k: usize, pid: Option<&str>, target: &Item, to: &str) -> Option<String> {
        self.0.get(k)?.get(target.file.as_str())?;
        let there = match pid {
            Some(pid) => format!(" of project '{pid}'"),
            None => String::new(),
        };
        Some(format!(
            "{}{there}, which holds {to}, has an unresolved merge conflict. Resolve that first, \
             then judge the link",
            target.file
        ))
    }

    /// As [`Conflicts::around`], for `it` of the opened project, which holds the link.
    fn own(&self, it: &Item) -> Option<String> {
        self.0.first()?.get(it.file.as_str())?;
        Some(format!(
            "{}, which holds the link, has an unresolved merge conflict. Resolve that first, \
             then judge the link",
            it.file
        ))
    }
}

/// Where a link's target is: a project of the world by its place there, and its id when it is
/// not the opened one.
#[derive(Clone, Copy)]
pub(super) struct There<'a> {
    pub project: &'a Project,
    pub graph: &'a crate::graph::Graph,
    pub k: usize,
    pub pid: Option<&'a str>,
    pub conflicts: &'a Conflicts<'a>,
}

impl There<'_> {
    /// `it`, an item there, as a message names it and as a command does.
    fn names(&self, it: &Item) -> (String, String) {
        let name = crate::graph::unique_name(self.project, self.graph, it);
        match self.pid {
            Some(pid) => (name.clone(), format!("{pid}:{name}")),
            None => (name.clone(), name),
        }
    }

    /// For a link of `it` (of the opened project) to `target`: the conflict in the way.
    fn conflict(&self, it: &Item, target: &Item, to: &str) -> Option<String> {
        (self.conflicts.around(self.k, self.pid, target, to)).or_else(|| self.conflicts.own(it))
    }
}

/// For a link of a reviewed type written in `it` (of `src`) to `target` (of `dst`): a
/// fingerprint tyr cannot read, a suspect link, or one never reviewed. Nothing for other
/// link types, from an obsolete item, or for a link that is not reviewable (an obsolete
/// target, a link the model does not allow): that one is retargeted or removed.
pub(super) fn review_diags(
    out: &mut Vec<Diagnostic>,
    (src, src_graph): (&Project, &crate::graph::Graph),
    it: &Item,
    l: &crate::scan::Link,
    there: &There,
    target: &Item,
) {
    if it.obsolete
        || !src.model.reviewed_type(&l.link_type)
        || crate::review::not_reviewable(src, it, l, target).is_some()
    {
        return;
    }
    let from = crate::graph::unique_name(src, src_graph, it);
    let (to, to_command) = there.names(target);
    let conflict = there.conflict(it, target, &to);
    if let Some(r) = &l.reviewed
        && !crate::review::is_fingerprint(r)
    {
        out.push(diag(
            it,
            l.line,
            l.col,
            Severity::Error,
            Code::MalformedTag,
            match conflict {
                Some(c) => {
                    format!("reviewed=\"{r}\" is not a fingerprint (v2:sha256: and hex digits): {c}")
                }
                None => format!(
                    "reviewed=\"{r}\" is not a fingerprint (v2:sha256: and hex digits): read \
                     both items, then confirm the link again (`tyr review {from} --to {to_command}`)"
                ),
            },
        ));
        return;
    }
    match crate::review::link_review(&src.model, l, target, &there.project.model) {
        Some(crate::review::LinkReview::Suspect) => out.push(diag(
            it,
            l.line,
            l.col,
            Severity::Warning,
            Code::SuspectLink,
            match conflict {
                Some(c) => format!("'{}' link to {to} is suspect: {c}", l.link_type),
                None => {
                    // Another project's copy may be older than the review, not newer.
                    let why = match there.pid {
                        Some(pid) => format!(
                            "{to} reads otherwise in project '{pid}' as found here than when the \
                             link was reviewed. Is that copy up to date (`tyr projects`)? Then \
                             see"
                        ),
                        None => format!("{to} changed since the link was reviewed. See"),
                    };
                    format!(
                        "'{}' link to {to} is suspect: {why} what changed (`tyr review --list \
                         --to {to_command}`); if the link still holds, confirm it (`tyr review \
                         {from} --to {to_command}`)",
                        l.link_type
                    )
                }
            },
        )),
        Some(crate::review::LinkReview::Current)
            if l.reviewed
                .as_deref()
                .is_some_and(crate::review::is_old_form) =>
        {
            out.push(diag(
                it,
                l.line,
                l.col,
                Severity::Warning,
                Code::OldFingerprint,
                format!(
                    "'{}' link to {to} records its fingerprint in an older form; the link \
                     stays reviewed, and `tyr check --fix` writes it in the current form",
                    l.link_type
                ),
            ))
        }
        Some(crate::review::LinkReview::Unreviewed) => out.push(diag(
            it,
            l.line,
            l.col,
            Severity::Warning,
            Code::UnreviewedLink,
            match conflict {
                Some(c) => format!("'{}' link to {to} has not been reviewed: {c}", l.link_type),
                None => format!(
                    "'{}' link to {to} has not been reviewed: read both items, then confirm it \
                     (`tyr review {from} --to {to_command}`)",
                    l.link_type
                ),
            },
        )),
        _ => {}
    }
}

/// `dangling-link`: the link `l` of `it` (`from` in commands) to an item that is not
/// `there`. An item lost, or a copy of the project that is behind, is likelier than a wrong
/// link, so removing the link comes last and is named as the loss it is.
pub(super) fn dangling_link(l: &crate::scan::Link, it: &Item, from: &str, there: &There) -> String {
    if let Some(hidden) = there.conflicts.hiding(there.k, there.pid) {
        return format!("link '{}' points to {}, {hidden}", l.link_type, l.target);
    }
    if let Some(c) = there.conflicts.own(it) {
        return format!(
            "link '{}' points to {}, which is not found, but {c}",
            l.link_type, l.target
        );
    }
    let there = match there.pid {
        Some(pid) => format!(
            "is not in project '{pid}' as found here. Is that copy up to date (`tyr projects` \
             shows where it is and its commit)? If it is, link what took the item's place,"
        ),
        None => "no item here has. If the item was lost in an edit or a merge, bring it back; \
                 if another took its place, link that one instead;"
            .to_string(),
    };
    format!(
        "link '{}' points to {}, which {there} or remove the link, which ends this trace \
         (`tyr unlink {from} {} {}`)",
        l.link_type, l.target, l.link_type, l.target
    )
}

/// `link-to-obsolete`: the link `l` of `it` (`from` in commands) to the item `target` `there`, and its remedy.
pub(super) fn obsolete_message(
    l: &crate::scan::Link,
    it: &Item,
    from: &str,
    there: &There,
    target: &Item,
) -> String {
    let (name, to) = there.names(target);
    let shown = match there.pid {
        Some(pid) => format!("{name} in project '{pid}'"),
        None => name.clone(),
    };
    if let Some(c) = there.conflict(it, target, &name) {
        return format!(
            "'{}' link to {shown}, which is obsolete as read here, but {c}",
            l.link_type
        );
    }
    let first = match there.pid {
        Some(_) => " as found here. Is that copy up to date (`tyr projects`)? If it is,",
        None => ":",
    };
    format!(
        "'{}' link to {shown}, which is obsolete{first} link the item that replaced it, then remove \
         this link (`tyr unlink {from} {} {to}`); without a replacement, removing it ends this \
         trace",
        l.link_type, l.link_type
    )
}

/// That `it` has the id of the earlier item `first`, and the ways out: a command for each of
/// the two that `delete` takes (Markdown items), whichever is to go.
pub(super) fn duplicate_id(project: &Project, first: &Item, it: &Item) -> String {
    let deletes: Vec<String> = ([it, first].iter())
        .filter(|x| {
            let ft = project.model.file_type_for(&x.path);
            ft.is_some_and(|ft| ft.is_markdown())
        })
        .map(|x| match x.location() {
            at if at.contains(' ') => format!("`tyr delete \"{at}\"`"),
            at => format!("`tyr delete {at}`"),
        })
        .collect();
    let which = match deletes.is_empty() {
        true => String::new(),
        false => format!(" ({})", deletes.join(" or ")),
    };
    let differ = match first.hash() == it.hash() {
        true => "",
        false => ", and the two differ",
    };
    format!(
        "id {} is also used at {}{differ}: delete one of the two{which}, or give this one an id of its own (remove `id=\"…\"` from its tag, then `tyr check --fix`)",
        it.short_id(),
        first.location()
    )
}
