//! `tyr review`: confirm links after their targets changed (ADR 0006).
//!
//! Only link types with `review: true` in the model take part. A link of such a type
//! records the fingerprint of its target as reviewed; it is *suspect* when the target has
//! changed since, and *unreviewed* without a fingerprint. Reviewing writes the target's
//! current fingerprint; listing writes nothing.

use serde::{Deserialize, Serialize};

use std::collections::HashMap;

use super::history::{ReviewedCache, reviewed_version};
use super::scope::Scope;
use super::{ItemSummary, Workspace};
use crate::graph::ItemRef;
use crate::review::{LinkReview, fingerprint_in, link_review};
use crate::vcs::Commit;
use crate::{Result, bail};

#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
pub struct ReviewArgs {
    /// Items and paths whose links to mark reviewed (`.`: all). Without: list them.
    #[serde(default)]
    pub items: Vec<String>,
    /// Only links of this reviewed type.
    #[serde(default, rename = "link")]
    pub link_type: Option<String>,
    /// Only links to this item.
    #[serde(default)]
    pub to: Option<String>,
    /// List the links to review instead of marking them.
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

/// Why a listed link's target is shown as it is now, and not as a change since its
/// review: the project shown, which holds the target, has no version control.
pub const NO_VCS: &str = "no version control: what changed cannot be shown";
/// Why a listed link's target is shown as it is now: the version reviewed is not in the
/// target's history.
pub const NOT_IN_HISTORY: &str = "the reviewed version is not among the target's commits \
     (reviewed before it was committed, or in older history)";
/// Why a listed link's target is shown as it is now: the link was never reviewed.
pub const NEVER: &str = "unreviewed: the link records no version of its target";

/// Why the target of a listed link in `state` (`suspect`, `unreviewed`) is shown as it is
/// now: `None` when the version reviewed was found (`reviewed`) and what changed since can
/// be shown. `home_target`: the target is in the project shown, which has version control
/// when `has_vcs`. Every front end says the same.
pub fn no_diff_reason(
    state: &str,
    reviewed: bool,
    home_target: bool,
    has_vcs: bool,
) -> Option<&'static str> {
    if reviewed {
        return None;
    }
    Some(if state == "unreviewed" {
        NEVER
    } else if !has_vcs && home_target {
        NO_VCS
    } else {
        NOT_IN_HISTORY
    })
}

impl ReviewLink {
    /// Why its target is shown as it is now (`no_diff_reason`).
    pub fn no_diff_reason(&self, has_vcs: bool) -> Option<&'static str> {
        no_diff_reason(
            &self.state,
            self.reviewed_version.is_some(),
            self.target.project.is_none(),
            has_vcs,
        )
    }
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
    // Without items nothing is marked: the links are listed, as `tyr review` does.
    let list = args.list || args.items.is_empty();
    if !list {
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
    // Each commit and each version of a target's file is read once, for all the targets
    // of a project.
    let mut caches: HashMap<_, ReviewedCache> = HashMap::new();
    let mut links = Vec::with_capacity(pending.len());
    for p in &pending {
        let link = &ws.item(p.item).links[p.link];
        let reviewed_version = match &link.reviewed {
            Some(recorded) if list && p.state == LinkReview::Suspect => {
                let key = (p.target, recorded.clone());
                match found.get(&key) {
                    Some(v) => v.clone(),
                    None => {
                        let cache = caches.entry(p.target.project).or_default();
                        let v = reviewed_version(ws, p.target, recorded, cache)?;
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
    if list || pending.is_empty() {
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
    ws.refresh_written()?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Access;
    use std::path::Path;
    use std::process::Command;

    /// Run git in `dir` without the user's configuration.
    fn git(dir: &Path, args: &[&str]) {
        let ok = Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .current_dir(dir)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", dir.join(".no-global-gitconfig"))
            .output()
            .is_ok_and(|o| o.status.success());
        assert!(ok, "git {args:?}");
    }

    const MODEL: &str = "vcs: git\nitems:\n  - name: req\n    fields:\n      - {name: key, type: string, unique: true}\nlinks:\n  - name: refines\n    from: req\n    to: req\n    review: true\n";

    fn id(n: usize) -> String {
        format!("{n:08x}-1111-4111-8111-111111111111")
    }

    /// Item `n` with `text` and links to `targets`.
    fn item(n: usize, text: &str, targets: &[usize]) -> String {
        let links: String = targets
            .iter()
            .map(|t| format!("<tyr-link type=\"refines\" target=\"{}\"/>\n", id(*t)))
            .collect();
        format!(
            "<tyr-item id=\"{}\" type=\"req\" key=\"R-{n}\">\n\n{text}\n\n{links}</tyr-item>\n\n",
            id(n)
        )
    }

    /// The listed links' targets and the summaries of their reviewed versions.
    fn listed(dir: &Path) -> Vec<(String, String)> {
        let mut ws = Workspace::open(dir, Access::ReadOnly).unwrap();
        let args = ReviewArgs {
            list: true,
            ..Default::default()
        };
        let r = run(&mut ws, &args).unwrap();
        r.links
            .iter()
            .map(|l| {
                assert_eq!(l.state, "suspect", "{l:?}");
                let v = l.reviewed_version.as_ref().map(|c| c.summary.clone());
                (l.target.key.clone().unwrap(), v.unwrap_or_default())
            })
            .collect()
    }

    /// <tyr-item id="b62bd059-6eeb-418d-9bb5-ac87d5a53f4b" type="unittest">
    /// Listing suspect links reads, at each commit of a target's history, only the target's
    /// file, each version once for all the targets in it, even when the commit changed
    /// twenty files; a target whose file was renamed is followed to its old name.
    /// <tyr-link type="verifies" target="2a01040d-e22d-40b0-8840-cda5175e8f33"></tyr-link>
    /// </tyr-item>
    #[test]
    fn listing_reads_each_commit_once() {
        if Command::new("git").arg("--version").output().is_err() {
            eprintln!("git is not installed: skipped");
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        // Targets 1–3 in a.md, 4–5 in b.md, their sources in s.md; 18 other files.
        let write = |word: &str| {
            let file = |items: &[usize]| -> String {
                items
                    .iter()
                    .map(|&n| item(n, &format!("Req {n} {word}."), &[]))
                    .collect()
            };
            std::fs::write(dir.join("a.md"), file(&[1, 2, 3])).unwrap();
            std::fs::write(dir.join("b.md"), file(&[4, 5])).unwrap();
            for n in 0..18 {
                std::fs::write(dir.join(format!("f{n}.md")), file(&[100 + n])).unwrap();
            }
        };
        std::fs::write(dir.join("tyr-model.yaml"), MODEL).unwrap();
        write("first");
        let sources: String = (1..=5).map(|t| item(10 + t, "Source.", &[t])).collect();
        std::fs::write(dir.join("s.md"), sources).unwrap();
        git(dir, &["init", "-q"]);
        git(dir, &["add", "-A"]);
        git(dir, &["commit", "-qm", "First"]);
        let mut ws = Workspace::open(dir, Access::ReadWrite).unwrap();
        let all = ReviewArgs {
            items: vec![".".into()],
            ..Default::default()
        };
        assert_eq!(run(&mut ws, &all).unwrap().links.len(), 5);
        git(dir, &["commit", "-qam", "Reviewed"]);
        // One commit changes the 20 item files, the 5 targets among them.
        write("second");
        git(dir, &["commit", "-qam", "Second"]);

        let want: Vec<(String, String)> = (1..=5)
            .map(|t| (format!("R-{t}"), "First".to_string()))
            .collect();
        let _ = crate::api::history::take_parsed();
        assert_eq!(listed(dir), want);
        // Each target file after Second and after First, once: nothing else.
        let mut parsed = crate::api::history::take_parsed();
        parsed.sort();
        assert_eq!(parsed, ["a.md", "a.md", "b.md", "b.md"]);

        // Renamed: the targets in it are followed to the old name, looked for once among
        // the other files of the commit that does not have the new one; every version is
        // still read once.
        git(dir, &["mv", "b.md", "z.md"]);
        git(dir, &["commit", "-qm", "Rename"]);
        assert_eq!(listed(dir), want);
        let mut parsed = crate::api::history::take_parsed();
        assert_eq!(parsed.iter().filter(|p| *p == "b.md").count(), 2);
        let n = parsed.len();
        parsed.sort();
        parsed.dedup();
        assert!(
            parsed.len() == n - 2 && !parsed.contains(&"s.md".to_string()),
            "{parsed:?}"
        );
    }
}
