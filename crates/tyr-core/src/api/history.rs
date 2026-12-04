//! `tyr impact` and `tyr log`: what a change affects, and an item's history. Both need the
//! model's version control (see [`crate::vcs`]) and fail clearly without it.

use std::collections::{BTreeMap, HashSet, VecDeque};

use serde::{Deserialize, Serialize};

use super::scope::Scope;
use super::{ItemSummary, Workspace};
use crate::model::{Direction, MODEL_NAMES, Model};
use crate::scan::{Item, scan_text};
use crate::vcs::{self, Commit, FileChange, FileStatus, Vcs};
use crate::{Result, bail};

#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
pub struct ImpactArgs {
    /// The version to compare with (default HEAD, the last commit).
    #[serde(default)]
    pub base: Option<String>,
    /// The changed version (default: the working tree, including files not committed yet).
    #[serde(default)]
    pub head: Option<String>,
    /// Only changes in these files or directories (relative to the current directory; for
    /// MCP, to the project root). Affected items elsewhere are still listed.
    #[serde(default)]
    pub paths: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Change {
    /// New in the head version.
    Added,
    /// Its lines changed, or it moved to another file.
    Modified,
    /// Only in the base version; `item` shows where it was.
    Removed,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct ChangedItem {
    pub change: Change,
    pub item: ItemSummary,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct AffectedItem {
    pub item: ItemSummary,
    /// Links from the nearest changed item (1: linked to it directly).
    pub distance: usize,
    /// The link type of the last step.
    pub link: String,
    /// The item it was reached from: its key, else its short id.
    pub via: String,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct ImpactResult {
    pub vcs: String,
    pub base: String,
    /// The head revision, or "working tree".
    pub head: String,
    /// The paths the changes were limited to, project-relative; empty for the whole project.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub scope: Vec<String>,
    pub changed: Vec<ChangedItem>,
    /// Items downstream of the changed ones (and items linking to removed ones), nearest
    /// first, without the changed items themselves.
    pub affected: Vec<AffectedItem>,
}

/// A file of the project, not of a nested project or a hidden directory.
fn in_project(model: &Model, rel: &str) -> bool {
    let mut dir = model.root.clone();
    let parts: Vec<&str> = rel.split('/').collect();
    for p in &parts[..parts.len().saturating_sub(1)] {
        if p.starts_with('.') {
            return false;
        }
        dir.push(p);
        if MODEL_NAMES.iter().any(|n| dir.join(n).is_file()) {
            return false;
        }
    }
    model.file_type_for(&model.root.join(rel)).is_some()
}

/// The items of `rel` at `rev` (`None`: the working tree).
fn items_at(model: &Model, vcs: &dyn Vcs, rev: Option<&str>, rel: &str) -> Result<Vec<Item>> {
    let Some(text) = vcs.read_at(rev, rel)? else {
        return Ok(Vec::new());
    };
    let path = model.root.join(rel);
    Ok(scan_text(model, &path, rel, &text)
        .map(|s| s.items)
        .unwrap_or_default()
        .into_iter()
        .filter(|it| !it.id.is_empty())
        .collect())
}

pub fn impact(ws: &Workspace, args: &ImpactArgs) -> Result<ImpactResult> {
    let project = ws.project();
    let model = &project.model;
    let scope = Scope::resolve(ws, &args.paths)?;
    let vcs = vcs::open(model, &model.root)?;
    let base = args.base.as_deref().unwrap_or("HEAD");
    let head = args.head.as_deref();
    let changes: Vec<FileChange> = vcs
        .changed(base, head)?
        .into_iter()
        .filter(|c| in_project(model, &c.path))
        .collect();

    // Items of the changed files in both versions, by id.
    let mut now: BTreeMap<String, (Item, bool)> = BTreeMap::new();
    let mut before: BTreeMap<String, Item> = BTreeMap::new();
    for c in &changes {
        if c.status != FileStatus::Deleted {
            for it in items_at(model, vcs.as_ref(), head, &c.path)? {
                let touched = c.status == FileStatus::Added
                    || c.hunks.iter().any(|h| h.touches(it.line, it.end_line));
                now.entry(it.id.clone()).or_insert((it, touched));
            }
        }
        if c.status != FileStatus::Added {
            for it in items_at(model, vcs.as_ref(), Some(base), &c.path)? {
                before.entry(it.id.clone()).or_insert(it);
            }
        }
    }

    let graph = ws.graph();
    let summary = |it: &Item| match graph.by_id.get(&it.id) {
        Some(&i) if head.is_none() => ws.summary(i),
        _ => ItemSummary::new(project, it),
    };
    let mut changed = Vec::new();
    for (id, (it, touched)) in &now {
        let change = match before.get(id) {
            None => Change::Added,
            Some(b) if b.file != it.file || *touched => Change::Modified,
            Some(_) => continue,
        };
        if scope.contains(&it.file) {
            changed.push(ChangedItem {
                change,
                item: summary(it),
            });
        }
    }
    for (id, b) in &before {
        // Gone from the changed files and, for the working tree, from the whole project.
        let still_there = now.contains_key(id) || (head.is_none() && graph.by_id.contains_key(id));
        if !still_there && scope.contains(&b.file) {
            changed.push(ChangedItem {
                change: Change::Removed,
                item: ItemSummary::new(project, b),
            });
        }
    }
    changed.sort_by(|a, b| (&a.item.file, a.item.line).cmp(&(&b.item.file, b.item.line)));

    let affected = affected(ws, &changed);
    Ok(ImpactResult {
        vcs: vcs.name().to_string(),
        base: base.to_string(),
        head: head.unwrap_or("working tree").to_string(),
        scope: scope.labels().to_vec(),
        changed,
        affected,
    })
}

/// Breadth-first downstream of the changed items in the current project.
fn affected(ws: &Workspace, changed: &[ChangedItem]) -> Vec<AffectedItem> {
    let project = ws.project();
    let items = &project.items;
    let graph = ws.graph();
    let reference = |i: usize| {
        ws.summary(i)
            .key
            .unwrap_or_else(|| items[i].short_id().into())
    };
    let changed_ids: HashSet<&str> = changed.iter().map(|c| c.item.id.as_str()).collect();
    let mut seen: HashSet<usize> = HashSet::new();
    let mut queue: VecDeque<usize> = VecDeque::new();
    let mut out = Vec::new();
    for c in changed {
        match graph.by_id.get(&c.item.id) {
            Some(&i) if c.change != Change::Removed => {
                if seen.insert(i) {
                    queue.push_back(i);
                }
            }
            _ => {
                // A removed item: whatever still links to it is affected.
                let via = c
                    .item
                    .key
                    .clone()
                    .unwrap_or_else(|| c.item.short_id.clone());
                for (i, it) in items.iter().enumerate() {
                    if let Some(l) = it.links.iter().find(|l| l.target == c.item.id)
                        && !changed_ids.contains(it.id.as_str())
                        && seen.insert(i)
                    {
                        out.push(AffectedItem {
                            item: ws.summary(i),
                            distance: 1,
                            link: l.link_type.clone(),
                            via: via.clone(),
                        });
                        queue.push_back(i);
                    }
                }
            }
        }
    }
    let mut distance: BTreeMap<usize, usize> = out
        .iter()
        .filter_map(|a| graph.by_id.get(&a.item.id).map(|&i| (i, 1)))
        .collect();
    while let Some(i) = queue.pop_front() {
        let d = distance.get(&i).copied().unwrap_or(0);
        let mut edges = graph.neighbours(project, i, Direction::Down);
        edges.sort_by_key(|e| (items[e.other].file.clone(), items[e.other].line));
        for e in edges {
            let j = e.other;
            // Retired items need no review.
            if items[j].obsolete || changed_ids.contains(items[j].id.as_str()) || !seen.insert(j) {
                continue;
            }
            distance.insert(j, d + 1);
            out.push(AffectedItem {
                item: ws.summary(j),
                distance: d + 1,
                link: graph.link_type(items, i, &e).to_string(),
                via: reference(i),
            });
            queue.push_back(j);
        }
    }
    out.sort_by(|a, b| {
        (a.distance, &a.item.file, a.item.line).cmp(&(b.distance, &b.item.file, b.item.line))
    });
    out
}

// log

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct LogArgs {
    /// Item id, unique id prefix, or value of a unique field.
    pub item: String,
    /// At most this many commits, newest first (default 20).
    #[serde(default)]
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct LogResult {
    pub item: ItemSummary,
    pub vcs: String,
    /// The item has changes in the working tree that are not committed.
    pub uncommitted: bool,
    pub commits: Vec<Commit>,
}

pub fn log(ws: &Workspace, args: &LogArgs) -> Result<LogResult> {
    let i = ws.resolve(&args.item)?;
    let it = ws.item(i);
    let model = &ws.project().model;
    let vcs = vcs::open(model, &model.root)?;
    let Some(id) = it.raw_id.as_deref().filter(|_| !it.id.is_empty()) else {
        bail!(
            InvalidInput,
            "the item has no id; run `tyr check --fix` first"
        );
    };
    let limit = args.limit.unwrap_or(20);
    let commits = vcs.item_history(&it.file, id, limit)?;
    let uncommitted = vcs.changed("HEAD", None).map_or(true, |cs| {
        cs.iter().any(|c| {
            c.path == it.file
                && (c.status == FileStatus::Added
                    || c.hunks.iter().any(|h| h.touches(it.line, it.end_line)))
        })
    });
    Ok(LogResult {
        item: ws.summary(i),
        vcs: vcs.name().to_string(),
        uncommitted,
        commits,
    })
}
