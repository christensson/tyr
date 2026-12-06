//! `tyr impact` and `tyr log`: what a change affects, and an item's history. Both need the
//! model's version control (see [`crate::vcs`]) and fail clearly without it.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::rc::Rc;

use serde::{Deserialize, Serialize};

use super::diff::{ItemDiff, Part, Selection, check_fields, item_diffs};
use super::scope::Scope;
use super::{ItemSummary, Workspace};
use crate::diff::Options;
use crate::model::{Direction, MODEL_NAMES, Model};
use crate::scan::{Item, scan_text};
use crate::vcs::{self, Commit, FileChange, FileStatus, Vcs};
use crate::{Result, bail};

#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
pub struct ImpactArgs {
    /// The version to compare with (default: the last commit).
    #[serde(default)]
    pub base: Option<String>,
    /// The changed version (default: the working tree, uncommitted changes included).
    #[serde(default)]
    pub head: Option<String>,
    /// Only changes in these files or directories (relative to the current directory; for
    /// MCP, to the project root). Affected items elsewhere are still listed. With paths,
    /// changes in external projects are left out.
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
    /// The item; `item.project` names an external project's.
    pub item: ItemSummary,
    /// False when only fields marked `suspect: false`, or the way the item is written,
    /// changed: what a reviewer saw is the same, so nothing downstream counts as affected.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub affects: bool,
}

fn yes() -> bool {
    true
}

fn is_yes(b: &bool) -> bool {
    *b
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
    /// Changed items of this project, then of its external projects (each compared in its
    /// own repository, with the same revisions).
    pub changed: Vec<ChangedItem>,
    /// Items of this project downstream of the changed ones (and items linking to removed
    /// ones), nearest first, without the changed items themselves.
    pub affected: Vec<AffectedItem>,
    /// External projects whose changes could not be read, and why.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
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

/// What changed in the model file among `changes` (not filtered to item files), one line
/// each (see [`crate::model::model_changes`]); empty when it did not change.
pub(super) fn model_diff(
    model: &Model,
    vcs: &dyn Vcs,
    at: (At, At),
    changes: &[FileChange],
) -> Result<Vec<String>> {
    let rel = model.rel_path(&model.model_path);
    let Some(c) = changes.iter().find(|c| c.path == rel) else {
        return Ok(Vec::new());
    };
    let read = |handle: Option<&str>, at: At| -> Result<Option<String>> {
        if let Some(h) = handle {
            return vcs.read_content(h);
        }
        match at {
            At::Rev(rev) => vcs.read_at(Some(rev), &rel),
            At::WorkingTree => vcs.read_at(None, &rel),
            At::Nowhere => Ok(None),
        }
    };
    let old = match c.status {
        FileStatus::Added => None,
        _ => read(c.old.as_deref(), at.0)?,
    };
    let new = match c.status {
        FileStatus::Deleted => None,
        _ => read(c.new.as_deref(), at.1)?,
    };
    Ok(crate::model::model_changes(old.as_deref(), new.as_deref()))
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

    let mut changed = changed;
    let mut notes = Vec::new();
    if scope.is_all() {
        let w = ws.snapshot().world();
        for k in 1..w.members.len() {
            let pid = w.ids[k].unwrap_or_default();
            let Some(m) = w.member(k) else {
                notes.push(format!(
                    "project '{pid}': its changes are not counted: it is not available ({})",
                    w.problems[k].unwrap_or("not loaded")
                ));
                continue;
            };
            match external_changes(ws, k, m.project, args.base.as_deref(), head) {
                Ok(c) => changed.extend(c),
                Err(e) => notes.push(format!(
                    "project '{pid}': its changes are not counted: {}",
                    e.message
                )),
            }
        }
    }

    let affected = affected(ws, &changed);
    Ok(ImpactResult {
        vcs: vcs.name().to_string(),
        base: base.to_string(),
        head: head.unwrap_or("working tree").to_string(),
        scope: scope.labels().to_vec(),
        changed,
        affected,
        notes,
    })
}

/// The changed items of external project `k`, read through its own version control.
fn external_changes(
    ws: &Workspace,
    k: usize,
    project: &crate::scan::Project,
    base: Option<&str>,
    head: Option<&str>,
) -> Result<Vec<ChangedItem>> {
    let model = &project.model;
    let Some(vcs) = vcs::open_external(&ws.project().model, model)? else {
        bail!(
            NotAllowed,
            "it sets no `vcs:` and is not in this project's repository"
        );
    };
    let base = base.unwrap_or(vcs.head());
    let changes: Vec<FileChange> = vcs
        .changed(base, head)?
        .into_iter()
        .filter(|c| in_project(model, &c.path))
        .collect();
    let head_at = head.map_or(At::WorkingTree, At::Rev);
    let (before, now) = versions(
        model,
        vcs.as_ref(),
        &mut ScanCache::default(),
        (At::Rev(base), head_at),
        &changes,
    )?;
    Ok(classify_external(
        ws,
        k,
        project,
        &before,
        &now,
        head.is_none(),
    ))
}

/// The items of external project `k` added, modified or removed between two versions of
/// its changed files, by file and line, marked with the project.
fn classify_external(
    ws: &Workspace,
    k: usize,
    project: &crate::scan::Project,
    before: &ItemsById,
    now: &ItemsById,
    working_tree: bool,
) -> Vec<ChangedItem> {
    let model = &project.model;
    let index: HashMap<&str, usize> = project
        .items
        .iter()
        .enumerate()
        .map(|(i, it)| (it.id.as_str(), i))
        .collect();
    let pid = ws.snapshot().world().ids[k].map(str::to_string);
    let summary = |it: &Item| match index.get(it.id.as_str()) {
        Some(&i) if working_tree => ws.summary_ref(crate::graph::ItemRef {
            project: k,
            item: i,
        }),
        _ => ItemSummary {
            project: pid.clone(),
            ..ItemSummary::new(project, it)
        },
    };
    let mut out = Vec::new();
    for (id, (it, v)) in now {
        let (change, affects) = match before.get(id) {
            None => (Change::Added, true),
            Some((b, bv))
                if b.file != it.file || !item_lines(&bv.text, b).eq(item_lines(&v.text, it)) =>
            {
                (
                    Change::Modified,
                    crate::review::fingerprint(model, b) != crate::review::fingerprint(model, it),
                )
            }
            Some(_) => continue,
        };
        out.push(ChangedItem {
            change,
            item: summary(it),
            affects,
        });
    }
    for (id, (b, _)) in before {
        let still_there = now.contains_key(id) || (working_tree && index.contains_key(id.as_str()));
        if !still_there {
            out.push(ChangedItem {
                change: Change::Removed,
                item: ItemSummary {
                    project: pid.clone(),
                    ..ItemSummary::new(project, b)
                },
                affects: true,
            });
        }
    }
    out.sort_by(|a, b| (&a.item.file, a.item.line).cmp(&(&b.item.file, b.item.line)));
    out
}

/// How many of an item's commits are searched for the version a link was reviewed against.
const REVIEWED_DEPTH: usize = 500;

/// The version of item `i` that a link recording fingerprint `recorded` was reviewed
/// against: the newest of the commits that changed the item after which it had that
/// fingerprint. `None` without version control, for an item without an id, and when no
/// such commit is among its last commits (reviewed while uncommitted, or the history was
/// rewritten).
pub fn reviewed_version(ws: &Workspace, i: usize, recorded: &str) -> Result<Option<Commit>> {
    let it = ws.item(i);
    let model = &ws.project().model;
    if model.vcs.is_none() {
        return Ok(None);
    }
    let vcs = vcs::open(model, &model.root)?;
    let Some(id) = it.raw_id.as_deref().filter(|_| !it.id.is_empty()) else {
        return Ok(None);
    };
    let mut cache = ScanCache::default();
    // The item only changes in these commits, so its version after each is all there is.
    for commit in vcs.item_history(&it.file, id, REVIEWED_DEPTH)? {
        let cc = vcs.show(&commit.id)?;
        let at = (At::Nowhere, At::Nowhere);
        let (_, now) = versions(model, vcs.as_ref(), &mut cache, at, &cc.files)?;
        if let Some((v, _)) = now.get(&it.id)
            && crate::review::matches(model, recorded, v)
        {
            return Ok(Some(commit));
        }
    }
    Ok(None)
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
    let working_tree = matches!(at.1, At::WorkingTree);
    let (before, now) = versions(&ws.project().model, vcs, cache, at, changes)?;
    Ok(classify(ws, &before, &now, working_tree, scope))
}

/// The items added, modified or removed between the two versions of changed files, in
/// `scope`, by file and line.
fn classify(
    ws: &Workspace,
    before: &ItemsById,
    now: &ItemsById,
    working_tree: bool,
    scope: &Scope,
) -> Vec<ChangedItem> {
    let project = ws.project();
    let graph = ws.graph();
    let summary = |it: &Item| match graph.by_id.get(&it.id) {
        Some(&i) if working_tree => ws.summary(i),
        _ => ItemSummary::new(project, it),
    };
    let mut changed = Vec::new();
    for (id, (it, v)) in now {
        let (change, affects) = match before.get(id) {
            None => (Change::Added, true),
            Some((b, bv))
                if b.file != it.file || !item_lines(&bv.text, b).eq(item_lines(&v.text, it)) =>
            {
                (
                    Change::Modified,
                    crate::review::fingerprint(&project.model, b)
                        != crate::review::fingerprint(&project.model, it),
                )
            }
            Some(_) => continue,
        };
        if scope.contains(&it.file) {
            changed.push(ChangedItem {
                change,
                item: summary(it),
                affects,
            });
        }
    }
    for (id, (b, _)) in before {
        // Gone from the changed files and, for the working tree, from the whole project.
        let still_there = now.contains_key(id) || (working_tree && graph.by_id.contains_key(id));
        if !still_there && scope.contains(&b.file) {
            changed.push(ChangedItem {
                change: Change::Removed,
                item: ItemSummary::new(project, b),
                affects: true,
            });
        }
    }
    changed.sort_by(|a, b| (&a.item.file, a.item.line).cmp(&(&b.item.file, b.item.line)));
    changed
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
    let changed_ids: HashSet<&str> = changed
        .iter()
        .filter(|c| c.item.project.is_none())
        .map(|c| c.item.id.as_str())
        .collect();
    let mut seen: HashSet<usize> = HashSet::new();
    let mut queue: VecDeque<usize> = VecDeque::new();
    let mut out = Vec::new();
    for c in changed.iter().filter(|c| c.affects) {
        if let Some(pid) = &c.item.project {
            // An item of another project: whatever here links to it is affected.
            let via = format!(
                "{pid}:{}",
                c.item.key.as_deref().unwrap_or(&c.item.short_id)
            );
            let target = crate::scan::canonical_id(&c.item.id);
            for (i, it) in items.iter().enumerate() {
                if let Some(l) = it.links.iter().find(|l| {
                    l.project.as_deref() == Some(pid.as_str())
                        && crate::scan::canonical_id(&l.target) == target
                }) && !it.obsolete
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
            continue;
        }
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
    /// One item: its id, unique id prefix, or unique field value. Without it: the items
    /// of the project, or of `paths`.
    #[serde(default)]
    pub item: Option<String>,
    /// Only items in these files or directories (globs allowed). Not with `item`.
    #[serde(default)]
    pub paths: Vec<String>,
    /// At most this many commits. Default: 20.
    #[serde(default)]
    pub limit: Option<usize>,
    /// With each commit, the diff of what it changed in the item or items, as `diff`
    /// gives it. Implied by the diff options below.
    #[serde(default)]
    pub patch: bool,
    /// Diff only these parts, and leave out commits that changed nothing in them.
    #[serde(default)]
    pub only: Vec<Part>,
    /// Diff only these fields (`type` and `obsolete` count as fields), and leave out
    /// commits that changed none of them.
    #[serde(default)]
    pub fields: Vec<String>,
    /// Unchanged lines to show around each change of the text. Default: 3.
    #[serde(default)]
    pub context: Option<usize>,
    /// Ignore changes in whitespace only.
    #[serde(default)]
    pub ignore_whitespace: bool,
}

impl LogArgs {
    /// Whether each commit comes with its diff: asked for, or implied by a diff option.
    pub fn with_diffs(&self) -> bool {
        self.patch
            || !self.only.is_empty()
            || !self.fields.is_empty()
            || self.context.is_some()
            || self.ignore_whitespace
    }

    fn selection(&self) -> Selection<'_> {
        Selection {
            only: &self.only,
            fields: &self.fields,
        }
    }

    fn options(&self) -> Options {
        Options {
            context: self.context.unwrap_or(3),
            ignore_whitespace: self.ignore_whitespace,
        }
    }

    /// Whether commits are left out for changing nothing that is compared.
    fn filters(&self) -> bool {
        !self.selection().everything() || self.ignore_whitespace
    }
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct LogResult {
    /// The item, for an item's log.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<ItemSummary>,
    pub vcs: String,
    /// For an item's log: whether it has uncommitted changes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uncommitted: Option<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scope: Vec<String>,
    /// For the project's log: the items with uncommitted changes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub working_tree: Vec<ChangedItem>,
    /// With diffs: what the uncommitted changes are.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub working_tree_diffs: Vec<ItemDiff>,
    /// For the project's log: what the uncommitted changes to the model file change, one
    /// line each (`links[satisfies].review: (none) → true`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub working_tree_model: Vec<String>,
    /// External projects whose history could not be read, and why.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    pub commits: Vec<CommitLog>,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct CommitLog {
    #[serde(flatten)]
    pub commit: Commit,
    /// For the project's log: the items the commit changed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changed: Vec<ChangedItem>,
    /// With diffs: what the commit changed in the item, or in each item it changed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diffs: Vec<ItemDiff>,
    /// For the project's log: what the commit changed in the model, one line each.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub model: Vec<String>,
    /// The external project whose repository the commit is in, when that is not this
    /// project's: its id is not a revision here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
}

/// The start of a log, before its commits.
#[derive(Debug, Clone)]
pub struct LogStart {
    pub vcs: String,
    pub item: Option<ItemSummary>,
    pub uncommitted: Option<bool>,
    pub scope: Vec<String>,
    pub working_tree: Vec<ChangedItem>,
    pub working_tree_diffs: Vec<ItemDiff>,
    pub working_tree_model: Vec<String>,
    pub notes: Vec<String>,
}

/// What [`log_each`] hands over, in order: the start, then each commit.
#[derive(Debug, Clone)]
pub enum LogEvent {
    Start(Box<LogStart>),
    Commit(Box<CommitLog>),
    /// Something to say that was found after the start: an external project whose history
    /// could not be read further.
    Note(String),
}

pub fn log(ws: &Workspace, args: &LogArgs) -> Result<LogResult> {
    let mut result = None;
    log_each(ws, args, |e| {
        match e {
            LogEvent::Start(s) => {
                result = Some(LogResult {
                    item: s.item,
                    vcs: s.vcs,
                    uncommitted: s.uncommitted,
                    scope: s.scope,
                    working_tree: s.working_tree,
                    working_tree_diffs: s.working_tree_diffs,
                    working_tree_model: s.working_tree_model,
                    notes: s.notes,
                    commits: Vec::new(),
                })
            }
            LogEvent::Commit(c) => {
                if let Some(r) = &mut result {
                    r.commits.push(*c)
                }
            }
            LogEvent::Note(n) => {
                if let Some(r) = &mut result {
                    r.notes.push(n)
                }
            }
        }
        Ok(true)
    })?;
    result.ok_or_else(|| crate::err!(Internal, "the log did not start"))
}

/// The log of an item, or of the project or `paths`, handed to `on` piece by piece as it
/// is read: the start, then each commit, newest first. `on` returns false to stop; no
/// more history is read then, nor once `limit` commits are found.
pub fn log_each(
    ws: &Workspace,
    args: &LogArgs,
    on: impl FnMut(LogEvent) -> Result<bool>,
) -> Result<()> {
    check_fields(&ws.project().model, &args.fields)?;
    match &args.item {
        Some(_) if !args.paths.is_empty() => bail!(InvalidInput, "give an item or paths, not both"),
        Some(item) => item_log_each(ws, item, args, on),
        None => project_log_each(ws, args, on),
    }
}

/// The diff of the item `id` between the two versions of `changes`; none when nothing
/// compared differs.
fn item_diff(
    ws: &Workspace,
    vcs: &dyn Vcs,
    args: &LogArgs,
    at: (At, At),
    changes: Vec<FileChange>,
    id: &str,
) -> Result<Vec<ItemDiff>> {
    let model = &ws.project().model;
    let changes: Vec<FileChange> = changes
        .into_iter()
        .filter(|c| in_project(model, &c.path))
        .collect();
    let (before, now) = versions(model, vcs, &mut ScanCache::default(), at, &changes)?;
    Ok(item_diffs(
        ws,
        &before,
        &now,
        &[id.to_string()],
        &args.selection(),
        &args.options(),
        matches!(at.1, At::WorkingTree),
        false,
    ))
}

fn item_log_each(
    ws: &Workspace,
    item: &str,
    args: &LogArgs,
    mut on: impl FnMut(LogEvent) -> Result<bool>,
) -> Result<()> {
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
    let limit = args.limit.unwrap_or(20).max(1);
    let diffs = args.with_diffs();

    // Without a first commit there is nothing to compare with: all of it is uncommitted.
    let changes = vcs.changed(vcs.head(), None);
    let mut uncommitted = changes.as_ref().map_or(true, |cs| {
        cs.iter().any(|c| {
            c.path == it.file
                && (c.status == FileStatus::Added
                    || c.hunks.iter().any(|h| h.touches(it.line, it.end_line)))
        })
    });
    let mut working_tree_diffs = Vec::new();
    if diffs && let Ok(changes) = changes {
        let at = (At::Rev(vcs.head()), At::WorkingTree);
        working_tree_diffs = item_diff(ws, vcs.as_ref(), args, at, changes, &it.id)?;
        // What is shown as uncommitted is what the diff shows.
        uncommitted = !working_tree_diffs.is_empty();
    }
    if !on(LogEvent::Start(Box::new(LogStart {
        vcs: vcs.name().to_string(),
        item: Some(ws.summary(i)),
        uncommitted: Some(uncommitted),
        scope: Vec::new(),
        working_tree: Vec::new(),
        working_tree_diffs,
        working_tree_model: Vec::new(),
        notes: Vec::new(),
    })))? {
        return Ok(());
    }

    // Commits that changed nothing compared are left out, so more than `limit` may have
    // to be looked at.
    let read = if diffs && args.filters() {
        limit.max(1000)
    } else {
        limit
    };
    let mut found = 0;
    for commit in vcs.item_history(&it.file, id, read)? {
        let mut entry = CommitLog {
            commit,
            changed: Vec::new(),
            diffs: Vec::new(),
            model: Vec::new(),
            project: None,
        };
        if diffs {
            let cc = vcs.show(&entry.commit.id)?;
            // Both versions come from the changes' content handles.
            let at = (At::Nowhere, At::Nowhere);
            entry.diffs = item_diff(ws, vcs.as_ref(), args, at, cc.files, &it.id)?;
            if entry.diffs.is_empty() && args.filters() {
                continue;
            }
        }
        found += 1;
        if !on(LogEvent::Commit(Box::new(entry)))? || found == limit {
            break;
        }
    }
    Ok(())
}

/// The project's log, or that of `args.paths`, piece by piece (see [`log_each`]).
pub fn project_log_each(
    ws: &Workspace,
    args: &LogArgs,
    mut on: impl FnMut(LogEvent) -> Result<bool>,
) -> Result<()> {
    let model = &ws.project().model;
    let scope = Scope::resolve(ws, &args.paths)?;
    let vcs = vcs::open(model, &model.root)?;
    let limit = args.limit.unwrap_or(20).max(1);
    let diffs = args.with_diffs();
    // Every changed file of the project, not only those in scope, so that an item moved
    // into the scope from elsewhere shows as modified, as in `impact`.
    let relevant = |c: &FileChange| in_project(model, &c.path);
    let mut cache = ScanCache::default();
    // The items a change touched, and with diffs what it did to each. With diffs, an
    // item counts as changed only when its diff shows something.
    let changed_in = |cache: &mut ScanCache,
                      at: (At, At),
                      files: &[FileChange]|
     -> Result<(Vec<ChangedItem>, Vec<ItemDiff>)> {
        let working_tree = matches!(at.1, At::WorkingTree);
        let (before, now) = versions(model, vcs.as_ref(), cache, at, files)?;
        let mut changed = classify(ws, &before, &now, working_tree, &scope);
        if !diffs {
            return Ok((changed, Vec::new()));
        }
        let ids: Vec<String> = changed.iter().map(|c| c.item.id.clone()).collect();
        let found = item_diffs(
            ws,
            &before,
            &now,
            &ids,
            &args.selection(),
            &args.options(),
            working_tree,
            false,
        );
        changed.retain(|c| found.iter().any(|d| d.item.id == c.item.id));
        Ok((changed, found))
    };

    // The model's changes count for the whole project, not for some paths.
    let with_model = scope.is_all() && args.selection().everything();
    // Without a first commit there is nothing to compare the working tree with.
    let (working_tree, working_tree_diffs, working_tree_model) = match vcs.changed(vcs.head(), None)
    {
        Ok(changes) => {
            let at = (At::Rev(vcs.head()), At::WorkingTree);
            let model_lines = if with_model {
                model_diff(model, vcs.as_ref(), at, &changes)?
            } else {
                Vec::new()
            };
            let changes: Vec<FileChange> = changes.into_iter().filter(|c| relevant(c)).collect();
            let (c, d) = changed_in(&mut cache, at, &changes)?;
            (c, d, model_lines)
        }
        Err(e) if e.kind == crate::ErrorKind::NotFound => (Vec::new(), Vec::new(), Vec::new()),
        Err(e) => return Err(e),
    };
    // The external projects: their uncommitted changes now, their commits read as the log
    // reaches their dates, each through its own version control; a commit of a
    // repository both share is one entry.
    let (mut working_tree, mut working_tree_diffs) = (working_tree, working_tree_diffs);
    let mut notes = Vec::new();
    let snap = ws.snapshot();
    let w = snap.world();
    let mut opened: Vec<(usize, &crate::scan::Project, Box<dyn Vcs>)> = Vec::new();
    if scope.is_all() {
        for k in 1..w.members.len() {
            let pid = w.ids[k].unwrap_or_default();
            let Some(m) = w.member(k) else {
                notes.push(format!(
                    "project '{pid}': its commits are not listed: it is not available ({})",
                    w.problems[k].unwrap_or("not loaded")
                ));
                continue;
            };
            match vcs::open_external(model, &m.project.model) {
                Ok(Some(v)) => opened.push((k, m.project, v)),
                // Without version control of its own, and not in this project's: no history.
                Ok(None) => {}
                Err(e) => notes.push(format!(
                    "project '{pid}': its commits are not listed: {}",
                    e.message
                )),
            }
        }
    }
    // Asked only with external projects: it runs the version control.
    let own_repository = if opened.is_empty() {
        None
    } else {
        vcs.repository()
    };
    let mut externals: Vec<ExternalLog> = Vec::new();
    for (k, project, ev) in &opened {
        let pid = w.ids[*k].unwrap_or_default().to_string();
        let started = external_working_tree(ws, args, *k, project, ev.as_ref())
            .and_then(|wt| Ok((wt, ev.history(&[])?)));
        match started {
            Ok(((wt, wtd), stream)) => {
                working_tree.extend(wt);
                working_tree_diffs.extend(wtd);
                let shared = own_repository.is_some() && ev.repository() == own_repository;
                externals.push(ExternalLog {
                    k: *k,
                    project,
                    vcs: ev.as_ref(),
                    pid,
                    shared,
                    stream: Some(stream),
                    cache: ScanCache::default(),
                    ahead: VecDeque::new(),
                    failed: None,
                });
            }
            Err(e) => notes.push(format!(
                "project '{pid}': its commits are not listed: {}",
                e.message
            )),
        }
    }
    if !on(LogEvent::Start(Box::new(LogStart {
        vcs: vcs.name().to_string(),
        item: None,
        uncommitted: None,
        scope: scope.labels().to_vec(),
        working_tree,
        working_tree_diffs,
        working_tree_model,
        notes,
    })))? {
        return Ok(());
    }

    let paths = scope.literal_paths().unwrap_or_default();
    let mut found = 0;
    for cc in vcs.history(&paths)? {
        let cc = cc?;
        // Both versions come from the changes' content handles.
        let at = (At::Nowhere, At::Nowhere);
        let model_lines = if with_model {
            model_diff(model, vcs.as_ref(), at, &cc.files)?
        } else {
            Vec::new()
        };
        let files: Vec<FileChange> = cc.files.into_iter().filter(|c| relevant(c)).collect();
        if model_lines.is_empty() && !files.iter().any(|c| scope.contains(&c.path)) {
            continue;
        }
        cache.next_generation();
        let (mut changed, mut diffs) = changed_in(&mut cache, at, &files)?;
        if changed.is_empty() && model_lines.is_empty() {
            continue;
        }
        // External commits newer than this one come first; this one itself is merged.
        let key = date_key(&cc.commit.committed);
        let before = Some((key, cc.commit.id.as_str()));
        while let Some(p) = next_external(&mut externals, ws, args, before, limit) {
            found += 1;
            if !on(LogEvent::Commit(Box::new(p)))? || found == limit {
                return Ok(());
            }
        }
        let (c, d) = same_external(&mut externals, ws, args, &cc.commit.id, limit);
        changed.extend(c);
        diffs.extend(d);
        for n in externals.iter_mut().filter_map(|e| e.failed.take()) {
            if !on(LogEvent::Note(n))? {
                return Ok(());
            }
        }
        let more = on(LogEvent::Commit(Box::new(CommitLog {
            commit: cc.commit,
            changed,
            diffs,
            model: model_lines,
            project: None,
        })))?;
        found += 1;
        if !more || found == limit {
            return Ok(());
        }
    }
    while let Some(p) = next_external(&mut externals, ws, args, None, limit) {
        found += 1;
        if !on(LogEvent::Commit(Box::new(p)))? || found == limit {
            return Ok(());
        }
    }
    for n in externals.iter_mut().filter_map(|e| e.failed.take()) {
        if !on(LogEvent::Note(n))? {
            break;
        }
    }
    Ok(())
}

/// An external project's commits that changed its items, read from its history as the
/// log reaches them.
struct ExternalLog<'a> {
    k: usize,
    project: &'a crate::scan::Project,
    vcs: &'a dyn Vcs,
    pid: String,
    /// Whether its repository is this project's: its commits are this project's too, and
    /// come in the same order.
    shared: bool,
    /// `None` once read to the end, or when it could not be read further.
    stream: Option<vcs::CommitStream<'a>>,
    cache: ScanCache,
    /// Its commits read but not yet listed, newest first.
    ahead: VecDeque<CommitLog>,
    /// Why its history could not be read further, to say once.
    failed: Option<String>,
}

impl ExternalLog<'_> {
    /// Read its next commit that changed its items into [`ExternalLog::ahead`]; false at
    /// the end of its history, or when it cannot be read (said in `failed`).
    fn read_one(&mut self, ws: &Workspace, args: &LogArgs) -> bool {
        match self.next_commit(ws, args) {
            Ok(Some(c)) => {
                self.ahead.push_back(c);
                true
            }
            Ok(None) => {
                self.stream = None;
                false
            }
            Err(e) => {
                self.stream = None;
                self.failed = Some(format!(
                    "project '{}': its older commits are not listed: {}",
                    self.pid, e.message
                ));
                false
            }
        }
    }

    fn next_commit(&mut self, ws: &Workspace, args: &LogArgs) -> Result<Option<CommitLog>> {
        let Some(stream) = &mut self.stream else {
            return Ok(None);
        };
        for cc in stream.by_ref() {
            let cc = cc?;
            let files: Vec<FileChange> = (cc.files.into_iter())
                .filter(|c| in_project(&self.project.model, &c.path))
                .collect();
            if files.is_empty() {
                continue;
            }
            self.cache.next_generation();
            let (changed, diffs) = external_changed_in(
                ws,
                args,
                (self.k, self.project, self.vcs),
                &mut self.cache,
                (At::Nowhere, At::Nowhere),
                &files,
            )?;
            if changed.is_empty() {
                continue;
            }
            return Ok(Some(CommitLog {
                commit: cc.commit,
                changed,
                diffs,
                model: Vec::new(),
                project: (!self.shared).then(|| self.pid.clone()),
            }));
        }
        Ok(None)
    }

    /// Have its next commit read, if any.
    fn fill(&mut self, ws: &Workspace, args: &LogArgs) {
        if self.ahead.is_empty() {
            self.read_one(ws, args);
        }
    }

    /// Where commit `id` is among its commits not yet listed, reading ahead up to `limit`
    /// of them: in a shared repository, the commits before it come before it in the log
    /// whatever their dates say (a clock set wrong).
    fn position(
        &mut self,
        ws: &Workspace,
        args: &LogArgs,
        id: &str,
        limit: usize,
    ) -> Option<usize> {
        loop {
            if let Some(i) = self.ahead.iter().position(|c| c.commit.id == id) {
                return Some(i);
            }
            if self.ahead.len() >= limit || !self.read_one(ws, args) {
                return None;
            }
        }
    }
}

/// The next external commit to list, its entries of every external project merged; with
/// `before` (this project's next commit's date and id), only one that comes before that
/// commit: newer, or before it in a shared repository's order.
fn next_external(
    externals: &mut [ExternalLog],
    ws: &Workspace,
    args: &LogArgs,
    before: Option<(i64, &str)>,
    limit: usize,
) -> Option<CommitLog> {
    let mut first = None;
    for (i, e) in externals.iter_mut().enumerate() {
        e.fill(ws, args);
        let Some(date) = e.ahead.front().map(|c| date_key(&c.commit.committed)) else {
            continue;
        };
        let comes_first = match before {
            None => true,
            Some((key, id)) => {
                let at = if e.shared {
                    e.position(ws, args, id, limit)
                } else {
                    None
                };
                match at {
                    Some(at) => at > 0,
                    None => date > key,
                }
            }
        };
        if comes_first && first.is_none_or(|(_, d)| date > d) {
            first = Some((i, date));
        }
    }
    let mut c = externals[first?.0].ahead.pop_front()?;
    let (changed, diffs) = same_external(externals, ws, args, &c.commit.id, limit);
    c.changed.extend(changed);
    c.diffs.extend(diffs);
    Some(c)
}

/// What the external projects' entries for commit `id` changed, taken from those not yet
/// listed: a commit of a repository they share with this project, or with each other.
fn same_external(
    externals: &mut [ExternalLog],
    ws: &Workspace,
    args: &LogArgs,
    id: &str,
    limit: usize,
) -> (Vec<ChangedItem>, Vec<ItemDiff>) {
    let (mut changed, mut diffs) = (Vec::new(), Vec::new());
    for e in externals.iter_mut() {
        e.fill(ws, args);
        let at = if e.shared {
            e.position(ws, args, id, limit)
        } else {
            e.ahead.front().filter(|c| c.commit.id == id).map(|_| 0)
        };
        if let Some(c) = at.and_then(|i| e.ahead.remove(i)) {
            changed.extend(c.changed);
            diffs.extend(c.diffs);
        }
    }
    (changed, diffs)
}

/// The items of external project `k` changed between two versions (`at`) of `files`, and
/// with diffs what the change did to each; an item counts as changed only when its diff
/// shows something.
fn external_changed_in(
    ws: &Workspace,
    args: &LogArgs,
    (k, project, vcs): (usize, &crate::scan::Project, &dyn Vcs),
    cache: &mut ScanCache,
    at: (At, At),
    files: &[FileChange],
) -> Result<(Vec<ChangedItem>, Vec<ItemDiff>)> {
    let working_tree = matches!(at.1, At::WorkingTree);
    let (before, now) = versions(&project.model, vcs, cache, at, files)?;
    let mut changed = classify_external(ws, k, project, &before, &now, working_tree);
    if !args.with_diffs() {
        return Ok((changed, Vec::new()));
    }
    let pid = ws.snapshot().world().ids[k].unwrap_or_default().to_string();
    let found = super::diff::external_item_diffs(
        ws,
        project,
        &pid,
        &before,
        &now,
        &args.selection(),
        &args.options(),
    );
    changed.retain(|c| found.iter().any(|d| d.item.id == c.item.id));
    Ok((changed, found))
}

/// External project `k`'s uncommitted changes: its items, and with diffs what they are.
fn external_working_tree(
    ws: &Workspace,
    args: &LogArgs,
    k: usize,
    project: &crate::scan::Project,
    vcs: &dyn Vcs,
) -> Result<(Vec<ChangedItem>, Vec<ItemDiff>)> {
    match vcs.changed(vcs.head(), None) {
        Ok(changes) => {
            let changes: Vec<FileChange> = (changes.into_iter())
                .filter(|c| in_project(&project.model, &c.path))
                .collect();
            let at = (At::Rev(vcs.head()), At::WorkingTree);
            let mut cache = ScanCache::default();
            external_changed_in(ws, args, (k, project, vcs), &mut cache, at, &changes)
        }
        Err(e) if e.kind == crate::ErrorKind::NotFound => Ok((Vec::new(), Vec::new())),
        Err(e) => Err(e),
    }
}

/// An ISO 8601 date (`2026-12-03T10:15:07+01:00`) as seconds since 1970 in UTC, to order
/// commits of different repositories; 0 when it does not parse.
fn date_key(date: &str) -> i64 {
    let num = |r: std::ops::Range<usize>| date.get(r).and_then(|s| s.parse::<i64>().ok());
    let (Some(y), Some(mo), Some(d)) = (num(0..4), num(5..7), num(8..10)) else {
        return 0;
    };
    let (h, mi, sec) = (
        num(11..13).unwrap_or(0),
        num(14..16).unwrap_or(0),
        num(17..19).unwrap_or(0),
    );
    // Days from the civil date (Howard Hinnant's algorithm).
    let y = if mo <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (mo + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    let offset = match (date.get(19..20), num(20..22), num(23..25)) {
        (Some("+"), Some(oh), om) => oh * 3600 + om.unwrap_or(0) * 60,
        (Some("-"), Some(oh), om) => -(oh * 3600 + om.unwrap_or(0) * 60),
        _ => 0,
    };
    days * 86400 + h * 3600 + mi * 60 + sec - offset
}
