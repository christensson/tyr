//! The own links of an item that is split: which part keeps each ([`dealt`], for the UIs), and
//! that those reviewed with its old text lose their review, since that text is gone (ADR 0064),
//! for `create --like --prose` too.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use super::pieces::Answer;
use super::{Changes, SplitArgs, Way};
use crate::api::Workspace;
use crate::api::create::like::{self, LikeLink};
use crate::edit::{Change, ItemChanges};
use crate::graph::ItemRef;
use crate::model::Direction;
use crate::review::{self, LinkReview};
use crate::scan::Link;
use crate::users::Listed;
use crate::{Result, bail};

/// A link of the item that somebody is asked about: which part keeps it.
pub(super) struct Dealt {
    pub to: ItemRef,
    /// Up or down.
    pub way: Way,
    /// As a new item gets it: without a fingerprint.
    pub link: LikeLink,
    /// As it is written, once for each time the item has it.
    written: Vec<Link>,
}

/// The links of item `i` that each part may keep: those upstream that a new item like it takes,
/// where there are two or more, since of a single one there is nothing to choose; and those
/// downstream, such as its tests. The others stay: to an obsolete item, or to one not found.
pub(super) fn dealt(ws: &Workspace, i: usize) -> Vec<Dealt> {
    let (it, w) = (ws.item(i), ws.snapshot().world());
    let targets = like::targets(&w, i);
    let mut written: HashMap<(String, ItemRef), Vec<Link>> = HashMap::new();
    for (l, to) in it.links.iter().zip(&targets) {
        if let Some(to) = to {
            let at = written.entry((l.link_type.clone(), *to)).or_default();
            at.push(l.clone());
        }
    }
    let mut to_one = |way: Way, to: ItemRef, link: LikeLink| Dealt {
        written: (written.remove(&(link.link_type.clone(), to))).unwrap_or_default(),
        to,
        way,
        link,
    };
    let up = like::taken(ws, i).links.into_iter();
    let mut out: Vec<Dealt> = up.map(|l| to_one(Way::Up, l.at, l)).collect();
    if out.len() < 2 {
        out.clear();
    }
    let model = &ws.project().model;
    let mut seen: HashSet<(&str, ItemRef)> = HashSet::new();
    for (l, to) in it.links.iter().zip(&targets) {
        let Some(to) = to.filter(|to| *to != ItemRef::local(i)) else {
            continue;
        };
        let down = model.has_link(&l.link_type)
            && model.direction(&l.link_type, &it.item_type, &w.type_name(to, 0)) == Direction::Down;
        if down
            && seen.insert((&l.link_type, to))
            && let Ok(link) = like::link_too(ws, &w, it, l, to)
        {
            out.push(to_one(Way::Down, to, link));
        }
    }
    out
}

/// What was said of the own links of the item: which each new one gets, and which the item loses.
#[derive(Default)]
pub(super) struct Said {
    /// For each new item; `None` where nothing was asked: what an item like it takes.
    pub new: Option<Vec<Vec<LikeLink>>>,
    pub gone: Vec<Link>,
    /// How many stay, went and are at both.
    pub counts: [usize; 3],
}

/// What `args` say of the own links of item `i`, called `name`, that `made` new items come of.
/// Refused where these are not the ones shown, a target changed since, or one that nothing would
/// ask about later was not answered.
pub(super) fn said(ws: &Workspace, i: usize, name: &str, args: &SplitArgs) -> Result<Said> {
    let rows = dealt(ws, i);
    let mut answers = vec![None; rows.len()];
    let places: HashMap<_, usize> = (rows.iter().enumerate())
        .map(|(k, d)| {
            let to = &d.link.to;
            ((&to.id, &to.project, &d.link.link_type), k)
        })
        .collect();
    for a in args.links.iter().filter(|a| a.own) {
        let of = (&a.from, &a.project, &a.link_type);
        let Some(&k) = places.get(&of) else {
            bail!(
                Conflict,
                "the '{}' links of {name} are others by now; look at the split again",
                a.link_type
            );
        };
        if answers[k].replace(a).is_some() {
            let words = rows[k].link.words();
            bail!(InvalidInput, "{words} is answered twice");
        }
    }
    let mut out = Said::default();
    if rows.is_empty() {
        return Ok(out);
    }
    let made = args.each.len().max(1);
    // Where there is a single link upstream, all have it.
    let all = match rows.iter().any(|d| d.way == Way::Up) {
        true => Vec::new(),
        false => like::taken(ws, i).links,
    };
    let mut new = vec![all; made];
    let mut open = Vec::new();
    for (d, a) in rows.into_iter().zip(answers) {
        let words = d.link.words();
        let Some(a) = a else {
            bail!(
                Conflict,
                "{name} has {words}, which was not asked about before; look at the split again"
            );
        };
        let (answer, to) = match a.answer {
            Some(answer) => {
                ws.check_shown(d.to, &a.expected)?;
                (answer, super::parts(a, answer, args.each.len(), &words)?)
            }
            None if !d.link.review => {
                open.push(words);
                continue;
            }
            None if d.way == Way::Up => (Answer::Both, (0..made).collect()),
            None => (Answer::Stays, Vec::new()),
        };
        out.counts[answer as usize] += 1;
        for k in to {
            new[k].push(d.link.clone());
        }
        if !answer.stays() {
            out.gone.extend(d.written);
        }
    }
    if !open.is_empty() {
        bail!(
            InvalidInput,
            "say which part keeps {}: nothing will ask later, since the model does not review \
             these links",
            open.join(", ")
        );
    }
    out.new = Some(new);
    Ok(out)
}

/// The changes that take the links `gone` off their item.
pub(super) fn without(gone: &[Link]) -> Vec<Change> {
    let mut seen: Vec<(&str, &str, &Option<String>)> = Vec::new();
    let mut out = Vec::new();
    for l in gone {
        let one = (l.link_type.as_str(), l.target.as_str(), &l.project);
        if !seen.contains(&one) {
            seen.push(one);
            out.push(Changes::unlink(l));
        }
    }
    out
}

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

/// The links of item `i` that a review looks at, by their type and target, and whether each waits
/// for one.
pub(super) fn reviews(ws: &Workspace, i: usize) -> Vec<(String, ItemRef, bool)> {
    (links(ws, i).into_iter())
        .filter_map(|(t, to, r)| Some((t, to, r?.word().is_some())))
        .collect()
}

/// How many links of item `i` need a review, and how to remove the first of them.
pub(in crate::api) fn to_review(ws: &Workspace, i: usize) -> (usize, Option<String>) {
    let mut waiting = links(ws, i);
    waiting.retain(|(_, _, r)| r.is_some_and(|r| r.word().is_some()));
    let hint = waiting.first().map(|(link_type, to, _)| {
        let (from, to) = (ws.name_across(ItemRef::local(i)), ws.name_across(*to));
        let command = crate::api::unlink_command(&from, link_type, &to);
        crate::hint!("one that no longer fits: `{}`", command)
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
