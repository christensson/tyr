//! The own links of an item that is split: those reviewed with its old text lose their review,
//! since that text is gone (ADR 0064). For the UIs' split and for `create --like --prose`.

use std::collections::HashMap;
use std::path::PathBuf;

use crate::Result;
use crate::api::Workspace;
use crate::edit::{Change, ItemChanges};
use crate::graph::ItemRef;
use crate::model::Direction;
use crate::review::{self, LinkReview};
use crate::users::Listed;

/// The reviews that a split takes away, as they were before it.
pub(in crate::api) struct Own {
    fingerprint: String,
    /// The links with a review, by their place among the item's links. One known to be suspect
    /// is not among them; one whose target cannot be compared now, such as an item of a project
    /// that is not available, is, since its review would count once it can be.
    reviewed: Vec<usize>,
}

impl Own {
    /// Of item `i`, before the split.
    pub(in crate::api) fn before(ws: &Workspace, i: usize) -> Own {
        let (it, model) = (ws.item(i), &ws.project().model);
        let (w, me) = (ws.snapshot().world(), ItemRef::local(i));
        let targets: HashMap<usize, ItemRef> = (w.edges(me).iter())
            .filter(|e| e.outgoing)
            .map(|e| (e.link, e.other))
            .collect();
        let suspect = |n: usize, l: &crate::scan::Link| {
            let to = targets.get(&n).copied();
            let to = to.or_else(|| crate::linktext::by_key(&w, 0, l));
            to.is_some_and(|to| {
                w.member(to.project).is_some_and(|m| {
                    review::link_review(model, l, w.item(to), &m.project.model)
                        == Some(LinkReview::Suspect)
                })
            })
        };
        let reviewed = (it.links.iter().enumerate())
            .inspect(|_| {
                #[cfg(test)]
                crate::growth::step();
            })
            .filter(|(_, l)| model.reviewed_type(&l.link_type))
            .filter(|(_, l)| l.reviewed.as_deref().is_some_and(review::is_fingerprint))
            .filter(|(n, l)| !suspect(*n, l))
            .map(|(n, _)| n)
            .collect();
        Own {
            fingerprint: review::fingerprint(model, it),
            reviewed,
        }
    }

    /// The change that takes the reviews off the links of the item, which is `i` now; `None`
    /// where it reads as it did, or has none.
    pub(in crate::api) fn gone(self, ws: &Workspace, i: usize) -> Option<(PathBuf, ItemChanges)> {
        let it = ws.item(i);
        let changed = review::fingerprint(&ws.project().model, it) != self.fingerprint;
        (changed && !self.reviewed.is_empty()).then(|| {
            let changes = vec![Change::Unreviewed(self.reviewed)];
            let id = it.id.clone();
            (it.path.clone(), ItemChanges { id, changes })
        })
    }

    /// Write [`Own::gone`] by itself.
    pub(in crate::api) fn write(self, ws: &mut Workspace, i: usize) -> Result<()> {
        if let Some(change) = self.gone(ws, i) {
            crate::edit::change_files(&ws.project().model, vec![change])?;
            ws.refresh_written()?;
        }
        Ok(())
    }
}

/// The links of item `i` to others that are there: which type each is of, its target, and
/// where it stands, `None` for one no review looks at.
fn links(ws: &Workspace, i: usize) -> Vec<(String, ItemRef, Option<LinkReview>)> {
    let (w, me) = (ws.snapshot().world(), ItemRef::local(i));
    let listed = Listed::new(&w);
    (w.edges(me).iter())
        .filter(|e| e.outgoing && listed.sees(e.other.project) && !w.item(e.other).obsolete)
        .map(|e| {
            let link_type = w.link(e).link_type.clone();
            (link_type, e.other, review::edge_review(&w, me, e))
        })
        .collect()
}

/// How many links of item `i` a review looks at, and how many of them wait for one.
pub(super) fn counted(ws: &Workspace, i: usize) -> (usize, usize) {
    let all: Vec<LinkReview> = links(ws, i).into_iter().filter_map(|l| l.2).collect();
    let waiting = all.iter().filter(|r| r.word().is_some()).count();
    (all.len(), waiting)
}

/// How many links of item `i` need a review, and how to remove the first of them.
pub(in crate::api) fn to_review(ws: &Workspace, i: usize) -> (usize, Option<String>) {
    let mut waiting = links(ws, i);
    waiting.retain(|(_, _, r)| r.is_some_and(|r| r.word().is_some()));
    let hint = waiting.first().map(|(link_type, to, _)| {
        let (from, to) = (ws.name_across(ItemRef::local(i)), ws.name_across(*to));
        let command = crate::api::unlink_command(&from, link_type, &to);
        format!("one that no longer fits: `{command}`")
    });
    (waiting.len(), hint)
}

/// The types of the links from item `old` to items downstream, such as its tests, of which
/// `new` has none: `F-2 has no tested_by link; F-1 has 2`.
pub(in crate::api) fn lacks(ws: &Workspace, old: usize, new: usize) -> Vec<String> {
    let w = ws.snapshot().world();
    let (model, me) = (&ws.project().model, ItemRef::local(old));
    let mut down: Vec<(String, usize)> = Vec::new();
    for (link_type, to, _) in links(ws, old) {
        let of = (&ws.item(old).item_type, w.type_name(to, 0));
        if model.direction(&link_type, of.0, &of.1) != Direction::Down {
            continue;
        }
        match down.iter_mut().find(|(t, _)| *t == link_type) {
            Some((_, n)) => *n += 1,
            None => down.push((link_type, 1)),
        }
    }
    let (a, b) = (ws.name_across(ItemRef::local(new)), ws.name_across(me));
    (down.into_iter())
        .filter(|(t, _)| !ws.item(new).links.iter().any(|l| l.link_type == *t))
        .map(|(t, n)| format!("{a} has no {t} link; {b} has {n}"))
        .collect()
}

#[cfg(test)]
mod tests;
