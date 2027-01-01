//! `tyr review --undo`: a review taken back. The link gets the mark it had before
//! ([`marks_before`]), so that Review shows again what changed since then, or none.
//!
//! What must hold: **afterwards the link waits for review.** A mark of before that is the
//! target's text of now is left out, and what the edit made is judged once more before anything
//! is written.

use serde::{Deserialize, Serialize};

use super::{OPT_IN, ReviewArgs, ReviewLink, ReviewResult, ReviewSkip, is_path};
use crate::api::history::{Mark, marks_before};
use crate::api::{Workspace, command_word};
use crate::edit::{Change, FilesPlan, ItemChanges, plan_files};
use crate::error::ErrorKind::{Internal, NotAllowed};
use crate::graph::ItemRef;
use crate::review::{LinkReview, is_fingerprint, link_review, not_reviewable};
use crate::{Result, bail, err};

/// What a UI says after a mark it can take back.
pub const TAKES_BACK: &str = "U takes it back";
/// What `U` says with no mark of this window left.
pub const NONE_LEFT: &str = "no review made here is left to take back";
/// What it adds where the list does not show the link that waits again.
pub const NOT_SHOWN: &str = "not among the links shown";

/// Whether a refusal of `U` (an error of `kind`) is for good: the mark made here is not there
/// any more or cannot be taken back. After another one, such as a file that holds a merge
/// conflict, a project locked by another writer or one not there for now (the server's
/// `not-found`), `U` may try the same mark again.
pub fn for_good(kind: &str) -> bool {
    [NotAllowed, Internal].iter().any(|k| k.name() == kind)
}

/// A mark that a UI made, as the answer of the review gave it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Made {
    /// The id of the item the link is written in.
    pub item: String,
    #[serde(rename = "type")]
    pub link_type: String,
    /// The target's id, and its project for one of another project.
    pub target: String,
    #[serde(default)]
    pub project: Option<String>,
    pub mark: String,
}

/// The marks that the links of a review's answer were given: what takes it back.
pub fn made(links: &[ReviewLink]) -> Vec<Made> {
    (links.iter())
        .filter_map(|l| {
            Some(Made {
                item: l.item.id.clone(),
                link_type: l.link_type.clone(),
                target: l.target.id.clone(),
                project: l.target.project.clone(),
                mark: l.mark.clone()?,
            })
        })
        .collect()
}

/// The marks made in one window, the last on top: each `R` as one, a group's too. Kept in
/// memory only; what the files hold decides when one is taken back.
#[derive(Debug, Clone, Default)]
pub struct MadeHere(Vec<Vec<Made>>);

impl MadeHere {
    /// Remember the marks of one `R`; one that marked nothing is none.
    pub fn push(&mut self, made: Vec<Made>) {
        if !made.is_empty() {
            self.0.push(made);
        }
    }

    pub fn last(&self) -> Option<&Vec<Made>> {
        self.0.last()
    }

    /// What `U` says when `made` was refused for good with `why`, and is forgotten: that the
    /// next `U` is about another mark, where there is one.
    pub fn given_up(&mut self, made: &[Made], why: &str) -> String {
        self.forget(made);
        match self.0.is_empty() {
            true => why.to_string(),
            false => format!("{why}; U again takes back the review before it"),
        }
    }

    /// Forget `made`, taken back or not to be taken back any more.
    pub fn forget(&mut self, made: &[Made]) {
        self.0.retain(|m| m != made);
    }
}

/// The arguments that take `made` back.
pub fn args(made: Vec<Made>) -> ReviewArgs {
    ReviewArgs {
        undo: true,
        marks: made,
        ..ReviewArgs::default()
    }
}

/// What a UI says once it took reviews back: of one link its name, of a group how many.
pub fn taken_back(links: &[ReviewLink]) -> String {
    match links {
        [l] => took_back(&named(l), &l.state, 1),
        all => took_back("", "", all.len()),
    }
}

/// The same of `n` links, of one by what it is called (`link`) and its `state` now.
pub fn took_back(link: &str, state: &str, n: usize) -> String {
    match n {
        1 => format!("took back {link}: it waits again ({state})"),
        n => format!("took back {n} reviews: the links wait again"),
    }
}

fn named(l: &ReviewLink) -> String {
    let (item, target) = (l.item.name(), l.target.full_name());
    format!("{item} {} → {target}", l.link_type)
}

/// A link whose review is asked back.
struct Asked {
    mark: Mark,
    state: LinkReview,
}

pub(super) fn run(ws: &mut Workspace, args: &ReviewArgs) -> Result<ReviewResult> {
    if args.list
        || args.all
        || args.stamp
        || args.limit.is_some()
        || args.group.is_some()
        || args.query.is_some()
        || args.expected.is_some()
        || args.expected_item.is_some()
        || !args.reviewed_version
    {
        bail!(
            InvalidInput,
            "`undo` takes back the reviews of the items named: only `to` and `link` go with it"
        );
    }
    let (asked, skipped) = match args.marks.is_empty() {
        true => of_items(ws, args)?,
        false => (of_marks(ws, args)?, Vec::new()),
    };
    // Of marks a window made, one that waits already goes with the others: whole or not at all.
    let taken = |a: &Asked| a.state == LinkReview::Current || !args.marks.is_empty();
    let back: Vec<Mark> = (asked.iter().filter(|a| taken(a)))
        .map(|a| a.mark)
        .collect();
    let (states, findings) = match back.is_empty() {
        true => (Vec::new(), Vec::new()),
        false => take_back(ws, &back)?,
    };
    let mut states = states.into_iter();
    let links = (asked.iter())
        .map(|a| {
            let was = taken(a).then(|| a.state.word().unwrap_or("reviewed").to_string());
            let state = match was {
                Some(_) => states.next().unwrap_or(a.state),
                None => a.state,
            };
            link(ws, &a.mark, state, was)
        })
        .collect();
    Ok(ReviewResult {
        links,
        groups: Vec::new(),
        count: None,
        suspect: 0,
        skipped,
        current: Vec::new(),
        current_count: None,
        reviewed: false,
        undone: true,
        to_these: None,
        findings,
        elsewhere: Vec::new(),
        note: None,
        stamp: None,
    })
}

fn link(ws: &Workspace, m: &Mark, state: LinkReview, was: Option<String>) -> ReviewLink {
    ReviewLink {
        item: ws.summary_ref(m.item),
        link_type: ws.item(m.item.item).links[m.link].link_type.clone(),
        target: ws.summary_ref(m.target),
        state: state.word().unwrap_or("reviewed").to_string(),
        was,
        reviewed_version: None,
        history: None,
        changed: Vec::new(),
        diff: None,
        group: None,
        first: None,
        against: None,
        mark: None,
        reviewed_in: None,
    }
}

/// The links of reviewed types of item `i`, in their order, each with its target.
fn links_of(ws: &Workspace, i: usize) -> Vec<Mark> {
    let w = ws.snapshot().world();
    let item = ItemRef::local(i);
    let mut out: Vec<Mark> = (w.edges(item).iter())
        .filter(|e| e.outgoing && ws.project().model.reviewed_type(&w.link(e).link_type))
        .map(|e| Mark {
            item,
            link: e.link,
            target: e.other,
        })
        .collect();
    out.sort_by_key(|m| m.link);
    out.dedup_by_key(|m| m.link);
    out
}

fn state(ws: &Workspace, m: &Mark) -> Option<LinkReview> {
    let w = ws.snapshot().world();
    let there = w.member(m.target.project)?;
    let link = &ws.item(m.item.item).links[m.link];
    let target = w.item(m.target);
    link_review(&ws.project().model, link, target, &there.project.model)
}

/// Why the link `m` takes no part in review, so that it would not wait afterwards either.
fn no_part(ws: &Workspace, m: &Mark) -> Option<&'static str> {
    let it = ws.item(m.item.item);
    if it.obsolete {
        return Some("its item is obsolete");
    }
    let w = ws.snapshot().world();
    not_reviewable(ws.project(), it, &it.links[m.link], w.item(m.target))
}

/// Refuse while the target's file holds a conflict, with a text that is nobody's.
fn no_conflict(ws: &Workspace, m: &Mark) -> Result<()> {
    let w = ws.snapshot().world();
    let Some(there) = w.member(m.target.project) else {
        return Ok(());
    };
    let file = &w.item(m.target).file;
    if let Some(line) = there.project.open_conflicts().get(file.as_str()) {
        let project = (w.ids[m.target.project].filter(|_| !m.target.is_local()))
            .map_or(String::new(), |p| format!(" of project '{p}'"));
        bail!(
            Conflict,
            "{file}:{line}{project} holds an unresolved merge conflict: resolve it, then take the \
             review back"
        );
    }
    Ok(())
}

/// The links of the items named, narrowed by `link` and `to`; those that take no part second.
fn of_items(ws: &Workspace, args: &ReviewArgs) -> Result<(Vec<Asked>, Vec<ReviewSkip>)> {
    if args.items.is_empty() {
        bail!(
            InvalidInput,
            "say whose reviews to take back: `tyr review ITEM --to TARGET --undo`"
        );
    }
    if let Some(path) = args.items.iter().find(|a| is_path(ws, a)) {
        bail!(
            InvalidInput,
            "`{path}` is a path: reviews are taken back by item, `tyr review ITEM --undo`"
        );
    }
    let (mut items, _) = super::items(ws, args)?;
    items.dedup();
    let reviewed = ws.project().model.reviewed_types();
    if reviewed.is_empty() {
        bail!(NotAllowed, "{OPT_IN}");
    }
    if let Some(t) = &args.link_type {
        super::reviewed_type(ws, t, &reviewed)?;
    }
    let to = match &args.to {
        Some(t) => Some(ws.resolve_any(t)?),
        None => None,
    };
    let (mut asked, mut skipped) = (Vec::new(), Vec::new());
    for i in items {
        for mark in links_of(ws, i) {
            let link = &ws.item(i).links[mark.link];
            let other = args
                .link_type
                .as_ref()
                .is_some_and(|t| *t != link.link_type)
                || to.is_some_and(|t| t != mark.target);
            if other {
                continue;
            }
            let unreadable = || {
                Some(crate::hint!(
                    "its mark is no fingerprint (`tyr review {} --to {}` writes one)",
                    command_word(&ws.summary(i).name()),
                    command_word(&ws.summary_ref(mark.target).full_name())
                ))
            };
            let state = state(ws, &mark);
            let reason = match no_part(ws, &mark) {
                Some(why) => Some(why.to_string()),
                None if state.is_none() => unreadable(),
                None => None,
            };
            match (reason, state) {
                (None, Some(state)) => {
                    no_conflict(ws, &mark)?;
                    asked.push(Asked { mark, state });
                }
                (reason, _) => skipped.push(ReviewSkip {
                    item: ws.summary(i),
                    link_type: link.link_type.clone(),
                    target: ws.summary_ref(mark.target),
                    reason: reason.unwrap_or_default(),
                    conflict: false,
                    first: None,
                }),
            }
        }
    }
    Ok((asked, skipped))
}

/// The links that hold the marks a window made, all of them: with one that is not as it was
/// made, none is taken back.
fn of_marks(ws: &Workspace, args: &ReviewArgs) -> Result<Vec<Asked>> {
    if !args.items.is_empty() || args.to.is_some() || args.link_type.is_some() {
        bail!(InvalidInput, "`marks` name their links themselves");
    }
    let several = match args.marks.len() {
        1 => "",
        _ => "; none of the group was taken back",
    };
    let refused = |why: String| err!(NotAllowed, "{why}{several}");
    let w = ws.snapshot().world();
    let mut out: Vec<Asked> = Vec::new();
    for made in &args.marks {
        let here = (ws.project().items.iter()).position(|it| it.id == made.item);
        let Some(i) = here else {
            return Err(refused("the item of the link is not there any more".into()));
        };
        // Else the other item of that id would be the one judged.
        if let Some(e) = ws.graph().shared_id(&ws.project().items, i) {
            return Err(e);
        }
        let name = ws.summary(i).name();
        let there: Vec<Mark> = (links_of(ws, i).into_iter())
            .filter(|m| {
                ws.item(i).links[m.link].link_type == made.link_type
                    && w.item(m.target).id == made.target
                    && w.ids[m.target.project].filter(|_| !m.target.is_local())
                        == made.project.as_deref()
            })
            .collect();
        let Some(first) = there.first() else {
            let written = ws.item(i).links.iter().any(|l| {
                l.link_type == made.link_type
                    && l.target == made.target
                    && l.project == made.project
            });
            let here = |p: &&str| {
                let mut all = w.ids.iter().zip(&w.members);
                all.any(|(id, m)| id.as_ref() == Some(p) && m.is_some())
            };
            let away = made.project.as_deref().filter(|p| !here(p));
            if let Some(p) = away.filter(|_| written) {
                bail!(
                    Unavailable,
                    "project '{p}', which {name} links to, is not available now: try again when it is"
                );
            }
            return Err(refused(format!(
                "{name} has no such link any more: nothing to take back"
            )));
        };
        let target = ws.summary_ref(first.target).full_name();
        let what = format!("{name} {} → {target}", made.link_type);
        // By its mark in the files, not by what was written then. Of two such links nobody can
        // say which one was marked here.
        let as_made =
            |m: &&Mark| ws.item(i).links[m.link].reviewed.as_deref() == Some(made.mark.as_str());
        let (Some(mark), true) = (there.iter().find(as_made).copied(), there.len() == 1) else {
            let waits = (there.iter()).all(|m| {
                matches!(
                    state(ws, m),
                    Some(LinkReview::Suspect | LinkReview::Unreviewed)
                )
            });
            let command = crate::hint!(
                "`tyr review {} --to {} --link {} --undo`",
                command_word(&name),
                command_word(&target),
                command_word(&made.link_type)
            );
            return Err(refused(match (waits, there.len()) {
                (true, _) => format!("{what} waits already: nothing to take back"),
                (false, 1) => format!(
                    "{what} has another mark than the one made here: {command} takes that back"
                ),
                (false, n) => format!(
                    "{what} is there {n} times, and which was marked here is not known: {command} \
                     takes all back"
                ),
            }));
        };
        if let Some(why) = no_part(ws, &mark) {
            return Err(refused(format!("{what} takes no part in review: {why}")));
        }
        no_conflict(ws, &mark)?;
        let state = state(ws, &mark).unwrap_or(LinkReview::Current);
        if !out.iter().any(|a| a.mark == mark) {
            out.push(Asked { mark, state });
        }
    }
    out.sort_by_key(|a| (a.mark.item.item, a.mark.link));
    Ok(out)
}

/// Whether a link to `target` with `mark` waits for review: only such a mark is written back. One
/// that holds for the target's text of now is taken out instead, as is what is no fingerprint.
fn waits_with(model: &crate::model::Model, target: &crate::scan::Item, mark: &str) -> bool {
    is_fingerprint(mark) && !crate::review::matches(model, mark, target)
}

/// Where each link of `back` stands in the files that `plan` is about to write: an error when one
/// would not wait for review there, whatever made it so.
fn waiting_after(ws: &Workspace, plan: &FilesPlan, back: &[Mark]) -> Result<Vec<LinkReview>> {
    let (w, model) = (ws.snapshot().world(), &ws.project().model);
    (back.iter())
        .map(|m| {
            let it = ws.item(m.item.item);
            let there = w.member(m.target.project).unwrap_or(w.own());
            let state = (plan.item(&it.path, &it.id))
                .and_then(|it| it.links.get(m.link))
                .and_then(|l| link_review(model, l, w.item(m.target), &there.project.model));
            match state {
                Some(state @ (LinkReview::Suspect | LinkReview::Unreviewed)) => Ok(state),
                _ => Err(err!(
                    Internal,
                    "internal error: a link of {} would not wait for review after its review was \
                     taken back; nothing was changed",
                    ws.summary(m.item.item).name()
                )),
            }
        })
        .collect()
}

/// Give each link of `back` the mark it had before, or none: where each stands afterwards, and
/// what the check says of their items that it did not before.
fn take_back(ws: &mut Workspace, back: &[Mark]) -> Result<(Vec<LinkReview>, Vec<String>)> {
    ws.require_write("take reviews back")?;
    for m in back {
        if let Some(e) = ws.graph().shared_id(&ws.project().items, m.item.item) {
            return Err(e);
        }
        // What was judged here is what the files hold.
        ws.check_expected(m.item.item, Some(&ws.item(m.item.item).hash()))?;
        let w = ws.snapshot().world();
        ws.check_expected_ref(m.target, &w.item(m.target).hash())?;
    }
    let before = marks_before(ws, back);
    let w = ws.snapshot().world();
    let mut by_item: Vec<(usize, Vec<Change>)> = Vec::new();
    for (m, mark) in back.iter().zip(before) {
        let target = w.item(m.target);
        let there = w.member(m.target.project).unwrap_or(w.own());
        let mark = mark.filter(|mark| waits_with(&there.project.model, target, mark));
        let change = match mark {
            Some(mark) => Change::Reviewed(vec![(m.link, mark)]),
            None => Change::Unreviewed(vec![m.link]),
        };
        match by_item.last_mut().filter(|(i, _)| *i == m.item.item) {
            Some((_, v)) => v.push(change),
            None => by_item.push((m.item.item, vec![change])),
        }
    }
    let ids: Vec<String> = (by_item.iter())
        .map(|(i, _)| ws.item(*i).id.clone())
        .collect();
    let changes = (by_item.into_iter())
        .map(|(i, changes)| {
            let it = ws.item(i);
            let id = it.id.clone();
            (it.path.clone(), ItemChanges { id, changes })
        })
        .collect();
    let plan = plan_files(&ws.project().model, changes);
    let states = match plan.refused.is_empty() {
        true => waiting_after(ws, &plan, back)?,
        false => Vec::new(),
    };
    let before = ws.findings_around(&ids, &[])?;
    let after = ws.together(|ws| {
        plan.write(&ws.project().model)?;
        crate::edit::written();
        ws.refresh_written()?;
        ws.findings_around(&ids, &[])
    })?;
    Ok((states, crate::api::new_findings(&before, after)))
}

#[cfg(test)]
mod tests;
