//! `tyr impact` and `tyr log`: what a change affects, and an item's history. Both need the
//! model's version control (see [`crate::vcs`]) and fail clearly without it.

use std::cell::OnceCell;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::rc::Rc;

use serde::{Deserialize, Serialize};

use super::diff::{ItemDiff, Part, Selection, check_fields, item_diffs};
use super::from_text::{Found, Prose};
use super::scope::Scope;
use super::{ItemSummary, Workspace};
use crate::diff::Options;
use crate::graph::{ItemRef, World};
use crate::model::shared::Repositories;
use crate::model::{Direction, MODEL_NAMES, Model};
use crate::scan::{Item, line_starts, scan_text};
use crate::users::Listed;
use crate::vcs::{self, Commit, FileChange, FileStatus, Vcs};
use crate::{Result, bail};

mod item;
mod model;
use item::{ItemReads, ItemWalk};
pub(super) use model::{Between, ModelDiff, model_diff};
use model::{TakenFrom, commit_name, model_file_in, of_every_side};

#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImpactArgs {
    /// The version to compare with (default: the last commit).
    #[serde(default)]
    pub base: Option<String>,
    /// The changed version (default: the working tree).
    #[serde(default)]
    pub head: Option<String>,
    /// Only changes in these files or directories (affected items anywhere).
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
    /// Only the review fingerprints of its links changed (`tyr review`): in the same
    /// file, its lines are the same once their `reviewed="…"` are left out. It affects
    /// nothing downstream.
    Reviewed,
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
    /// Added: its text stood as prose in the same file before (made from the text).
    /// Removed: its text stays there as prose (turned back into text).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prose: Option<Prose>,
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
    /// The item it was reached from: its key, else its short id, `PROJECT:KEY` for one of
    /// another project.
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
    /// Changed items of this project, then of the projects its model lists (each compared
    /// in its own repository, with the same revisions).
    pub changed: Vec<ChangedItem>,
    /// Items downstream of the changed ones (and items linking to removed ones), nearest
    /// first, without the changed items themselves: this project's, and those of the
    /// projects its model lists that are reached through this one's (`item.project`).
    pub affected: Vec<AffectedItem>,
    /// Upstream items with a link of their own down to a changed item of another project
    /// (`allocates`), between this project and one it lists.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub upstream: Vec<AffectedItem>,
    /// The other projects reached, nearest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reaches: Vec<Reached>,
    /// Listed projects whose changes, or whose affected items, could not be read, and why.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

impl ImpactResult {
    /// The other projects reached, in words: `demo/cust-a (2 items), demo/cust-b (1 item)`.
    pub fn reached_words(&self) -> Option<String> {
        let words: Vec<String> = (self.reaches.iter())
            .map(|r| {
                let s = if r.items == 1 { "" } else { "s" };
                format!("{} ({} item{s})", r.project, r.items)
            })
            .collect();
        (!words.is_empty()).then(|| words.join(", "))
    }
}

/// Another project a change reaches.
#[derive(Debug, Clone, PartialEq, Serialize, schemars::JsonSchema)]
pub struct Reached {
    pub project: String,
    /// How many of its items: those in `affected` and `upstream`, and those reached that
    /// changed themselves.
    pub items: usize,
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
        if MODEL_NAMES
            .iter()
            .any(|n| crate::store::is_file(&dir.join(n)))
        {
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

/// A version of a file: its text, where each line of it starts, and the items with an id
/// in it.
pub(super) struct Scanned {
    /// Empty in a version without items: nobody asks for its lines.
    pub(super) lines: Vec<usize>,
    pub(super) text: String,
    pub(super) items: Vec<Item>,
}

impl Scanned {
    pub(super) fn version(&self) -> super::from_text::Version<'_> {
        (&self.text, &self.items)
    }
}

/// Scanned versions by content handle and path. History reads each version twice in a row
/// (after a change, then before the next older one), so two generations are kept.
#[derive(Default)]
pub(super) struct ScanCache {
    current: HashMap<(String, String), Rc<Scanned>>,
    previous: HashMap<(String, String), Rc<Scanned>>,
    /// The size of the texts in `current`.
    bytes: usize,
}

impl ScanCache {
    /// Start a new generation; versions not used since the last one are dropped.
    fn next_generation(&mut self) {
        self.previous = std::mem::take(&mut self.current);
        self.bytes = 0;
    }

    /// The size of the versions this generation used.
    fn bytes(&self) -> usize {
        self.bytes
    }
}

#[cfg(test)]
thread_local! {
    /// The files `scan_version` read on this thread, in order, for tests to count.
    static PARSED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The files read on this thread since the last call.
#[cfg(test)]
pub(super) fn take_parsed() -> Vec<String> {
    PARSED.with(|p| std::mem::take(&mut *p.borrow_mut()))
}

fn scan_version(model: &Model, rel: &str, text: String) -> Scanned {
    #[cfg(test)]
    PARSED.with(|p| p.borrow_mut().push(rel.to_string()));
    // Most versions of most files hold no item: skip the scan.
    if !text.contains("tyr-item") {
        return Scanned {
            lines: Vec::new(),
            text,
            items: Vec::new(),
        };
    }
    let path = model.root.join(rel);
    let items: Vec<Item> = scan_text(model, &path, rel, &text)
        .map(|s| s.items)
        .unwrap_or_default()
        .into_iter()
        .filter(|it| !it.id.is_empty())
        .collect();
    Scanned {
        lines: line_starts(&text),
        text,
        items,
    }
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
        cache.bytes += s.text.len();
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

/// The lines of item `it` of `v`, from its opening tag to its closing tag, without a look
/// at the lines before it: a comparison of two versions asks for every item.
pub(super) fn item_lines<'t>(v: &'t Scanned, it: &Item) -> impl Iterator<Item = &'t str> {
    let start = |line: usize| v.lines.get(line).copied().unwrap_or(v.text.len());
    lines_of(&v.text[start(it.line - 1)..start(it.end_line)])
}

/// The lines of `text` with their ends; in tests each one read is counted.
fn lines_of(text: &str) -> impl Iterator<Item = &str> {
    let lines = text.split_inclusive('\n');
    #[cfg(test)]
    let lines = lines.inspect(|_| crate::growth::step());
    lines
}

/// Whether item `b` of `before` and `it` of `now` differ only in their links' review
/// fingerprints.
fn reviewed_only(before: &Scanned, b: &Item, now: &Scanned, it: &Item) -> bool {
    let strip = |v, x| item_lines(v, x).map(crate::review::without_reviewed);
    strip(before, b).eq(strip(now, it))
}

pub fn impact(ws: &Workspace, args: &ImpactArgs) -> Result<ImpactResult> {
    let project = ws.project();
    let model = &project.model;
    let scope = Scope::resolve_or(ws, &args.paths, |name| {
        Some(format!(
            "{name} is an item, and impact follows changes already made: \
             `tyr trace {} --down` shows what a change of it would reach",
            crate::api::command_word(name)
        ))
    })?;
    let vcs = ws.vcs()?;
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
    let w = ws.snapshot().world();
    let listed = Listed::new(&w);
    if scope.is_all() {
        let home = super::diff::Home::new(vcs.as_ref());
        for k in 1..w.members.len() {
            // One that only a listed project lists is no business of this one: another
            // customer's, say.
            if !(listed.sees(k) || w.ids[k].is_some_and(|p| listed.unavailable.contains(&p))) {
                continue;
            }
            let pid = w.ids[k].unwrap_or_default();
            let Some(m) = w.member(k) else {
                notes.push(format!(
                    "project '{pid}': its changes are not counted: it is not available ({})",
                    w.problems[k].unwrap_or("not loaded")
                ));
                continue;
            };
            match external_changes(ws, &home, (k, pid), m.project, args.base.as_deref(), head) {
                Ok(c) => changed.extend(c),
                Err(e) => notes.push(format!(
                    "project '{pid}': its changes are not counted: {}",
                    e.message
                )),
            }
        }
    }

    let (affected, upstream, reaches) = affected(ws, &w, &listed, &changed);
    if model.id.is_some() && !listed.unavailable.is_empty() && changed.iter().any(|c| c.affects) {
        notes.push(format!(
            "items affected may be {}",
            crate::users::in_unavailable(&listed.unavailable)
        ));
    }
    Ok(ImpactResult {
        vcs: vcs.name().to_string(),
        base: base.to_string(),
        head: head.unwrap_or("working tree").to_string(),
        scope: scope.labels().to_vec(),
        changed,
        affected,
        upstream,
        reaches,
        notes,
    })
}

/// The changed items of external project `k` (id `pid`), read through its own version
/// control.
fn external_changes(
    ws: &Workspace,
    home: &super::diff::Home,
    (k, pid): (usize, &str),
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
    home.same_history(vcs.as_ref(), "impact", pid, &[base, head])?;
    let base = base.unwrap_or(vcs.head());
    let changes: Vec<FileChange> = vcs
        .changed(base, head)?
        .into_iter()
        .filter(|c| in_project(model, &c.path))
        .collect();
    let head_at = head.map_or(At::WorkingTree, At::Rev);
    let v = versions(
        model,
        vcs.as_ref(),
        &mut ScanCache::default(),
        (At::Rev(base), head_at),
        &changes,
    )?;
    Ok(classify_external(ws, k, project, &v, head.is_none()))
}

/// The items of external project `k` added, modified or removed between two versions of
/// its changed files, by file and line, marked with the project.
fn classify_external(
    ws: &Workspace,
    k: usize,
    project: &crate::scan::Project,
    vs: &Versions,
    working_tree: bool,
) -> Vec<ChangedItem> {
    let (before, now) = (&vs.before, &vs.now);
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
            Some((b, bv)) if b.file != it.file || !item_lines(bv, b).eq(item_lines(v, it)) => {
                if b.file == it.file && reviewed_only(bv, b, v, it) {
                    (Change::Reviewed, false)
                } else {
                    (
                        Change::Modified,
                        crate::review::fingerprint(model, b)
                            != crate::review::fingerprint(model, it),
                    )
                }
            }
            Some(_) => continue,
        };
        out.push(ChangedItem {
            change,
            item: summary(it),
            affects,
            prose: (change == Change::Added)
                .then(|| vs.prose(model, it, true))
                .flatten()
                .map(|f| f.prose.clone()),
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
                prose: vs.prose(model, b, false).map(|f| f.prose.clone()),
            });
        }
    }
    out.sort_by(|a, b| (&a.item.file, a.item.line).cmp(&(&b.item.file, b.item.line)));
    out
}

/// The version control an item's history is read through: this project's for its own
/// item, the item's project's for an external one (the repository it is in, also when
/// that is this project's). An external project that is unavailable, or that has no
/// history, fails with the reason.
pub(super) fn vcs_of(ws: &Workspace, t: crate::graph::ItemRef) -> Result<Box<dyn Vcs>> {
    if t.is_local() {
        return ws.vcs();
    }
    let snap = ws.snapshot();
    let w = snap.world();
    let pid = w.ids[t.project].unwrap_or_default();
    let Some(m) = w.member(t.project) else {
        bail!(
            NotFound,
            "project '{pid}' is not available ({})",
            w.problems[t.project].unwrap_or("not loaded")
        );
    };
    match vcs::open_external(&ws.project().model, &m.project.model) {
        Ok(Some(v)) => Ok(v),
        // Neither project sets `vcs:`: this project's error says where to add it.
        Err(e) if m.project.model.vcs.is_none() => Err(ws.vcs().err().unwrap_or(e)),
        Err(e) => Err(e),
        Ok(None) => bail!(
            NotAllowed,
            "project '{pid}' sets no `vcs:` and is not in this project's repository: it has no history"
        ),
    }
}

/// What [`reviewed_version`] read, for the next lookup in the same project (one per
/// project: its files are read with its model, its commits from its history): each
/// commit's changes, each file at a commit, and each version of a file.
#[derive(Default)]
pub(super) struct ReviewedCache {
    shows: HashMap<String, Rc<vcs::CommitChanges>>,
    at: HashMap<(String, String), Option<Rc<Scanned>>>,
    scans: ScanCache,
}

/// The version of item `t` that a link recording fingerprint `recorded` was reviewed
/// against (ADR 0006). `written`: the commit that last wrote that fingerprint into the
/// link's file, when it is known and in the item's history. When the item has the
/// fingerprint there, the walk starts there ([`reviewed_from`]): the item's last change
/// at or before it. Otherwise the newest of the commits that changed the item after
/// which it had that fingerprint, read from the last commit back to the item's first.
/// `None` without version control, for an item without an id, and when no such commit
/// is in its history (reviewed while uncommitted, or the history was rewritten). An item
/// of an external project is looked up in its history, read as `log` reads it
/// ([`vcs::open_external`]). Only the item's file is read at each commit (another
/// changed file only when the item is not in it: its file was renamed), each version
/// once for all the lookups that share `cache`.
pub(super) fn reviewed_version(
    ws: &Workspace,
    t: crate::graph::ItemRef,
    recorded: &str,
    written: Option<&str>,
    cache: &mut ReviewedCache,
) -> Result<Option<Commit>> {
    let snap = ws.snapshot();
    let w = snap.world();
    let Some(m) = w.member(t.project) else {
        return Ok(None);
    };
    let it = w.item(t);
    let model = &m.project.model;
    let vcs = if t.is_local() {
        // Its own version control fails loudly; without one, the home repository's (opened
        // as an external), else no history.
        match ws.vcs() {
            Ok(v) => v,
            Err(_) if model.vcs.is_none() => return Ok(None),
            Err(e) => return Err(e),
        }
    } else {
        match vcs_of(ws, t) {
            Ok(v) => v,
            // No history to look in.
            Err(_) => return Ok(None),
        }
    };
    let Some(id) = it.raw_id.as_deref().filter(|_| !it.id.is_empty()) else {
        return Ok(None);
    };
    let vcs = vcs.as_ref();
    if let Some(c) = written
        && let Some(v) = read_at_commit(model, vcs, cache, c, &it.file)?
        && (v.items.iter().find(|v| v.id == it.id))
            .is_some_and(|found| crate::review::matches(model, recorded, found))
        && let Some(found) = first_with(model, vcs, cache, it, id, recorded, reviewed_from(c))?
    {
        return Ok(Some(found));
    }
    first_with(model, vcs, cache, it, id, recorded, None)
}

/// Where the walk for the reviewed version starts once the item is known to have the
/// recorded fingerprint at `review`, the commit that wrote it into the link's file (ADR
/// 0006): there, which names the version reviewed, the item's last change at or before
/// it. The alternative, open for a future version, is `None` (from the last commit): the
/// newest change after which the item had that fingerprint. The two differ only when
/// the item came back to the reviewed text after the review, and give the same diff.
fn reviewed_from(review: &str) -> Option<&str> {
    Some(review)
}

/// The first of the commits that changed item `it` (id `id` as written), from commit
/// `from` (else the last commit), after which it had fingerprint `recorded`.
fn first_with(
    model: &Model,
    vcs: &dyn Vcs,
    cache: &mut ReviewedCache,
    it: &Item,
    id: &str,
    recorded: &str,
    from: Option<&str>,
) -> Result<Option<Commit>> {
    // The item only changes in these commits, so its version after each is all there is.
    // Its file at each one: where it is now, else where an older commit had it.
    let mut path = it.file.clone();
    for commit in vcs.item_commits(&it.file, id, from)? {
        let commit = commit?;
        // The item's file first; the other files the commit wrote only when it is not there.
        if let Some(v) = read_at_commit(model, vcs, cache, &commit.id, &path)?
            && let Some(found) = v.items.iter().find(|v| v.id == it.id)
        {
            if crate::review::matches(model, recorded, found) {
                return Ok(Some(commit));
            }
            continue;
        }
        let cc = match cache.shows.get(&commit.id) {
            Some(cc) => cc.clone(),
            None => {
                let cc = Rc::new(vcs.show(&commit.id)?);
                cache.shows.insert(commit.id.clone(), cc.clone());
                cc
            }
        };
        let others =
            (cc.files.iter()).filter(|c| c.status != FileStatus::Deleted && c.path != path);
        for c in others {
            let Some(v) = version(
                model,
                vcs,
                &mut cache.scans,
                c.new.as_deref(),
                At::Nowhere,
                &c.path,
            )?
            else {
                continue;
            };
            let Some(found) = v.items.iter().find(|v| v.id == it.id) else {
                continue;
            };
            if crate::review::matches(model, recorded, found) {
                return Ok(Some(commit));
            }
            path.clone_from(&c.path);
            break;
        }
    }
    Ok(None)
}

/// File `path` at commit `commit`, scanned: each (commit, path) read once, each version
/// (by its content handle) scanned once.
fn read_at_commit(
    model: &Model,
    vcs: &dyn Vcs,
    cache: &mut ReviewedCache,
    commit: &str,
    path: &str,
) -> Result<Option<Rc<Scanned>>> {
    let key = (commit.to_string(), path.to_string());
    if let Some(v) = cache.at.get(&key) {
        return Ok(v.clone());
    }
    let v = match vcs.read_at_with_handle(commit, path)? {
        None => None,
        Some((Some(h), text)) => {
            let scans = &mut cache.scans.current;
            let s = scans
                .entry((h, path.to_string()))
                .or_insert_with(|| Rc::new(scan_version(model, path, text)));
            Some(s.clone())
        }
        Some((None, text)) => Some(Rc::new(scan_version(model, path, text))),
    };
    cache.at.insert(key, v.clone());
    Ok(v)
}

/// The last commit that changed item `it`, which is as that commit left it; `None` for an
/// item in no commit or without an id.
pub(super) fn last_change(model: &Model, vcs: &dyn Vcs, it: &Item) -> Option<Commit> {
    if it.raw_id.is_none() || it.id.is_empty() {
        return None;
    }
    let mut reads = ItemReads::default();
    let paths = vec![it.file.clone()];
    let mut walk = ItemWalk::new((model, vcs), &mut reads, &it.id, paths, None);
    walk.next().ok().flatten().map(|c| c.commit)
}

/// Whether item `it` of the working tree differs from the last commit, by the rule of
/// [`classify`], and the files it was in there; `changes` are the working tree's. Without
/// a commit all of it is uncommitted.
fn committed<E>(
    model: &Model,
    vcs: &dyn Vcs,
    it: &Item,
    changes: std::result::Result<&[FileChange], E>,
) -> Result<(bool, Vec<String>)> {
    let own = || vec![it.file.clone()];
    let Ok(changes) = changes else {
        return Ok((true, own()));
    };
    let Some(change) = changes.iter().find(|c| c.path == it.file) else {
        return Ok((false, own()));
    };
    let mut cache = ScanCache::default();
    let mut read = |c: &FileChange, new: bool| -> Result<Option<(Item, Rc<Scanned>)>> {
        let (handle, at) = match new {
            true => (&c.new, At::WorkingTree),
            false => (&c.old, At::Rev(vcs.head())),
        };
        let v = version(model, vcs, &mut cache, handle.as_deref(), at, &c.path)?;
        let find = |v: &Rc<Scanned>| v.items.iter().find(|x| x.id == it.id).cloned();
        Ok(v.and_then(|v| Some((find(&v)?, v))))
    };
    if change.status != FileStatus::Added
        && let Some((old, before)) = read(change, false)?
    {
        // Line ends that git converts are no change: git tells which lines are.
        let touched = change.hunks.iter().any(|h| h.touches(it.line, it.end_line));
        let differs = touched
            && read(change, true)?
                .is_none_or(|(new, now)| !item_lines(&before, &old).eq(item_lines(&now, &new)));
        return Ok((differs, own()));
    }
    // New in its file: from the files another change took it out of, if any.
    let mut paths = Vec::new();
    for c in changes {
        if c.status != FileStatus::Added && in_project(model, &c.path) && read(c, false)?.is_some()
        {
            paths.push(c.path.clone());
        }
    }
    Ok((true, if paths.is_empty() { own() } else { paths }))
}

/// The items of changed files, by id, each with the version of the file it is in.
pub(super) type ItemsById = BTreeMap<String, (Item, Rc<Scanned>)>;

/// The two versions of changed files: their items by id, and each file's versions.
pub(super) struct Versions {
    pub(super) before: ItemsById,
    pub(super) now: ItemsById,
    files: HashMap<String, FileVersions>,
}

/// A changed file's two versions (`None`: not there), and what its added and removed items
/// were made from or turned into, found once.
struct FileVersions {
    old: Option<Rc<Scanned>>,
    new: Option<Rc<Scanned>>,
    made: OnceCell<HashMap<String, Found>>,
    back: OnceCell<HashMap<String, Found>>,
}

impl Versions {
    /// The prose the added item `it` was made from (`made`), or the removed item `it` was
    /// turned into, in the other version of its file (see [`super::from_text`]).
    pub(super) fn prose(&self, model: &Model, it: &Item, made: bool) -> Option<&Found> {
        let f = self.files.get(&it.file)?;
        let (Some(old), Some(new)) = (&f.old, &f.new) else {
            return None;
        };
        let found = if made {
            f.made.get_or_init(|| {
                let added: Vec<&Item> = (new.items.iter())
                    .filter(|x| !self.before.contains_key(&x.id))
                    .collect();
                super::from_text::matches(
                    model,
                    &it.file,
                    new.version(),
                    old.version(),
                    &added,
                    true,
                )
            })
        } else {
            f.back.get_or_init(|| {
                let removed: Vec<&Item> = (old.items.iter())
                    .filter(|x| !self.now.contains_key(&x.id))
                    .collect();
                super::from_text::matches(
                    model,
                    &it.file,
                    old.version(),
                    new.version(),
                    &removed,
                    false,
                )
            })
        };
        found.get(&it.id)
    }
}

/// The items of the files in `changes` before and after the change (read from the changes'
/// content handles, else from `at`), and each file's two versions.
pub(super) fn versions(
    model: &Model,
    vcs: &dyn Vcs,
    cache: &mut ScanCache,
    at: (At, At),
    changes: &[FileChange],
) -> Result<Versions> {
    let (base, head) = at;
    let mut now = ItemsById::new();
    let mut before = ItemsById::new();
    let mut files = HashMap::new();
    for c in changes {
        let mut new = None;
        let mut old = None;
        if c.status != FileStatus::Deleted
            && let Some(v) = version(model, vcs, cache, c.new.as_deref(), head, &c.path)?
        {
            for it in &v.items {
                now.entry(it.id.clone()).or_insert((it.clone(), v.clone()));
            }
            new = Some(v);
        }
        if c.status != FileStatus::Added
            && let Some(v) = version(model, vcs, cache, c.old.as_deref(), base, &c.path)?
        {
            for it in &v.items {
                before
                    .entry(it.id.clone())
                    .or_insert((it.clone(), v.clone()));
            }
            old = Some(v);
        }
        files.insert(
            c.path.clone(),
            FileVersions {
                old,
                new,
                made: OnceCell::new(),
                back: OnceCell::new(),
            },
        );
    }
    Ok(Versions { before, now, files })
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
    let v = versions(&ws.project().model, vcs, cache, at, changes)?;
    Ok(classify(ws, &v, working_tree, scope, None))
}

/// The items added, modified or removed between the two versions of changed files, in
/// `scope`, by file and line; with `only`, that item alone.
fn classify(
    ws: &Workspace,
    vs: &Versions,
    working_tree: bool,
    scope: &Scope,
    only: Option<&str>,
) -> Vec<ChangedItem> {
    let wanted = |id: &String| only.is_none_or(|o| o == id);
    let (before, now) = (&vs.before, &vs.now);
    let project = ws.project();
    let graph = ws.graph();
    let summary = |it: &Item| match graph.by_id.get(&it.id) {
        Some(&i) if working_tree => ws.summary(i),
        _ => ItemSummary::new(project, it),
    };
    let mut changed = Vec::new();
    for (id, (it, v)) in now.iter().filter(|(id, _)| wanted(id)) {
        let (change, affects) = match before.get(id) {
            None => (Change::Added, true),
            Some((b, bv)) if b.file != it.file || !item_lines(bv, b).eq(item_lines(v, it)) => {
                if b.file == it.file && reviewed_only(bv, b, v, it) {
                    (Change::Reviewed, false)
                } else {
                    (
                        Change::Modified,
                        crate::review::fingerprint(&project.model, b)
                            != crate::review::fingerprint(&project.model, it),
                    )
                }
            }
            Some(_) => continue,
        };
        if scope.contains(&it.file) {
            let made = change == Change::Added;
            changed.push(ChangedItem {
                change,
                item: summary(it),
                affects,
                prose: made
                    .then(|| vs.prose(&project.model, it, true))
                    .flatten()
                    .map(|f| f.prose.clone()),
            });
        }
    }
    for (id, (b, _)) in before.iter().filter(|(id, _)| wanted(id)) {
        // Gone from the changed files and, for the working tree, from the whole project.
        let still_there = now.contains_key(id) || (working_tree && graph.by_id.contains_key(id));
        if !still_there && scope.contains(&b.file) {
            changed.push(ChangedItem {
                change: Change::Removed,
                item: ItemSummary::new(project, b),
                affects: true,
                prose: vs.prose(&project.model, b, false).map(|f| f.prose.clone()),
            });
        }
    }
    changed.sort_by(|a, b| (&a.item.file, a.item.line).cmp(&(&b.item.file, b.item.line)));
    changed
}

/// The items the changed ones reach, breadth-first over this project and those its model
/// lists (`listed`): downstream, and upstream of a change in another project
/// ([`ImpactResult::upstream`]).
///
/// An item of another project is listed only when it was reached through this project: a
/// product hears of its customers' items, a customer not of the product's own tests. No
/// other project is walked, although one a listed project lists is loaded too: a customer
/// would hear of another customer. A changed item is walked on from, but not listed again.
fn affected(
    ws: &Workspace,
    w: &World,
    listed: &Listed,
    changed: &[ChangedItem],
) -> (Vec<AffectedItem>, Vec<AffectedItem>, Vec<Reached>) {
    let project_of = |c: &ChangedItem| match &c.item.project {
        None => Some(0),
        Some(p) => w.index_of(p),
    };
    let name = |s: &ItemSummary| {
        let own = s.key.as_deref().unwrap_or(&s.short_id);
        match &s.project {
            Some(p) => format!("{p}:{own}"),
            None => own.to_string(),
        }
    };
    let skipped: HashSet<(usize, String)> = (changed.iter())
        .filter_map(|c| Some((project_of(c)?, crate::scan::canonical_id(&c.item.id))))
        .collect();
    let is_changed =
        |r: ItemRef| skipped.contains(&(r.project, crate::scan::canonical_id(&w.item(r).id)));
    let entry = |r: ItemRef, distance: usize, link: &str, via: String| AffectedItem {
        item: ws.summary_ref(r),
        distance,
        link: link.to_string(),
        via,
    };
    // Where the walk is: an item, whether it was reached through this project, and how far.
    let mut queue: VecDeque<(ItemRef, bool, usize)> = VecDeque::new();
    let mut seen: HashSet<(ItemRef, bool)> = HashSet::new();
    let mut out: Vec<(ItemRef, AffectedItem)> = Vec::new();
    let mut upstream: Vec<(ItemRef, AffectedItem)> = Vec::new();
    // Every item reached, a changed one too, for the projects.
    let mut hit: Vec<ItemRef> = Vec::new();
    let starts = || {
        (changed.iter().filter(|c| c.affects))
            .filter_map(|c| Some((c, project_of(c)?)))
            .filter(|(_, k)| listed.sees(*k))
    };
    // Removed items have no place in the graph: every link of the walked projects that
    // still names one.
    let removed: HashMap<(usize, String), &ChangedItem> = starts()
        .filter(|(c, _)| c.change == Change::Removed)
        .map(|(c, k)| ((k, crate::scan::canonical_id(&c.item.id)), c))
        .collect();
    for (c, k) in starts().filter(|(c, _)| c.change != Change::Removed) {
        let id = crate::scan::canonical_id(&c.item.id);
        let Some(&item) = w.member(k).and_then(|m| m.graph.by_id.get(&id)) else {
            continue;
        };
        let r = ItemRef { project: k, item };
        if seen.insert((r, k == 0)) {
            queue.push_back((r, k == 0, 0));
        }
        for e in w.neighbours(r, Direction::Up) {
            let o = e.other;
            let ours = k == 0 || o.project == 0;
            if !e.outgoing && o.project != k && ours && listed.sees(o.project) {
                upstream.push((o, entry(o, 1, &w.link(&e).link_type, name(&c.item))));
            }
        }
    }
    let walked = (0..w.members.len()).filter(|&k| listed.sees(k) && !removed.is_empty());
    for (k, m) in walked.filter_map(|k| Some((k, w.member(k)?))) {
        for (item, it) in m.project.items.iter().enumerate() {
            for l in &it.links {
                let local = crate::graph::is_local(m.project, l);
                let to = match (&l.project, local) {
                    (Some(p), false) => w.index_of(p),
                    _ => Some(k),
                };
                let target = to.map(|to| (to, crate::scan::canonical_id(&l.target)));
                let Some((to, c)) = target.and_then(|t| Some((t.0, *removed.get(&t)?))) else {
                    continue;
                };
                let r = ItemRef { project: k, item };
                if !local && it.obsolete {
                    continue;
                }
                let via = name(&c.item);
                // Inside a project whatever names it is affected; from another one its link
                // says which of the two is upstream.
                let down = !local && {
                    let ty = crate::model::qualified(w.ids[to].unwrap_or(""), &c.item.item_type);
                    (m.project.model).direction(&l.link_type, &it.item_type, &ty) == Direction::Down
                };
                let through = k == 0 || to == 0;
                if down {
                    if through {
                        upstream.push((r, entry(r, 1, &l.link_type, via)));
                    }
                } else if seen.insert((r, through)) {
                    if through {
                        hit.push(r);
                    }
                    if through && !is_changed(r) {
                        out.push((r, entry(r, 1, &l.link_type, via)));
                    }
                    queue.push_back((r, through, 1));
                }
            }
        }
    }
    while let Some((r, through, d)) = queue.pop_front() {
        let mut edges = w.neighbours(r, Direction::Down);
        edges.sort_by_key(|e| {
            let it = w.item(e.other);
            (e.other.project, &it.file, it.line)
        });
        for e in edges {
            let o = e.other;
            let through = through || o.project == 0;
            // Retired items need no review.
            if !listed.sees(o.project) || w.item(o).obsolete {
                continue;
            }
            if through {
                hit.push(o);
            }
            if !seen.insert((o, through)) {
                continue;
            }
            if through && !is_changed(o) {
                let via = name(&ws.summary_ref(r));
                out.push((o, entry(o, d + 1, &w.link(&e).link_type, via)));
            }
            queue.push_back((o, through, d + 1));
        }
    }
    let mut had: HashSet<ItemRef> = out.iter().map(|(r, _)| *r).collect();
    upstream.retain(|(r, _)| !w.item(*r).obsolete);
    hit.extend(upstream.iter().map(|(r, _)| *r));
    upstream.retain(|(r, _)| !is_changed(*r) && had.insert(*r));
    let mut reaches: Vec<Reached> = Vec::new();
    let mut counted: HashSet<ItemRef> = HashSet::new();
    for r in hit {
        let Some(p) = w.ids[r.project].filter(|_| !r.is_local() && counted.insert(r)) else {
            continue;
        };
        match reaches.iter_mut().find(|x| x.project == p) {
            Some(x) => x.items += 1,
            None => reaches.push(Reached {
                project: p.to_string(),
                items: 1,
            }),
        }
    }
    let sorted = |mut list: Vec<(ItemRef, AffectedItem)>| {
        list.sort_by(|(a, x), (b, y)| {
            (x.distance, a.project, &x.item.file, x.item.line).cmp(&(
                y.distance,
                b.project,
                &y.item.file,
                y.item.line,
            ))
        });
        list.into_iter().map(|(_, a)| a).collect()
    };
    (sorted(out), sorted(upstream), reaches)
}

// log

#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LogArgs {
    /// One item. Without: the project's items, or those in `paths`.
    #[serde(default)]
    pub item: Option<String>,
    /// Only items in these files, directories or globs. Not with `item`.
    #[serde(default)]
    pub paths: Vec<String>,
    /// At most this many commits (default 20).
    #[serde(default)]
    pub limit: Option<usize>,
    /// Commits of the history to look at (default 1000; `"all"`; 0: uncommitted only).
    #[serde(default)]
    pub depth: Option<Depth>,
    /// Only after this date (`2026-12-19`, `1 week ago`) or version.
    #[serde(default)]
    pub since: Option<String>,
    /// Go on from an earlier answer's `next`, with the same other arguments.
    #[serde(default)]
    pub next: Option<String>,
    /// With each commit, its diff (implied by the diff options).
    #[serde(default)]
    pub patch: bool,
    /// Diff only these parts; commits that changed none are left out.
    #[serde(default)]
    pub only: Vec<Part>,
    /// Diff only these fields (type, obsolete too); commits that changed none are left
    /// out.
    #[serde(default)]
    pub fields: Vec<String>,
    /// Unchanged lines around each change (default 3).
    #[serde(default)]
    pub context: Option<usize>,
    /// Ignore changes in whitespace only.
    #[serde(default)]
    pub ignore_whitespace: bool,
}

/// How far back a log looks: at most this many commits, or `all` of the history.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
pub enum Depth {
    Commits(usize),
    All(AllWord),
}

/// The word `all`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum AllWord {
    All,
}

/// How many commits a log looks at when not told.
pub const DEFAULT_DEPTH: usize = 1000;

impl std::str::FromStr for Depth {
    type Err = String;

    fn from_str(s: &str) -> std::result::Result<Depth, String> {
        if s.eq_ignore_ascii_case("all") {
            return Ok(Depth::All(AllWord::All));
        }
        match s.parse::<usize>() {
            Ok(n) => Ok(Depth::Commits(n)),
            _ => Err(format!("'{s}' is not a number of commits, nor `all`")),
        }
    }
}

impl LogArgs {
    /// The most commits to look at; `None`: all of the history.
    fn depth(&self) -> Option<usize> {
        match self.depth {
            None => Some(DEFAULT_DEPTH),
            Some(Depth::Commits(n)) => Some(n),
            Some(Depth::All(_)) => None,
        }
    }

    /// What the log is of, so that a `next` given for another log is refused.
    fn subject(&self, item: Option<&str>) -> String {
        use sha2::Digest;
        let mut key = serde_json::json!([
            item,
            self.paths,
            self.only,
            self.fields,
            self.ignore_whitespace
        ]);
        if let (Some(since), Some(key)) = (&self.since, key.as_array_mut()) {
            key.push(since.trim().into());
        }
        let h = sha2::Sha256::digest(key.to_string().as_bytes());
        h.iter().take(8).map(|b| format!("{b:02x}")).collect()
    }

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
    /// With `since`: the commit it became, whose own history is left out; its `date` is when
    /// it was committed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<Commit>,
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
    /// For the project's log: what the uncommitted changes change in the model, and in the
    /// definitions it takes from other projects, one line each
    /// (`links[satisfies].review: (none) → true`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub working_tree_model: Vec<String>,
    /// External projects whose history could not be read, and why.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    pub commits: Vec<CommitLog>,
    /// How many commits of the history were looked at for this answer.
    pub looked_at: usize,
    /// When the oldest commit looked at was made (ISO 8601): how far back the history was
    /// read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read_to: Option<String>,
    /// There is older history: pass this as `next` (with the same other arguments) to
    /// go on. Absent once the beginning of the history is reached.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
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
    /// For the project's log: what the commit changed in the model, and in the definitions
    /// it takes from other projects, one line each.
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
    pub since: Option<Commit>,
    pub item: Option<ItemSummary>,
    pub uncommitted: Option<bool>,
    pub scope: Vec<String>,
    pub working_tree: Vec<ChangedItem>,
    pub working_tree_diffs: Vec<ItemDiff>,
    pub working_tree_model: Vec<String>,
    pub notes: Vec<String>,
}

/// The end of a log: how far it read, and how to go on.
#[derive(Debug, Clone, Default)]
pub struct LogEnd {
    pub looked_at: usize,
    pub read_to: Option<String>,
    pub next: Option<String>,
}

/// What [`log_each`] hands over, in order: the start, then each commit, then the end
/// (not when `on` stopped it).
#[derive(Debug, Clone)]
pub enum LogEvent {
    Start(Box<LogStart>),
    Commit(Box<CommitLog>),
    End(LogEnd),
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
                    since: s.since,
                    uncommitted: s.uncommitted,
                    scope: s.scope,
                    working_tree: s.working_tree,
                    working_tree_diffs: s.working_tree_diffs,
                    working_tree_model: s.working_tree_model,
                    notes: s.notes,
                    commits: Vec::new(),
                    looked_at: 0,
                    read_to: None,
                    next: None,
                })
            }
            LogEvent::End(end) => {
                if let Some(r) = &mut result {
                    r.looked_at = end.looked_at;
                    r.read_to = end.read_to;
                    r.next = end.next;
                }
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
    // It would give the same `next` back: no step further.
    if matches!(args.depth, Some(Depth::Commits(0))) && args.next.is_some() {
        bail!(
            InvalidInput,
            "a depth of 0 looks at no commit, so `next` cannot read on with it: leave the depth out (`tyr log --next NEXT`), or give one above 0"
        );
    }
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
    let v = versions(model, vcs, &mut ScanCache::default(), at, &changes)?;
    Ok(item_diffs(
        ws,
        &v,
        &[id.to_string()],
        &args.selection(),
        &args.options(),
        matches!(at.1, At::WorkingTree),
        false,
    ))
}

/// The items a change of `files` touched, in `scope` (with `only`, that one alone), and with
/// diffs what it did to each. With diffs, an item counts as changed only when its diff shows
/// something.
#[allow(clippy::too_many_arguments)]
fn changed_in(
    ws: &Workspace,
    vcs: &dyn Vcs,
    args: &LogArgs,
    cache: &mut ScanCache,
    at: (At, At),
    files: &[FileChange],
    scope: &Scope,
    only: Option<&str>,
) -> Result<(Vec<ChangedItem>, Vec<ItemDiff>)> {
    let working_tree = matches!(at.1, At::WorkingTree);
    let v = versions(&ws.project().model, vcs, cache, at, files)?;
    let mut changed = classify(ws, &v, working_tree, scope, only);
    if !args.with_diffs() {
        return Ok((changed, Vec::new()));
    }
    let ids: Vec<String> = changed.iter().map(|c| c.item.id.clone()).collect();
    let found = item_diffs(
        ws,
        &v,
        &ids,
        &args.selection(),
        &args.options(),
        working_tree,
        false,
    );
    changed.retain(|c| found.iter().any(|d| d.item.id == c.item.id));
    Ok((changed, found))
}

/// Where a log stopped, as `next` gives it: opaque outside this module, and each
/// position opaque outside the version control's backend.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Next {
    /// The format's version.
    v: u8,
    /// What the log is of ([`LogArgs::subject`]).
    of: String,
    own: vcs::Position,
    /// The commit `since` became: a date such as `1 week ago` would become another later.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    after: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    ext: Vec<ExternalNext>,
    /// An item's log: the files the item was in as far as it was read, which it is followed
    /// in from there though the item moved since.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    paths: Vec<String>,
}

/// Where the log of an external project stopped, and its commits listed already though
/// read after that (in a repository shared with this project they may come out of order).
#[derive(Debug, Clone, Serialize, Deserialize)]
struct ExternalNext {
    p: String,
    at: vcs::Position,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    after: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    listed: Vec<String>,
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

fn b64_encode(bytes: &[u8]) -> String {
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, b)| n | (u32::from(*b) << (16 - 8 * i)));
        for i in 0..=chunk.len() {
            out.push(B64[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    out
}

fn b64_decode(s: &str) -> Option<Vec<u8>> {
    let vals: Vec<u32> = s
        .bytes()
        .map(|c| B64.iter().position(|&x| x == c).map(|v| v as u32))
        .collect::<Option<_>>()?;
    let mut out = Vec::new();
    for chunk in vals.chunks(4) {
        if chunk.len() == 1 {
            return None;
        }
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, v)| n | (v << (18 - 6 * i)));
        for i in 0..chunk.len() - 1 {
            out.push((n >> (16 - 8 * i) & 255) as u8);
        }
    }
    Some(out)
}

impl Next {
    fn encode(&self) -> String {
        b64_encode(serde_json::to_string(self).unwrap_or_default().as_bytes())
    }

    /// The position `next` gives for the log `of`.
    fn decode(next: &str, of: &str) -> Result<Next> {
        let n: Option<Next> = b64_decode(next.trim())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .filter(|n: &Next| n.v == 1);
        let Some(n) = n else {
            bail!(
                InvalidInput,
                "'{next}' is not a `next` that tyr log gave; run `tyr log` again without `--next`"
            );
        };
        if n.of != of {
            bail!(
                InvalidInput,
                "this `next` is for another log (another item, paths, `since` or diff options); give the same arguments as for the answer it came from, or run `tyr log` again without `--next`"
            );
        }
        Ok(n)
    }
}

fn item_log_each(
    ws: &Workspace,
    item: &str,
    args: &LogArgs,
    mut on: impl FnMut(LogEvent) -> Result<bool>,
) -> Result<()> {
    let i = ws.resolve_own(item, "show the history of")?;
    let it = ws.item(i);
    let vcs = ws.vcs()?;
    if it.raw_id.is_none() || it.id.is_empty() {
        bail!(
            InvalidInput,
            "the item has no id; run `tyr check --fix` first"
        );
    }
    let diffs = args.with_diffs();
    let of = args.subject(Some(&it.id));
    let from = args
        .next
        .as_deref()
        .map(|n| Next::decode(n, &of))
        .transpose()?;
    if let Some(from) = &from {
        // Going on: the start came with the first answer.
        if !on(LogEvent::Start(Box::new(LogStart {
            vcs: vcs.name().to_string(),
            since: None,
            item: Some(ws.summary(i)),
            uncommitted: None,
            scope: Vec::new(),
            working_tree: Vec::new(),
            working_tree_diffs: Vec::new(),
            working_tree_model: Vec::new(),
            notes: Vec::new(),
        })))? {
            return Ok(());
        }
        let (after, paths) = (from.after.clone(), from.paths.clone());
        let at = from.own.clone();
        return item_log_commits(ws, vcs.as_ref(), args, &it.id, (at, paths), after, of, on);
    }
    let since = (args.since.as_deref())
        .map(|s| since_commit(vcs.as_ref(), s))
        .transpose()?;

    let changes = vcs.changed(vcs.head(), None);
    let model = &ws.project().model;
    let (mut uncommitted, paths) = committed(model, vcs.as_ref(), it, changes.as_deref())?;
    let mut working_tree_diffs = Vec::new();
    if diffs && let Ok(changes) = changes {
        let at = (At::Rev(vcs.head()), At::WorkingTree);
        working_tree_diffs = item_diff(ws, vcs.as_ref(), args, at, changes, &it.id)?;
        // What is shown as uncommitted is what the diff shows.
        uncommitted = !working_tree_diffs.is_empty();
    }
    if !on(LogEvent::Start(Box::new(LogStart {
        vcs: vcs.name().to_string(),
        since: since.clone(),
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

    let after = since.map(|c| c.id);
    let at = vcs::Position::default();
    item_log_commits(ws, vcs.as_ref(), args, &it.id, (at, paths), after, of, on)
}

/// The commit that `since` names: the last one by that date, or the version. Which one it
/// became is part of the answer.
fn since_commit(vcs: &dyn Vcs, since: &str) -> Result<Commit> {
    let since = since.trim();
    let found = match vcs::When::read(since) {
        Some(when) => vcs.version_at(&when).map_err(|mut e| {
            if matches!(
                e.kind,
                crate::ErrorKind::NotFound | crate::ErrorKind::InvalidInput
            ) {
                e.message = format!(
                    "no version of {since}: {}; without `since` the log lists all there is",
                    e.message
                );
            }
            e
        }),
        None => vcs.show(since).map(|c| c.commit).map_err(|e| match e.kind {
            crate::ErrorKind::NotFound | crate::ErrorKind::InvalidInput => crate::err!(
                InvalidInput,
                "'{since}' is no date and no version here: give a date (`2026-12-19`, `1 week ago`, `yesterday`), or a commit, branch or tag"
            ),
            _ => e,
        }),
    }?;
    // By the date that chose it: a rebase leaves the author's behind.
    Ok(Commit {
        date: found.committed.clone(),
        ..found
    })
}

/// The commits that changed item `id` from a position and the files it is in there on, then
/// the end; `after`: only those not in that commit's own history.
#[allow(clippy::too_many_arguments)]
fn item_log_commits(
    ws: &Workspace,
    vcs: &dyn Vcs,
    args: &LogArgs,
    id: &str,
    (at, paths): (vcs::Position, Vec<String>),
    after: Option<String>,
    of: String,
    mut on: impl FnMut(LogEvent) -> Result<bool>,
) -> Result<()> {
    let model = &ws.project().model;
    let limit = args.limit.unwrap_or(20).max(1);
    let depth = args.depth();
    let mut reads = ItemReads::default();
    let mut walk = ItemWalk::from((model, vcs), &mut reads, id, paths, at, after.clone());
    let mut cache = ScanCache::default();
    let mut end = LogEnd::default();
    let mut found = 0;
    loop {
        // One more than listed tells whether the history goes on: no `next` for an empty
        // answer.
        let (own, paths) = walk.position();
        let Some(c) = walk.next()? else {
            break;
        };
        if found == limit || depth.is_some_and(|d| end.looked_at >= d) {
            let next = Next {
                v: 1,
                of,
                own: vcs::Position {
                    start: walk.position().0.start,
                    ..own
                },
                after,
                ext: Vec::new(),
                paths,
            };
            end.next = Some(next.encode());
            break;
        }
        end.looked_at += 1;
        end.read_to = Some(c.commit.date.clone());
        let mut diffs = Vec::new();
        if args.with_diffs() {
            // Both versions come from the changes' content handles.
            let at = (At::Nowhere, At::Nowhere);
            let all = Scope::default();
            cache.next_generation();
            (_, diffs) = of_the_commit(&c.sides(model, vcs)?, |files| {
                changed_in(ws, vcs, args, &mut cache, at, files, &all, Some(id))
            })?;
            // Commits that changed nothing compared are left out, and not counted as found.
            if diffs.is_empty() && args.filters() {
                continue;
            }
        }
        let entry = CommitLog {
            commit: c.commit,
            changed: Vec::new(),
            diffs,
            model: Vec::new(),
            project: None,
        };
        if !on(LogEvent::Commit(Box::new(entry)))? {
            return Ok(());
        }
        found += 1;
    }
    on(LogEvent::End(end)).map(|_| ())
}

/// The project's log, or that of `args.paths`, piece by piece (see [`log_each`]).
pub fn project_log_each(
    ws: &Workspace,
    args: &LogArgs,
    mut on: impl FnMut(LogEvent) -> Result<bool>,
) -> Result<()> {
    let model = &ws.project().model;
    let scope = Scope::resolve(ws, &args.paths)?;
    let vcs = ws.vcs()?;
    let limit = args.limit.unwrap_or(20).max(1);
    let of = args.subject(None);
    let from = args
        .next
        .as_deref()
        .map(|n| Next::decode(n, &of))
        .transpose()?;
    let since = match (&from, args.since.as_deref()) {
        (None, Some(s)) => Some(since_commit(vcs.as_ref(), s)?),
        _ => None,
    };
    let own_after = match &from {
        Some(f) => f.after.clone(),
        None => since.as_ref().map(|c| c.id.clone()),
    };
    // Every changed file of the project, not only those in scope, so that an item moved
    // into the scope from elsewhere shows as modified, as in `impact`.
    let relevant = |c: &FileChange| in_project(model, &c.path);
    let mut cache = ScanCache::default();
    let changed_in = |cache: &mut ScanCache, at: (At, At), files: &[FileChange]| {
        changed_in(ws, vcs.as_ref(), args, cache, at, files, &scope, None)
    };

    // The model's changes count for the whole project, not for some paths.
    let with_model = scope.is_all() && args.selection().everything();
    // Without a first commit there is nothing to compare the working tree with; going on
    // from an earlier answer, the uncommitted changes came with it.
    let now = if from.is_some() {
        Ok(Vec::new())
    } else {
        vcs.changed(vcs.head(), None)
    };
    let repositories = Repositories::new(vcs.as_ref());
    let (working_tree, working_tree_diffs, working_tree_model) = match now {
        Ok(changes) if from.is_some() && changes.is_empty() => Default::default(),
        Ok(changes) => {
            let at = (At::Rev(vcs.head()), At::WorkingTree);
            let model_lines = if with_model {
                let between = Between::Versions(at.0, at.1);
                model_diff(model, &repositories, between, &changes)?
            } else {
                ModelDiff::default()
            };
            let changes: Vec<FileChange> = changes.into_iter().filter(|c| relevant(c)).collect();
            let (c, d) = changed_in(&mut cache, at, &changes)?;
            (c, d, model_lines)
        }
        Err(e) if e.kind == crate::ErrorKind::NotFound => Default::default(),
        Err(e) => return Err(e),
    };
    // The external projects: their uncommitted changes now, their commits read as the log
    // reaches their dates, each through its own version control; a commit of a
    // repository both share is one entry.
    let (mut working_tree, mut working_tree_diffs) = (working_tree, working_tree_diffs);
    // A project read as it is now is said with a change it may hide more of, not on every
    // log of a model that takes from it.
    let quiet = working_tree_model.lines.is_empty();
    let (working_tree_model, mut notes) = working_tree_model.with_notes();
    if quiet {
        notes.retain(|n| !crate::model::shared::as_it_is_now(n));
    }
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
    // What this model takes is compared in the external projects' commits: in this
    // repository as each commit had both models, in another by what this model takes now
    // (the two histories cannot be matched).
    let takes = with_model && !model.taken.is_empty();
    let theirs: Vec<Repositories> = (opened.iter())
        .map(|(_, _, v)| Repositories::new(v.as_ref()))
        .collect();
    let text_now = match takes && !opened.is_empty() {
        true => crate::store::read_utf8(&model.model_path).ok().flatten(),
        false => None,
    };
    let mut externals: Vec<ExternalLog> = Vec::new();
    for ((k, project, ev), repositories_there) in opened.iter().zip(&theirs) {
        let pid = w.ids[*k].unwrap_or_default().to_string();
        // Going on: only those whose history went on, from where they stopped.
        let at = match &from {
            None => None,
            Some(f) => match f.ext.iter().find(|e| e.p == pid) {
                Some(e) => Some(e),
                None => continue,
            },
        };
        // A repository of its own was at another commit then; one that begins later is new.
        let after = match (at, &since) {
            (Some(e), _) => e.after.clone(),
            (None, None) => None,
            (None, Some(c)) if own_repository.is_some() && ev.repository() == own_repository => {
                Some(c.id.clone())
            }
            (None, Some(c)) => {
                let when = (args.since.as_deref().and_then(vcs::When::read))
                    .unwrap_or_else(|| vcs::When::of(c));
                match ev.version_at(&when) {
                    Ok(c) => Some(c.id),
                    // It begins later: all of it is new.
                    Err(e) if e.kind == crate::ErrorKind::NotFound => None,
                    Err(e) => {
                        notes.push(format!(
                            "project '{pid}': all its commits are listed, also from before: {}",
                            e.message
                        ));
                        None
                    }
                }
            }
        };
        let started = if at.is_some() {
            Ok((Vec::new(), Vec::new()))
        } else {
            external_working_tree(ws, args, *k, project, ev.as_ref())
        }
        .and_then(|wt| {
            Ok((
                wt,
                ev.history_from(&[], at.map(|a| &a.at), after.as_deref())?,
            ))
        });
        match started {
            Ok(((wt, wtd), (stream, start))) => {
                working_tree.extend(wt);
                working_tree_diffs.extend(wtd);
                let repository = ev.repository();
                let shared = own_repository.is_some() && repository == own_repository;
                let taken = match (takes, shared) {
                    (false, _) => None,
                    (true, true) => Some((&repositories, None)),
                    (true, false) => text_now.as_deref().map(|t| (repositories_there, Some(t))),
                };
                let taken = taken.map(|(repositories, text)| TakenFrom {
                    model,
                    repositories,
                    text,
                });
                externals.push(ExternalLog {
                    k: *k,
                    project,
                    vcs: ev.as_ref(),
                    pid,
                    shared,
                    repository,
                    stream: Some(stream),
                    cache: ScanCache::default(),
                    ahead: VecDeque::new(),
                    ahead_at: VecDeque::new(),
                    failed: None,
                    taken,
                    not_compared: None,
                    start,
                    after,
                    read: at.map_or(0, |a| a.at.read),
                    looked: 0,
                    read_to: None,
                    listed: Vec::new(),
                    skip: at
                        .map(|a| a.listed.iter().cloned().collect())
                        .unwrap_or_default(),
                    held: None,
                    floor: None,
                    depth: args.depth(),
                });
            }
            Err(e) => notes.push(format!(
                "project '{pid}': its commits are not listed: {}",
                e.message
            )),
        }
    }
    // What this answer said of the definitions taken: each once.
    let mut said: HashSet<String> = notes.iter().cloned().collect();
    let mut not_compared: HashSet<Option<std::path::PathBuf>> = HashSet::new();
    if !on(LogEvent::Start(Box::new(LogStart {
        vcs: vcs.name().to_string(),
        since,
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
    let (mut stream, own_start) =
        vcs.history_from(&paths, from.as_ref().map(|f| &f.own), own_after.as_deref())?;
    let own_base = from.as_ref().map_or(0, |f| f.own.read);
    let depth = args.depth();
    // This answer's commits read of this project's history, and whether the last of them
    // is still to be listed (the limit was reached by external commits before it).
    let mut own_read = 0;
    let mut own_done = false;
    let mut pending = false;
    let mut read_to: Option<String> = None;
    // While this project's history lasts, its commits count for the depth (the external
    // projects' are read along by date); after it, theirs.
    let ext_looked = |ext: &[ExternalLog]| ext.iter().map(|e| e.looked).sum::<usize>();
    let mut found = 0;
    // When the last commit read was made, to list the external commits newer than it
    // when the depth stops the log there.
    let mut own_key = None;
    'own: loop {
        if found == limit {
            break;
        }
        if depth.is_some_and(|d| own_read >= d) {
            // The external commits newer than where it stopped come before what a later
            // answer lists: here, as one long read would list them. (With clocks set days
            // wrong in a shared repository, the parts may order a commit differently.)
            let before = own_key.map(|k| (k, ""));
            while before.is_some() && found < limit {
                let Some(p) = next_external(&mut externals, ws, args, before) else {
                    break;
                };
                found += 1;
                if !on(LogEvent::Commit(Box::new(p)))? {
                    return Ok(());
                }
            }
            break;
        }
        let Some(cc) = stream.next() else {
            own_done = true;
            break;
        };
        let cc = cc?;
        own_read += 1;
        read_to = Some(cc.commit.date.clone());
        own_key = Some(date_key(&cc.commit.committed));
        // Both versions come from the changes' content handles.
        let at = (At::Nowhere, At::Nowhere);
        let of_model = if with_model && model_file_in(model, &cc.files).is_some() {
            of_every_side(1 + cc.other_sides.len(), |side| {
                let files = side
                    .checked_sub(1)
                    .map_or(&cc.files, |s| &cc.other_sides[s]);
                let between = Between::Commit(&cc.commit.id, side);
                model_diff(model, &repositories, between, files)
            })?
        } else {
            ModelDiff::default()
        };
        if let Some((version, why)) = of_model.failed
            && not_compared.insert(own_repository.clone())
        {
            let n = not_compared_note(&version, &cc.commit, None, &why);
            if !on(LogEvent::Note(n))? {
                return Ok(());
            }
        }
        let model_lines = of_model.lines;
        let mut sides = vec![cc.files];
        sides.extend(cc.other_sides);
        for files in &mut sides {
            files.retain(relevant);
        }
        let in_scope = |c: &FileChange| scope.contains(&c.path);
        if model_lines.is_empty() && !sides.iter().flatten().any(in_scope) {
            continue;
        }
        cache.next_generation();
        let (changed, diffs) = of_the_commit(&sides, |f| changed_in(&mut cache, at, f))?;
        if changed.is_empty() && model_lines.is_empty() {
            continue;
        }
        // External commits newer than this one come first; this one itself is merged.
        let key = date_key(&cc.commit.committed);
        let before = Some((key, cc.commit.id.as_str()));
        while let Some(p) = next_external(&mut externals, ws, args, before) {
            found += 1;
            if !on(LogEvent::Commit(Box::new(p)))? {
                return Ok(());
            }
            if found == limit {
                pending = true;
                break 'own;
            }
        }
        let mut listed = CommitLog {
            commit: cc.commit,
            changed,
            diffs,
            model: model_lines,
            project: None,
        };
        same_external(
            &mut externals,
            ws,
            args,
            (&own_repository, None),
            &mut listed,
        );
        let of_externals = external_notes(&mut externals, &mut not_compared);
        for n in of_model.notes.into_iter().chain(of_externals) {
            if said.insert(n.clone()) && !on(LogEvent::Note(n))? {
                return Ok(());
            }
        }
        if !on(LogEvent::Commit(Box::new(listed)))? {
            return Ok(());
        }
        found += 1;
    }
    // Stopped right at its beginning: no `next` for an empty answer. Only git's own
    // listing is read for this; the commit is not looked at.
    if !own_done && !pending && stream.next().is_none() {
        own_done = true;
    }
    drop(stream);
    // This project's history read to its beginning: the external projects' older commits.
    let ext_before = ext_looked(&externals);
    let looked = |ext: &[ExternalLog]| own_read + ext_looked(ext) - ext_before;
    if own_done {
        while found < limit && depth.is_none_or(|d| looked(&externals) < d) {
            let Some(p) = next_external(&mut externals, ws, args, None) else {
                break;
            };
            found += 1;
            if !on(LogEvent::Commit(Box::new(p)))? {
                return Ok(());
            }
        }
    }
    for n in external_notes(&mut externals, &mut not_compared) {
        if !on(LogEvent::Note(n))? {
            return Ok(());
        }
    }
    if read_to.is_none() {
        read_to = externals.iter().filter_map(|e| e.read_to.clone()).min();
    }
    let ext: Vec<ExternalNext> = externals
        .iter()
        .filter(|e| e.goes_on())
        .map(ExternalLog::next)
        .collect();
    let next = (!own_done || !ext.is_empty()).then(|| {
        Next {
            v: 1,
            of,
            own: vcs::Position {
                start: own_start,
                read: own_base + own_read - usize::from(pending),
            },
            after: own_after,
            ext,
            paths: Vec::new(),
        }
        .encode()
    });
    on(LogEvent::End(LogEnd {
        looked_at: looked(&externals),
        read_to,
        next,
    }))
    .map(|_| ())
}

/// What a commit changed in items (`changed`, with their diffs), from its files against each
/// version before it (`sides`, more than one for a merge). A merge changed the items that
/// differ from every one of these: what only one side did shows in that side's commits. It
/// is shown against the first, or for an item that one lacks, against one that has it.
fn of_the_commit(
    sides: &[Vec<FileChange>],
    mut changed: impl FnMut(&[FileChange]) -> Result<(Vec<ChangedItem>, Vec<ItemDiff>)>,
) -> Result<(Vec<ChangedItem>, Vec<ItemDiff>)> {
    // The fewest files first: mostly they alone tell that the merge changed nothing itself.
    let mut order: Vec<usize> = (0..sides.len()).collect();
    order.sort_by_key(|&k| sides[k].len());
    let mut found: Vec<(usize, Vec<ChangedItem>, Vec<ItemDiff>)> = Vec::new();
    for k in order {
        let (mut items, diffs) = changed(&sides[k])?;
        if let Some((_, before, _)) = found.last() {
            items.retain(|c| before.iter().any(|b| b.item.id == c.item.id));
        }
        if items.is_empty() {
            return Ok((Vec::new(), Vec::new()));
        }
        found.push((k, items, diffs));
    }
    // The last has the items that all have.
    let own: HashSet<String> = (found.last().iter())
        .flat_map(|(_, items, _)| items.iter().map(|c| c.item.id.clone()))
        .collect();
    found.sort_by_key(|(k, ..)| *k);
    let (mut items, mut diffs) = (Vec::new(), Vec::new());
    for c in found.first().map_or(&[][..], |f| &f.1) {
        if !own.contains(&c.item.id) {
            continue;
        }
        let (c, of) = (found.iter())
            .find_map(|(_, items, diffs)| {
                let c = items.iter().find(|o| o.item.id == c.item.id)?;
                (c.change != Change::Added).then_some((c, diffs))
            })
            .unwrap_or((c, &found[0].2));
        items.push(c.clone());
        diffs.extend(of.iter().filter(|d| d.item.id == c.item.id).cloned());
    }
    Ok((items, diffs))
}

/// That the definitions the model takes are not compared at `version`, of commit `c` or the
/// one before it (`project`'s, in a repository of its own).
fn not_compared_note(version: &str, c: &Commit, project: Option<&str>, why: &str) -> String {
    let date = &c.date[..c.date.len().min(10)];
    match project {
        None => format!(
            "the definitions the model takes are not compared at {version} ({date}), nor maybe at older commits: its model does not load there: {why}"
        ),
        Some(p) => format!(
            "the definitions the model takes now are not compared at {version} ({date}) of project '{p}', nor maybe at older commits: {why}"
        ),
    }
}

/// What the external projects' histories have to say, each thing once: one that could not
/// be read further, and a commit where the definitions taken could not be compared (once
/// for each repository, in `said`).
fn external_notes(
    externals: &mut [ExternalLog],
    said: &mut HashSet<Option<std::path::PathBuf>>,
) -> Vec<String> {
    let mut out = Vec::new();
    for e in externals {
        out.extend(e.failed.take());
        if let Some(n) = e.not_compared.take()
            && said.insert(e.repository.clone())
        {
            out.push(n);
        }
    }
    out
}

/// An external project's commits that changed its items, or a definition this project takes
/// from it, read from its history as the log reaches them.
struct ExternalLog<'a> {
    k: usize,
    project: &'a crate::scan::Project,
    vcs: &'a dyn Vcs,
    pid: String,
    /// Whether its repository is this project's: its commits are this project's too, and
    /// come in the same order.
    shared: bool,
    /// Its repository, when it can be told.
    repository: Option<std::path::PathBuf>,
    /// `None` once read to the end, or when it could not be read further.
    stream: Option<vcs::CommitStream<'a>>,
    cache: ScanCache,
    /// Its commits read but not yet listed, newest first.
    ahead: VecDeque<CommitLog>,
    /// Where each of `ahead` is in its history (as `read` counts).
    ahead_at: VecDeque<usize>,
    /// Why its history could not be read further, to say once.
    failed: Option<String>,
    /// How its commits that changed its model are compared, when the log lists changes of
    /// the model and this project's takes something; and why one could not be, to say.
    taken: Option<TakenFrom<'a>>,
    not_compared: Option<String>,
    /// Where its reading started, and how many of its commits it read in all (earlier
    /// answers included); `after`: without this commit's own history.
    start: String,
    after: Option<String>,
    read: usize,
    /// Its commits read for this answer, and when the last of them was made.
    looked: usize,
    read_to: Option<String>,
    /// Its commits listed already, with where they are in its history.
    listed: Vec<(usize, String)>,
    /// Commits an earlier answer listed though read after where it stopped.
    skip: HashSet<String>,
    /// Its next commit, older than `floor`: not read yet, left for when the log gets
    /// there.
    held: Option<vcs::CommitChanges>,
    /// How old a commit may be and still be read now (the log's place less
    /// [`CLOCK_SKEW`]), and, after this project's history, how many of its commits this
    /// answer may read.
    floor: Option<i64>,
    depth: Option<usize>,
}

impl ExternalLog<'_> {
    /// Read its next commit that changed its items or what is taken from it into [`ExternalLog::ahead`]; false at
    /// the end of its history, at its `floor` or `depth`, or when it cannot be read (said
    /// in `failed`).
    fn read_one(&mut self, ws: &Workspace, args: &LogArgs) -> bool {
        match self.next_commit(ws, args) {
            Ok(Some(c)) => {
                self.ahead.push_back(c);
                self.ahead_at.push_back(self.read);
                true
            }
            Ok(None) => false,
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
        loop {
            // Read along this project's history, the floor bounds it; after, the depth.
            let deep = self.floor.is_none() && self.depth.is_some_and(|d| self.looked >= d);
            if self.stream.is_none() || deep {
                return Ok(None);
            }
            let cc = match self.held.take() {
                Some(cc) => cc,
                None => match self.stream.as_mut().and_then(Iterator::next) {
                    Some(cc) => cc?,
                    None => {
                        self.stream = None;
                        return Ok(None);
                    }
                },
            };
            // Older than where the log is: read when it gets there, or by a later answer.
            if self
                .floor
                .is_some_and(|f| date_key(&cc.commit.committed) < f)
            {
                self.held = Some(cc);
                return Ok(None);
            }
            self.read += 1;
            self.looked += 1;
            self.read_to = Some(cc.commit.date.clone());
            if self.skip.remove(&cc.commit.id) {
                self.listed.push((self.read, cc.commit.id));
                continue;
            }
            let model = self.taken_changes(&cc);
            let mut sides = vec![cc.files];
            sides.extend(cc.other_sides);
            for files in &mut sides {
                files.retain(|c| in_project(&self.project.model, &c.path));
            }
            if sides[0].is_empty() && model.is_empty() {
                continue;
            }
            self.cache.next_generation();
            let (changed, diffs) = of_the_commit(&sides, |files| {
                external_changed_in(
                    ws,
                    args,
                    (self.k, self.project, self.vcs),
                    &mut self.cache,
                    (At::Nowhere, At::Nowhere),
                    files,
                )
            })?;
            if changed.is_empty() && model.is_empty() {
                continue;
            }
            return Ok(Some(CommitLog {
                commit: cc.commit,
                changed,
                diffs,
                model,
                project: (!self.shared).then(|| self.pid.clone()),
            }));
        }
    }

    /// What commit `cc` changed in the definitions this project takes: compared only when it
    /// touched the external project's model file. A comparison that fails is kept to say in
    /// `not_compared`; it does not end the reading.
    fn taken_changes(&mut self, cc: &vcs::CommitChanges) -> Vec<String> {
        let Some(taken) = &self.taken else {
            return Vec::new();
        };
        let Some(file) = model_file_in(&self.project.model, &cc.files) else {
            return Vec::new();
        };
        // The beginning of a history of its own: nothing before it to compare with.
        if !self.shared && file.status == FileStatus::Added {
            return Vec::new();
        }
        // The readers' notes are left out: they are about other projects, read alike at
        // both versions.
        let changed = of_every_side(1 + cc.other_sides.len(), |side| {
            taken.changed_by(&cc.commit.id, side)
        });
        let (version, why) = match changed {
            Ok(d) => match d.failed {
                None => return d.lines,
                Some(f) => f,
            },
            Err(e) => (commit_name(&cc.commit.id), e.message),
        };
        if self.not_compared.is_none() {
            let project = (!self.shared).then_some(self.pid.as_str());
            self.not_compared = Some(not_compared_note(&version, &cc.commit, project, &why));
        }
        Vec::new()
    }

    /// Take its commit `i` of those not yet listed, to list it.
    fn take(&mut self, i: usize) -> Option<CommitLog> {
        let c = self.ahead.remove(i)?;
        if let Some(at) = self.ahead_at.remove(i) {
            self.listed.push((at, c.commit.id.clone()));
        }
        Some(c)
    }

    /// Whether it has commits left to list: read ahead, or older ones.
    fn goes_on(&self) -> bool {
        self.stream.is_some() || !self.ahead.is_empty()
    }

    /// Where a later answer goes on: before the first commit read but not listed.
    fn next(&self) -> ExternalNext {
        let at = self.ahead_at.front().map_or(self.read, |a| a - 1);
        ExternalNext {
            p: self.pid.clone(),
            at: vcs::Position {
                start: self.start.clone(),
                read: at,
            },
            after: self.after.clone(),
            listed: (self.listed.iter())
                .filter(|(i, _)| *i > at)
                .map(|(_, id)| id.clone())
                .chain(self.skip.iter().cloned())
                .collect(),
        }
    }

    /// Have its next commit read, if any.
    fn fill(&mut self, ws: &Workspace, args: &LogArgs) {
        if self.ahead.is_empty() {
            self.read_one(ws, args);
        }
    }

    /// Where commit `id` (made at `key`) is among its commits not yet listed, up to the
    /// first that is a week older than it: in a shared repository, the commits
    /// before it come before it in the log whatever their dates say (a clock set wrong).
    /// How far it reads does not depend on how many commits are asked for, so that a log
    /// read in parts lists what it lists in one.
    fn position(&mut self, ws: &Workspace, args: &LogArgs, id: &str, key: i64) -> Option<usize> {
        // Looked at in order, whatever earlier calls read ahead: the answer depends only
        // on the commits, not on what was read before.
        for i in 0..READ_AHEAD {
            if i == self.ahead.len() && !self.read_one(ws, args) {
                return None;
            }
            let c = &self.ahead[i];
            if c.commit.id == id {
                return Some(i);
            }
            if date_key(&c.commit.committed) < key - CLOCK_SKEW {
                return None;
            }
        }
        None
    }
}

/// The most commits of an external project read ahead to find one of a shared repository.
const READ_AHEAD: usize = 1000;

/// How much older than a commit one read ahead may be and still come before it.
const CLOCK_SKEW: i64 = 7 * 24 * 3600;

/// The next external commit to list, its entries of every external project merged; with
/// `before` (this project's next commit's date and id), only one that comes before that
/// commit: newer, or before it in a shared repository's order.
fn next_external(
    externals: &mut [ExternalLog],
    ws: &Workspace,
    args: &LogArgs,
    before: Option<(i64, &str)>,
) -> Option<CommitLog> {
    let mut first = None;
    for (i, e) in externals.iter_mut().enumerate() {
        e.floor = before.map(|(key, _)| key - CLOCK_SKEW);
        e.fill(ws, args);
        let Some(date) = e.ahead.front().map(|c| date_key(&c.commit.committed)) else {
            continue;
        };
        let comes_first = match before {
            None => true,
            Some((key, id)) => {
                let at = if e.shared {
                    e.position(ws, args, id, key)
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
    let from = first?.0;
    let mut c = externals[from].take(0)?;
    let repository = externals[from].repository.clone();
    same_external(externals, ws, args, (&repository, Some(from)), &mut c);
    Some(c)
}

/// Add to `listed` what the external projects' entries for the same commit changed, taken
/// from those not yet listed: a commit of a repository they share with this project, or
/// with each other. `listed` is of `repository`, and of external `from` unless it is this
/// project's. The same line about the model found through two projects is there once.
fn same_external(
    externals: &mut [ExternalLog],
    ws: &Workspace,
    args: &LogArgs,
    (repository, from): (&Option<std::path::PathBuf>, Option<usize>),
    listed: &mut CommitLog,
) {
    let key = date_key(&listed.commit.committed);
    for (i, e) in externals.iter_mut().enumerate() {
        if from == Some(i) {
            continue;
        }
        e.floor = Some(key - CLOCK_SKEW);
        e.fill(ws, args);
        // Of one repository, it may be behind commits that this one's project does not have.
        let at = if repository.is_some() && e.repository == *repository {
            e.position(ws, args, &listed.commit.id, key)
        } else {
            (e.ahead.front())
                .filter(|c| c.commit.id == listed.commit.id)
                .map(|_| 0)
        };
        if let Some(c) = at.and_then(|i| e.take(i)) {
            listed.changed.extend(c.changed);
            listed.diffs.extend(c.diffs);
            for l in c.model {
                if !listed.model.contains(&l) {
                    listed.model.push(l);
                }
            }
        }
    }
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
    let v = versions(&project.model, vcs, cache, at, files)?;
    let mut changed = classify_external(ws, k, project, &v, working_tree);
    if !args.with_diffs() {
        return Ok((changed, Vec::new()));
    }
    let pid = ws.snapshot().world().ids[k].unwrap_or_default().to_string();
    let found =
        super::diff::external_item_diffs(ws, project, &pid, &v, &args.selection(), &args.options());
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

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="9e3b6f28-41d7-4c05-a8e2-7f1c5d0b3a96" type="unittest">
    /// A `next` comes back as it was given, whatever the bytes (base64url without
    /// padding), and is refused when malformed, of another format version, or for
    /// another log.
    /// <tyr-link type="verifies" target="7812c71b-bf8a-4ef0-aa2d-f39ada53e196"></tyr-link>
    /// </tyr-item>
    #[test]
    fn next_round_trips_and_is_checked() {
        for n in 0..=64u8 {
            let bytes: Vec<u8> = (0..n).map(|i| i.wrapping_mul(37) ^ n).collect();
            let s = b64_encode(&bytes);
            assert!(!s.contains(['=', '+', '/']), "{s}");
            assert_eq!(b64_decode(&s), Some(bytes));
        }
        assert_eq!(b64_decode("A"), None);
        assert_eq!(b64_decode("ab=c"), None);
        let next = Next {
            v: 1,
            of: "abc".into(),
            own: vcs::Position {
                start: "f".repeat(40),
                read: 7,
            },
            after: None,
            ext: vec![ExternalNext {
                p: "lib".into(),
                at: vcs::Position {
                    start: "e".repeat(40),
                    read: 3,
                },
                after: None,
                listed: vec!["d".repeat(40)],
            }],
            paths: vec!["reqs/a.md".into()],
        };
        let back = Next::decode(&next.encode(), "abc").unwrap();
        assert_eq!((back.own.read, back.ext[0].at.read), (7, 3));
        assert_eq!(back.ext[0].listed, next.ext[0].listed);
        assert_eq!(back.paths, ["reqs/a.md"]);
        let e = Next::decode(&next.encode(), "xyz").unwrap_err();
        assert!(e.message.contains("another log"), "{}", e.message);
        for bad in ["nonsense!", "", &b64_encode(b"{\"v\":2}")] {
            let e = Next::decode(bad, "abc").unwrap_err();
            assert_eq!(e.kind, crate::ErrorKind::InvalidInput);
            assert!(e.message.contains("without `--next`"), "{}", e.message);
        }
        let mut v2 = next;
        v2.v = 2;
        assert!(Next::decode(&v2.encode(), "abc").is_err());
    }

    const MODEL: &str = concat!(
        "vcs: git\n",
        "items:\n",
        "  - name: req\n",
        "    fields:\n",
        "      - {name: key, type: string, unique: true}\n",
        "links:\n",
        "  - name: refines\n",
    );

    fn id(n: usize) -> String {
        format!("{n:08x}-0000-4000-8000-000000000000")
    }

    /// <tyr-item id="b82a2aef-420c-4c98-87e0-abbd8781a325" type="unittest">
    /// An item's lines are those from its opening tag to its closing tag, each with its
    /// line end, for the first item and one on the last line, after a byte order mark, with
    /// CRLF, with and without a line end at the file's end, for two items on one line (each
    /// the whole line), and with a lone carriage return, which ends no line; the same lines
    /// as counted from the top of the file.
    /// <tyr-link type="verifies" target="0ee3eb32-e0b0-4c3c-b0d1-1bc843dccabb"></tyr-link>
    /// </tyr-item>
    #[test]
    fn an_items_lines_are_cut_from_its_file() {
        let d = tempfile::tempdir().unwrap();
        let model = Model::from_str(MODEL, d.path(), &d.path().join("tyr-model.yaml")).unwrap();
        let open = |n| format!("<tyr-item id=\"{}\" type=\"req\">", id(n));
        let (a, b) = (open(1), open(2));
        let end = "</tyr-item>";
        let cases: [(&str, String, Vec<Vec<String>>); 8] = [
            (
                "first and last, a line end at the end",
                format!("{a}\nOne.\n{end}\n\nWords.\n\n{b}\nTwo.\n{end}\n"),
                vec![
                    vec![format!("{a}\n"), "One.\n".into(), format!("{end}\n")],
                    vec![format!("{b}\n"), "Two.\n".into(), format!("{end}\n")],
                ],
            ),
            (
                "no line end at the end",
                format!("# Doc\n\n{b}\nTwo.\n{end}"),
                vec![vec![format!("{b}\n"), "Two.\n".into(), end.into()]],
            ),
            (
                "whole on the last line, no line end",
                format!("# Doc\n\n{a}One.{end}"),
                vec![vec![format!("{a}One.{end}")]],
            ),
            (
                "CRLF",
                format!("# Doc\r\n\r\n{a}\r\nOne.\r\n{end}\r\nWords.\r\n"),
                vec![vec![
                    format!("{a}\r\n"),
                    "One.\r\n".into(),
                    format!("{end}\r\n"),
                ]],
            ),
            (
                "a byte order mark",
                format!("\u{feff}{a}\nOne.\n{end}\n{b}\nTwo.\n{end}\n"),
                vec![
                    vec![
                        format!("\u{feff}{a}\n"),
                        "One.\n".into(),
                        format!("{end}\n"),
                    ],
                    vec![format!("{b}\n"), "Two.\n".into(), format!("{end}\n")],
                ],
            ),
            (
                "lone carriage returns",
                format!("Some\rwords.\n{a}\nOne\ror two.\n{end}\r\nWords.\r"),
                vec![vec![
                    format!("{a}\n"),
                    "One\ror two.\n".into(),
                    format!("{end}\r\n"),
                ]],
            ),
            (
                "two items on one line",
                format!("# Doc\n\n{a}One.{end} and {b}Two.{end}\nWords.\n"),
                vec![vec![format!("{a}One.{end} and {b}Two.{end}\n")]; 2],
            ),
            (
                "one item ends on the line the next starts on",
                format!("{a}\nOne.\n{end}{b}\nTwo.\n{end}\n"),
                vec![
                    vec![format!("{a}\n"), "One.\n".into(), format!("{end}{b}\n")],
                    vec![format!("{end}{b}\n"), "Two.\n".into(), format!("{end}\n")],
                ],
            ),
        ];
        for (what, text, lines) in cases {
            let v = scan_version(&model, "r.md", text);
            assert_eq!(v.items.len(), lines.len(), "{what}");
            for (it, lines) in v.items.iter().zip(lines) {
                assert_eq!(item_lines(&v, it).collect::<Vec<_>>(), lines, "{what}");
                let counted = (v.text.split_inclusive('\n'))
                    .skip(it.line - 1)
                    .take(it.end_line - it.line + 1);
                assert!(item_lines(&v, it).eq(counted), "{what}");
            }
        }
    }

    /// <tyr-item id="adf13b85-c298-42cd-8370-09e2d5f953aa" type="unittest">
    /// For four times as many items in one file, `log`, `diff` and `impact` of commits that
    /// change one item in ten, add one and remove one take less than six times as many
    /// steps (lines read to compare the items, items looked at to tell the text outside
    /// them) and allocate less than six times as often (quadratic: sixteen times). Both are
    /// counted, not timed, so the machine's load does not matter.
    /// <tyr-link type="verifies" target="0ee3eb32-e0b0-4c3c-b0d1-1bc843dccabb"></tyr-link>
    /// </tyr-item>
    #[test]
    fn history_of_a_long_file_grows_linearly() {
        use crate::api::diff::{DiffArgs, diff};
        use crate::vcs::testing::{commit_all, git, has_git};
        if !has_git() {
            return;
        }
        let text = |items: usize, version: usize| -> String {
            // The last item is another one in each version.
            (0..items)
                .chain([items + version])
                .map(|n| {
                    let v = if n % 10 == 0 && n < items { version } else { 0 };
                    format!(
                        "<tyr-item id=\"{}\" type=\"req\" key=\"R-{n}\">\n\n### Thing {n}\n\nIt does thing {v}.\n\n</tyr-item>\n\n",
                        id(n + 1)
                    )
                })
                .collect()
        };
        // The steps and the allocations of `log`, `diff` and `impact`.
        let work = |items: usize| -> [(&str, u64, u64); 3] {
            let tmp = tempfile::tempdir().unwrap();
            let dir = tmp.path();
            git(dir, &["init", "-q"]);
            let file = |v| ("r.md".to_string(), text(items, v));
            let model = ("tyr-model.yaml".to_string(), MODEL.to_string());
            commit_all(
                dir,
                &[
                    ("First".to_string(), vec![model, file(0)]),
                    ("Second".to_string(), vec![file(1)]),
                    ("Third".to_string(), vec![file(2)]),
                ],
            );
            let ws = Workspace::open(dir, crate::api::Access::ReadOnly).unwrap();
            let base = || Some("HEAD~1".to_string());
            let count = |name, f: &dyn Fn() -> usize| {
                let ((changed, allocations), steps) =
                    crate::growth::steps(|| crate::alloc_count::allocations(f));
                // Those reworded, the one added and the one removed.
                assert_eq!(changed, items / 10 + 2, "{name}");
                (name, steps, allocations)
            };
            [
                count("log", &|| {
                    let r = log(&ws, &LogArgs::default()).unwrap();
                    assert_eq!(r.commits.len(), 3);
                    r.commits[0].changed.len()
                }),
                count("diff", &|| {
                    let args = DiffArgs {
                        base: base(),
                        ..Default::default()
                    };
                    diff(&ws, &args).unwrap().items.len()
                }),
                count("impact", &|| {
                    let args = ImpactArgs {
                        base: base(),
                        ..Default::default()
                    };
                    impact(&ws, &args).unwrap().changed.len()
                }),
            ]
        };
        let (small, large) = (work(100), work(400));
        for ((name, steps, allocations), (_, more_steps, more_allocations)) in
            small.into_iter().zip(large)
        {
            let what = format!(
                "{name}: steps {steps}, {more_steps}; allocations {allocations}, {more_allocations}"
            );
            eprintln!("{what}");
            assert!(steps >= 100, "{what}");
            assert!(more_steps < 6 * steps, "{what}");
            assert!(more_allocations < 6 * allocations, "{what}");
        }
    }
}
