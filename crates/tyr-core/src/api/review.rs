//! `tyr review`: confirm links after their targets changed (ADR 0006).
//!
//! Only link types with `review: true` in the model take part. A link of such a type
//! records the fingerprint of its target as reviewed; it is *suspect* when the target has
//! changed since, and *unreviewed* without a fingerprint. Reviewing writes the target's
//! current fingerprint; listing writes nothing.

use serde::{Deserialize, Serialize};

use std::collections::HashMap;

use super::history::reviewed_version;
use super::scope::Scope;
use super::{ItemSummary, Workspace};
use crate::graph::ItemRef;
use crate::review::{LinkReview, fingerprint_in, link_review};
use crate::vcs::Commit;
use crate::{Result, bail};

#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
pub struct ReviewArgs {
    /// Items (id, unique id prefix, or unique field value) and paths (files, directories,
    /// globs) whose links to review. Required unless `list`; `.` stands for the project.
    #[serde(default)]
    pub items: Vec<String>,
    /// Only links of this type, which must be a reviewed one.
    #[serde(default, rename = "link")]
    pub link_type: Option<String>,
    /// Only links to this item.
    #[serde(default)]
    pub to: Option<String>,
    /// List the links that need review instead of marking them reviewed; without `items`,
    /// of the whole project.
    #[serde(default)]
    pub list: bool,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct ReviewLink {
    /// The item the link is written in.
    pub item: ItemSummary,
    #[serde(rename = "type")]
    pub link_type: String,
    /// The link's target (with its project, for one of another project).
    pub target: ItemSummary,
    /// Where the link stands after this run: `suspect` or `unreviewed` when listed,
    /// `reviewed` once marked.
    pub state: String,
    /// Once marked: where the link stood before, `suspect` or `unreviewed`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub was: Option<String>,
    /// When listed, for a suspect link with version control: the commit after which the
    /// target was as the link records it, the version it was reviewed against. What
    /// changed since is `tyr diff TARGET --base` that commit (for a target of another
    /// project, a commit of that project's history). Absent when it is not in the history
    /// (reviewed before it was committed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewed_version: Option<Commit>,
}

/// A link of a reviewed type left out because it is not to be reviewed: it is to be
/// retargeted or removed.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct ReviewSkip {
    /// The item the link is written in.
    pub item: ItemSummary,
    #[serde(rename = "type")]
    pub link_type: String,
    pub target: ItemSummary,
    /// Why: `its target is obsolete` or `the model does not allow it`.
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct ReviewResult {
    /// The links that needed review: marked reviewed now, unless `list`.
    pub links: Vec<ReviewLink>,
    /// Links that would need review but are not reviewed: their target is obsolete or the
    /// model does not allow them (`check` reports them); left unchanged.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub skipped: Vec<ReviewSkip>,
    /// Whether the links were marked reviewed (false with `list`).
    pub reviewed: bool,
    /// Once marked: what the write changed in the check about the items reviewed, one line
    /// each as `check` prints it without the place.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<String>,
}

/// The hint for a model without a reviewed link type.
pub const OPT_IN: &str =
    "no link type is reviewed: add `review: true` to a link type in tyr-model.yaml";

/// A link that needs review: the item it is written in, its index there, its target, its
/// state.
struct Pending {
    item: usize,
    link: usize,
    target: ItemRef,
    state: LinkReview,
}

pub fn run(ws: &mut Workspace, args: &ReviewArgs) -> Result<ReviewResult> {
    let reviewed = ws.project().model.reviewed_types();
    if reviewed.is_empty() {
        bail!(NotAllowed, "{OPT_IN}");
    }
    if let Some(t) = &args.link_type
        && !reviewed.contains(&t.as_str())
    {
        let known = if ws.project().model.has_link(t) {
            format!("'{t}' links are not reviewed")
        } else {
            format!("no link type '{t}'")
        };
        bail!(
            InvalidInput,
            "{known}; the reviewed link types are {}",
            reviewed.join(", ")
        );
    }
    if !args.list {
        if args.items.is_empty() {
            bail!(
                InvalidInput,
                "name the items whose links to mark reviewed (ITEM|PATH, `.` for the whole project)"
            );
        }
        ws.require_write("mark links reviewed")?;
    }
    let items = items(ws, &args.items)?;
    let to = match &args.to {
        Some(t) => Some(ws.resolve_any(t)?),
        None => None,
    };
    let (pending, skipped) = pending(ws, &items, args.link_type.as_deref(), to);
    let skipped: Vec<ReviewSkip> = skipped
        .into_iter()
        .map(|(i, l, target, reason)| ReviewSkip {
            item: ws.summary(i),
            link_type: ws.item(i).links[l].link_type.clone(),
            target: ws.summary_ref(target),
            reason: reason.to_string(),
        })
        .collect();
    // The reviewed versions, looked up once per target and fingerprint, only when listed.
    let mut found: HashMap<(ItemRef, String), Option<Commit>> = HashMap::new();
    let mut links = Vec::with_capacity(pending.len());
    for p in &pending {
        let link = &ws.item(p.item).links[p.link];
        let reviewed_version = match &link.reviewed {
            Some(recorded) if args.list && p.state == LinkReview::Suspect => {
                let key = (p.target, recorded.clone());
                match found.get(&key) {
                    Some(v) => v.clone(),
                    None => {
                        let v = reviewed_version(ws, p.target, recorded)?;
                        found.insert(key, v.clone());
                        v
                    }
                }
            }
            _ => None,
        };
        links.push(ReviewLink {
            item: ws.summary(p.item),
            link_type: link.link_type.clone(),
            target: ws.summary_ref(p.target),
            state: p.state.word().unwrap_or_default().to_string(),
            was: None,
            reviewed_version,
        });
    }
    if args.list || pending.is_empty() {
        return Ok(ReviewResult {
            links,
            skipped,
            reviewed: false,
            findings: Vec::new(),
        });
    }
    // One edit per item, with the fingerprints of all its links.
    let world = ws.snapshot().world();
    let mut by_item: Vec<(usize, Vec<(usize, String)>)> = Vec::new();
    for p in &pending {
        let value = (p.link, fingerprint_in(&world, p.target));
        match by_item.iter_mut().find(|(i, _)| *i == p.item) {
            Some((_, v)) => v.push(value),
            None => by_item.push((p.item, vec![value])),
        }
    }
    let ids: Vec<String> = by_item
        .iter()
        .map(|(i, _)| ws.item(*i).id.clone())
        .collect();
    let before = ws.findings_around(&ids, &[])?;
    for (i, values) in &by_item {
        let it = ws.item(*i);
        crate::edit::set_links_reviewed(&ws.project().model, &it.path, &it.id, values)?;
    }
    ws.refresh()?;
    let findings = super::new_findings(&before, ws.findings_around(&ids, &[])?);
    let links = links
        .into_iter()
        .map(|l| ReviewLink {
            was: Some(l.state),
            state: "reviewed".into(),
            ..l
        })
        .collect();
    Ok(ReviewResult {
        links,
        skipped,
        reviewed: true,
        findings,
    })
}

/// The local items the arguments name, each once, in project order; every item without
/// arguments. An item of another project is refused: it is reviewed in its own project.
fn items(ws: &Workspace, args: &[String]) -> Result<Vec<usize>> {
    let n = ws.project().items.len();
    if args.is_empty() {
        return Ok((0..n).collect());
    }
    let mut keep = vec![false; n];
    for a in args {
        let is_path = a.contains(['*', '?', '[', '{']) || ws.locate(a).exists();
        if is_path {
            let scope = Scope::resolve(ws, std::slice::from_ref(a))?;
            for (i, it) in ws.project().items.iter().enumerate() {
                keep[i] |= scope.contains(&it.file);
            }
        } else {
            keep[ws.resolve_own(a, "review the links of")?] = true;
        }
    }
    Ok((0..n).filter(|&i| keep[i]).collect())
}

/// A link left out of review: item, link index, target, why.
type Skipped = (usize, usize, ItemRef, &'static str);

/// The links of `items` that need review, in item and then link order. Links from
/// obsolete items, dangling links and links of types that are not reviewed are left out,
/// as `check` leaves them out; links that would need review but are not reviewable
/// (`review::not_reviewable`) come second, with the reason.
fn pending(
    ws: &Workspace,
    items: &[usize],
    link_type: Option<&str>,
    to: Option<ItemRef>,
) -> (Vec<Pending>, Vec<Skipped>) {
    let snap = ws.snapshot();
    let w = snap.world();
    let model = &ws.project().model;
    let mut out = Vec::new();
    let mut skipped = Vec::new();
    for &i in items {
        let it = ws.item(i);
        if it.obsolete {
            continue;
        }
        let mut edges: Vec<_> = w
            .edges(ItemRef::local(i))
            .into_iter()
            .filter(|e| e.outgoing)
            .collect();
        edges.sort_by_key(|e| e.link);
        edges.dedup_by_key(|e| e.link);
        for e in edges {
            let link = &it.links[e.link];
            if link_type.is_some_and(|t| t != link.link_type) || to.is_some_and(|t| t != e.other) {
                continue;
            }
            let Some(m) = w.member(e.other.project) else {
                continue;
            };
            let state = link_review(model, link, w.item(e.other), &m.project.model);
            if let Some(LinkReview::Suspect | LinkReview::Unreviewed) = state
                && let Some(reason) =
                    crate::review::not_reviewable(ws.project(), it, link, w.item(e.other))
            {
                skipped.push((i, e.link, e.other, reason));
            } else if let Some(state @ (LinkReview::Suspect | LinkReview::Unreviewed)) = state {
                out.push(Pending {
                    item: i,
                    link: e.link,
                    target: e.other,
                    state,
                });
            }
        }
    }
    (out, skipped)
}
