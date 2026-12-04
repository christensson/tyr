//! `tyr impact` and `tyr log`: what a change affects, and an item's history. Both need the
//! model's version control (see [`crate::vcs`]) and fail clearly without it.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::rc::Rc;

use serde::{Deserialize, Serialize};

use super::scope::Scope;
use super::{ItemSummary, Workspace};
use crate::model::{Direction, MODEL_NAMES, Model};
use crate::scan::{Item, scan_text};
use crate::vcs::{self, Commit, FileChange, FileStatus, Vcs};
use crate::{Result, bail};

#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
pub struct ImpactArgs {
    /// The version to compare with (default: the last commit).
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
pub(super) fn in_project(model: &Model, rel: &str) -> bool {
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

/// Where a version of a file is read from when its change carries no content handle.
#[derive(Debug, Clone, Copy)]
pub(super) enum At<'a> {
    Rev(&'a str),
    WorkingTree,
    /// Only through handles: no handle means no such version.
    Nowhere,
}

/// A version of a file: its text and the items with an id in it.
pub(super) struct Scanned {
    pub(super) text: String,
    pub(super) items: Vec<Item>,
}

/// Scanned versions by content handle and path. History reads each version twice in a row
/// (after a change, then before the next older one), so two generations are kept.
#[derive(Default)]
pub(super) struct ScanCache {
    current: HashMap<(String, String), Rc<Scanned>>,
    previous: HashMap<(String, String), Rc<Scanned>>,
}

impl ScanCache {
    /// Start a new generation; versions not used since the last one are dropped.
    fn next_generation(&mut self) {
        self.previous = std::mem::take(&mut self.current);
    }
}

fn scan_version(model: &Model, rel: &str, text: String) -> Scanned {
    // Most versions of most files hold no item: skip the scan.
    if !text.contains("tyr-item") {
        return Scanned {
            text,
            items: Vec::new(),
        };
    }
    let path = model.root.join(rel);
    let items = scan_text(model, &path, rel, &text)
        .map(|s| s.items)
        .unwrap_or_default()
        .into_iter()
        .filter(|it| !it.id.is_empty())
        .collect();
    Scanned { text, items }
}

/// The version of `rel` named by `handle`, else read `at`.
fn version(
    model: &Model,
    vcs: &dyn Vcs,
    cache: &mut ScanCache,
    handle: Option<&str>,
    at: At,
    rel: &str,
) -> Result<Option<Rc<Scanned>>> {
    if let Some(h) = handle {
        let key = (h.to_string(), rel.to_string());
        if let Some(s) = cache.current.get(&key) {
            return Ok(Some(s.clone()));
        }
        let s = match cache.previous.remove(&key) {
            Some(s) => s,
            None => match vcs.read_content(h)? {
                Some(text) => Rc::new(scan_version(model, rel, text)),
                None => return Ok(None),
            },
        };
        cache.current.insert(key, s.clone());
        return Ok(Some(s));
    }
    let text = match at {
        At::Rev(rev) => vcs.read_at(Some(rev), rel)?,
        At::WorkingTree => vcs.read_at(None, rel)?,
        At::Nowhere => None,
    };
    Ok(text.map(|t| Rc::new(scan_version(model, rel, t))))
}

/// The lines of `it` in `text`, from its opening tag to its closing tag.
pub(super) fn item_lines<'t>(text: &'t str, it: &Item) -> impl Iterator<Item = &'t str> {
    text.split_inclusive('\n')
        .skip(it.line.saturating_sub(1))
        .take(it.end_line.saturating_sub(it.line) + 1)
}

pub fn impact(ws: &Workspace, args: &ImpactArgs) -> Result<ImpactResult> {
    let project = ws.project();
    let model = &project.model;
    let scope = Scope::resolve(ws, &args.paths)?;
    let vcs = vcs::open(model, &model.root)?;
    let base = args.base.as_deref().unwrap_or(vcs.head());
    let head = args.head.as_deref();
    let changes: Vec<FileChange> = vcs
        .changed(base, head)?
        .into_iter()
        .filter(|c| in_project(model, &c.path))
        .collect();

    let head_at = head.map_or(At::WorkingTree, At::Rev);
    let changed = diff_items(
        ws,
        vcs.as_ref(),
        &mut ScanCache::default(),
        (At::Rev(base), head_at),
        &changes,
        &scope,
    )?;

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

/// The items of changed files, by id, each with the version of the file it is in.
pub(super) type ItemsById = BTreeMap<String, (Item, Rc<Scanned>)>;

/// The items of the files in `changes` before and after the change (read from the changes'
/// content handles, else from `at`).
pub(super) fn versions(
    model: &Model,
    vcs: &dyn Vcs,
    cache: &mut ScanCache,
    at: (At, At),
    changes: &[FileChange],
) -> Result<(ItemsById, ItemsById)> {
    let (base, head) = at;
    let mut now = ItemsById::new();
    let mut before = ItemsById::new();
    for c in changes {
        if c.status != FileStatus::Deleted
            && let Some(v) = version(model, vcs, cache, c.new.as_deref(), head, &c.path)?
        {
            for it in &v.items {
                now.entry(it.id.clone()).or_insert((it.clone(), v.clone()));
            }
        }
        if c.status != FileStatus::Added
            && let Some(v) = version(model, vcs, cache, c.old.as_deref(), base, &c.path)?
        {
            for it in &v.items {
                before
                    .entry(it.id.clone())
                    .or_insert((it.clone(), v.clone()));
            }
        }
    }
    Ok((before, now))
}

/// The items `changes` added, modified or removed between two versions (read from the
/// changes' content handles, else from `at`), in `scope`, by file and line. An item is
/// modified when its lines changed or it moved to another file. Items of the working tree
/// are summarised as the project has them now; others as they were in that version.
fn diff_items(
    ws: &Workspace,
    vcs: &dyn Vcs,
    cache: &mut ScanCache,
    at: (At, At),
    changes: &[FileChange],
    scope: &Scope,
) -> Result<Vec<ChangedItem>> {
    let project = ws.project();
    let working_tree = matches!(at.1, At::WorkingTree);
    let (before, now) = versions(&project.model, vcs, cache, at, changes)?;
    let graph = ws.graph();
    let summary = |it: &Item| match graph.by_id.get(&it.id) {
        Some(&i) if working_tree => ws.summary(i),
        _ => ItemSummary::new(project, it),
    };
    let mut changed = Vec::new();
    for (id, (it, v)) in &now {
        let change = match before.get(id) {
            None => Change::Added,
            Some((b, bv))
                if b.file != it.file || !item_lines(&bv.text, b).eq(item_lines(&v.text, it)) =>
            {
                Change::Modified
            }
            Some(_) => continue,
        };
        if scope.contains(&it.file) {
            changed.push(ChangedItem {
                change,
                item: summary(it),
            });
        }
    }
    for (id, (b, _)) in &before {
        // Gone from the changed files and, for the working tree, from the whole project.
        let still_there = now.contains_key(id) || (working_tree && graph.by_id.contains_key(id));
        if !still_there && scope.contains(&b.file) {
            changed.push(ChangedItem {
                change: Change::Removed,
                item: ItemSummary::new(project, b),
            });
        }
    }
    changed.sort_by(|a, b| (&a.item.file, a.item.line).cmp(&(&b.item.file, b.item.line)));
    Ok(changed)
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

#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
pub struct LogArgs {
    /// Item id, unique id prefix, or value of a unique field. Without it: the commits that
    /// changed items in the project, or in `paths`.
    #[serde(default)]
    pub item: Option<String>,
    /// Without `item`: only items in these files or directories (relative to the current
    /// directory; for MCP, to the project root; globs allowed).
    #[serde(default)]
    pub paths: Vec<String>,
    /// At most this many commits, newest first (default 20).
    #[serde(default)]
    pub limit: Option<usize>,
}

/// One item's history (`item` and `uncommitted` set), or the history of the items in the
/// project or some paths (each commit with the items it `changed`).
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct LogResult {
    /// The item, when one was asked for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<ItemSummary>,
    pub vcs: String,
    /// With an item: it has changes in the working tree that are not committed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uncommitted: Option<bool>,
    /// Without an item: the paths the log was limited to, project-relative; empty for the
    /// whole project.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scope: Vec<String>,
    /// Without an item: items changed in the working tree and not committed yet.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub working_tree: Vec<ChangedItem>,
    /// Newest first. Without an item: the commits that added, modified or removed items,
    /// without merges.
    pub commits: Vec<CommitLog>,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct CommitLog {
    #[serde(flatten)]
    pub commit: Commit,
    /// Without an item: the items the commit changed, as they were in it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changed: Vec<ChangedItem>,
}

pub fn log(ws: &Workspace, args: &LogArgs) -> Result<LogResult> {
    match &args.item {
        Some(_) if !args.paths.is_empty() => bail!(InvalidInput, "give an item or paths, not both"),
        Some(item) => item_log(ws, item, args.limit),
        None => project_log(ws, args),
    }
}

fn item_log(ws: &Workspace, item: &str, limit: Option<usize>) -> Result<LogResult> {
    let i = ws.resolve_own(item, "show the history of")?;
    let it = ws.item(i);
    let model = &ws.project().model;
    let vcs = vcs::open(model, &model.root)?;
    let Some(id) = it.raw_id.as_deref().filter(|_| !it.id.is_empty()) else {
        bail!(
            InvalidInput,
            "the item has no id; run `tyr check --fix` first"
        );
    };
    let limit = limit.unwrap_or(20);
    let commits = vcs.item_history(&it.file, id, limit)?;
    let uncommitted = vcs.changed(vcs.head(), None).map_or(true, |cs| {
        cs.iter().any(|c| {
            c.path == it.file
                && (c.status == FileStatus::Added
                    || c.hunks.iter().any(|h| h.touches(it.line, it.end_line)))
        })
    });
    Ok(LogResult {
        item: Some(ws.summary(i)),
        vcs: vcs.name().to_string(),
        uncommitted: Some(uncommitted),
        scope: Vec::new(),
        working_tree: Vec::new(),
        commits: commits
            .into_iter()
            .map(|commit| CommitLog {
                commit,
                changed: Vec::new(),
            })
            .collect(),
    })
}

/// What [`project_log_each`] reports, in order: `Start` once, then each commit found.
#[derive(Debug, Clone)]
pub enum LogEvent {
    Start {
        vcs: String,
        /// The paths the log is limited to, project-relative; empty for the whole project.
        scope: Vec<String>,
        /// Items changed in the working tree and not committed yet.
        working_tree: Vec<ChangedItem>,
    },
    Commit(CommitLog),
}

fn project_log(ws: &Workspace, args: &LogArgs) -> Result<LogResult> {
    let mut result = LogResult {
        item: None,
        vcs: String::new(),
        uncommitted: None,
        scope: Vec::new(),
        working_tree: Vec::new(),
        commits: Vec::new(),
    };
    project_log_each(ws, args, |e| {
        match e {
            LogEvent::Start {
                vcs,
                scope,
                working_tree,
            } => {
                result.vcs = vcs;
                result.scope = scope;
                result.working_tree = working_tree;
            }
            LogEvent::Commit(c) => result.commits.push(c),
        }
        Ok(true)
    })?;
    Ok(result)
}

/// The history of the items in the project, or in `args.paths`, reported to `on` as it is
/// found: frontends can show each commit while older history is still being read. `on`
/// returns false to stop early (and no more history is read). `args.item` is ignored.
pub fn project_log_each(
    ws: &Workspace,
    args: &LogArgs,
    mut on: impl FnMut(LogEvent) -> Result<bool>,
) -> Result<()> {
    let model = &ws.project().model;
    let scope = Scope::resolve(ws, &args.paths)?;
    let vcs = vcs::open(model, &model.root)?;
    let limit = args.limit.unwrap_or(20).max(1);
    // Every changed file of the project, not only those in scope, so that an item moved
    // into the scope from elsewhere shows as modified, as in `impact`.
    let relevant = |c: &FileChange| in_project(model, &c.path);
    let mut cache = ScanCache::default();

    // Without a first commit there is nothing to compare the working tree with.
    let working_tree = match vcs.changed(vcs.head(), None) {
        Ok(changes) => {
            let changes: Vec<FileChange> = changes.into_iter().filter(|c| relevant(c)).collect();
            let at = (At::Rev(vcs.head()), At::WorkingTree);
            diff_items(ws, vcs.as_ref(), &mut cache, at, &changes, &scope)?
        }
        Err(e) if e.kind == crate::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e),
    };
    if !on(LogEvent::Start {
        vcs: vcs.name().to_string(),
        scope: scope.labels().to_vec(),
        working_tree,
    })? {
        return Ok(());
    }

    let paths = scope.literal_paths().unwrap_or_default();
    let mut found = 0;
    for cc in vcs.history(&paths)? {
        let cc = cc?;
        let files: Vec<FileChange> = cc.files.into_iter().filter(|c| relevant(c)).collect();
        if !files.iter().any(|c| scope.contains(&c.path)) {
            continue;
        }
        cache.next_generation();
        // Both versions come from the changes' content handles.
        let at = (At::Nowhere, At::Nowhere);
        let changed = diff_items(ws, vcs.as_ref(), &mut cache, at, &files, &scope)?;
        if changed.is_empty() {
            continue;
        }
        let more = on(LogEvent::Commit(CommitLog {
            commit: cc.commit,
            changed,
        }))?;
        found += 1;
        if !more || found == limit {
            break;
        }
    }
    Ok(())
}
