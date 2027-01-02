//! `tyr impact` and `tyr log`: what a change affects, and an item's history. Both need the
//! model's version control (see [`crate::vcs`]) and fail clearly without it.

use std::cell::OnceCell;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::rc::Rc;

use serde::{Deserialize, Serialize};

use super::became::Became;
use super::diff::{
    ItemChange, ItemDiff, Part, Selection, check_fields, item_diffs, models_compared,
    of_these_parts,
};
use super::from_text::{Found, Prose};
use super::merge::NotKept;
use super::scope::Scope;
use super::version::{Changes, changes};
use super::{ItemSummary, Workspace};
use crate::diff::Options;
use crate::graph::{ItemRef, World};
use crate::model::shared::Repositories;
use crate::model::{Direction, MODEL_NAMES, Model};
use crate::scan::{Document, Item, line_starts, scan_text, typed_fields};
use crate::users::Listed;
use crate::vcs::{self, Commit, FileChange, FileStatus, Vcs};
use crate::{Result, bail};

pub(super) mod document;
mod gone;
mod item;
mod model;
mod next;
pub mod outside;
pub(super) mod pair;
mod reach;
mod recorded;
mod then;
mod whose;
pub use document::{Derived, DocumentChange, document_name};
use item::Place;
pub(super) use item::{ItemReads, ItemWalk};
#[cfg(test)]
pub(super) use model::take_models;
pub(super) use model::{Between, ModelDiff, model_diff};
use model::{PastModels, TakenFrom, commit_name, model_file_in, of_every_side};
use next::{ExternalNext, Next};
pub use outside::Outside;
use pair::Untouched;
use reach::{Reach, affected, refers};
pub use reach::{also_changed, also_changed_line, below_heading, modified_words, review_mark};
pub use recorded::ReviewedIn;
pub(super) use recorded::{Mark, Recorded, marks_before, recorded};
pub(super) use then::{Ends, Given, Names};
pub use whose::whose;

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
    #[serde(default, deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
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
    /// Only the review fingerprints of its links changed (`tyr review`), and none of them went:
    /// in the same file, its lines are the same once their `reviewed="…"` are left out. It
    /// affects nothing downstream.
    Reviewed,
}

impl Change {
    /// As JSON has it.
    pub fn word(self) -> &'static str {
        match self {
            Change::Added => "added",
            Change::Modified => "modified",
            Change::Removed => "removed",
            Change::Reviewed => "reviewed",
        }
    }

    /// The groups both UIs show `impact`'s changed items in, each with its heading.
    pub const GROUPS: [(Change, Option<Became>, &str); 6] = [
        (Change::Modified, Some(Became::NowObsolete), "Now obsolete"),
        (Change::Modified, Some(Became::InForce), "In force again"),
        (Change::Modified, None, "Modified"),
        (Change::Added, None, "Added"),
        (Change::Removed, None, "Removed"),
        (Change::Reviewed, None, "Reviewed"),
    ];
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct ChangedItem {
    pub change: Change,
    /// Of a modified item: whether it was made obsolete, or put in force again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub became: Option<Became>,
    /// The item, or a document whose own fields changed (type `tyr-doc`, its path as key);
    /// `item.project` names an external project's.
    pub item: ItemSummary,
    /// False when only fields marked `suspect: false`, or the way the item is written,
    /// changed: what a reviewer saw is the same, so nothing downstream counts as affected.
    /// False for a document, which no link points to.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub affects: bool,
    /// In `impact`, of a modified item, and of a modified document: what changed in it,
    /// `fields`, `links`, `review removed` (a link has no longer the review it had), `text`,
    /// `file`; none of them when only the way it is written did. In `log` only `review removed`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<String>,
    /// In `impact`, with `became`: that `parts` has `fields` for others too, not for `obsolete`
    /// alone.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub other_fields: bool,
    /// Added: its text stood as prose in the same file before (made from the text).
    /// Removed: its text stays there as prose (turned back into text).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prose: Option<Prose>,
    /// In `impact`: `suspect` or `unreviewed` when the item also lies downstream of another
    /// changed one and its link there waits for a review at the head.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<String>,
    #[serde(flatten)]
    pub document: DocumentChange,
}

fn yes() -> bool {
    true
}

fn is_yes(b: &bool) -> bool {
    *b
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

impl ChangedItem {
    /// Whether it is a document whose own fields changed, not an item.
    pub fn is_document(&self) -> bool {
        document::is_document(&self.item)
    }

    /// Its place among what `impact` lists: what a reader must look at first.
    fn order(&self) -> usize {
        match (self.became, self.change) {
            (Some(Became::NowObsolete), _) => 0,
            (Some(Became::InForce), _) => 1,
            (_, Change::Modified) if self.is_document() => 3,
            (_, Change::Modified) if !self.affects => 6,
            (_, Change::Modified) if self.parts.iter().any(|p| p == "text") => 2,
            (_, Change::Modified) => 3,
            (_, Change::Added) => 4,
            (_, Change::Removed) => 5,
            (_, Change::Reviewed) => 7,
        }
    }

    /// What changed in a modified item, in every front end ([`modified_words`]).
    pub fn words(&self) -> String {
        match self.change {
            Change::Modified if !self.is_document() => {
                modified_words(&self.parts, self.affects, self.became, self.other_fields)
            }
            _ => String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct AffectedItem {
    pub item: ItemSummary,
    /// Links from the nearest changed item (1: linked to it directly).
    pub distance: usize,
    /// The link type of the link named: of those a change reaches the item by, one that waits
    /// for a review, however far that way is, else the nearest.
    pub link: String,
    /// The item at the other end of that link: its key, else its short id, `PROJECT:KEY` for one of
    /// another project.
    pub via: String,
    /// `suspect` or `unreviewed` when that link waits for a review at the head, as `trace` says it;
    /// absent for a link type without `review: true`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<String>,
    /// True when that link leads to an item that changed and was reviewed since: its
    /// fingerprint is the item's at the head, and not the one the base version has. Absent
    /// when nobody reviewed it, such as after a change that was undone.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reviewed: bool,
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
    /// Changed items: those now obsolete or in force again first, then modified ones, those with another text before the others, then
    /// added, removed, modified ones that affect nothing, and reviewed ones. Of each kind
    /// this project's, then those of the projects its model lists (each compared in its own
    /// repository, with the same revisions).
    pub changed: Vec<ChangedItem>,
    /// Files with items or events that changed in no item; absent when none did. What it means
    /// for the items is not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outside: Option<Outside>,
    /// When the model changed between the two versions, in what `diff` lists as `model`: that it
    /// did, with the command that says how.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_changed: Option<String>,
    /// Items at a test function (`test_function: true` of their type) whose code below changed
    /// and who did not: nothing of it is suspect, and nobody is asked to review it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub test_code_changed: Vec<ItemSummary>,
    /// When nothing changed: the command that answers what a change not yet made would reach.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Items downstream of the changed ones (and items linking to removed ones), nearest
    /// first: this project's, and those of the projects its model lists that are reached
    /// through this one's (`item.project`). An item that was only reviewed is among them;
    /// one that changed itself, in a way that affects others, is only counted
    /// (`also_changed`).
    pub affected: Vec<AffectedItem>,
    /// How many more items downstream changed themselves: they are in `changed`.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub also_changed: usize,
    /// Upstream items with a link of their own down to a changed item of another project
    /// (`allocates`), between this project and one it lists.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub upstream: Vec<AffectedItem>,
    /// What names a modified item with a reference (`<tyr-ref>`) in this project's text and is
    /// in neither list above: what it says may rest on the old wording. Not affected, and
    /// nothing waits for a review by it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refers: Vec<Refers>,
    /// The other projects reached, nearest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reaches: Vec<Reached>,
    /// Listed projects whose changes, or whose affected items, could not be read, and why.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

/// The line of every front end on `tests` whose code changed and whose item did not; `None`
/// without one.
pub fn test_code_words(tests: &[&str]) -> Option<String> {
    const NAMED: usize = 5;
    let named = &tests[..tests.len().min(NAMED)];
    let more = match tests.len() - named.len() {
        0 => String::new(),
        n => format!(" and {n} more"),
    };
    let (n, items) = match tests.len() {
        0 => return None,
        1 => ("1 test".to_string(), "its item"),
        n => (format!("{n} tests"), "their items"),
    };
    let named = named.join(", ");
    Some(format!(
        "The code below {n} changed, {items} did not: {named}{more}"
    ))
}

impl ImpactResult {
    /// What changed beside the items, a line each: the model, the files, and the tests whose
    /// code did.
    pub fn beside(&self) -> Vec<String> {
        let files = self.outside.as_ref().and_then(Outside::line);
        let tests: Vec<&str> = (self.test_code_changed.iter())
            .map(|i| i.key.as_deref().unwrap_or(&i.short_id))
            .collect();
        (self.model_changed.clone().into_iter().chain(files))
            .chain(test_code_words(&tests))
            .collect()
    }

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

/// An item, or a line of a document's text outside items, that refers to modified items.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct Refers {
    /// The item the reference is written in; absent for a document's text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<ItemSummary>,
    /// Where the first reference is.
    pub file: String,
    pub line: usize,
    /// The modified items it names, as `via` names one.
    pub to: Vec<String>,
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
    let mut folders = rel.split('/').rev().skip(1).collect::<Vec<_>>();
    folders.reverse();
    let nested = folders.into_iter().any(|p| {
        dir.push(p);
        (MODEL_NAMES.iter()).any(|n| crate::store::is_file(&dir.join(n)))
    });
    !nested && may_be_in_project(model, rel)
}

/// [`in_project`] of a version: without a look at which directories are projects now.
pub(super) fn may_be_in_project(model: &Model, rel: &str) -> bool {
    let hidden = rel.rsplit_once('/').is_some_and(|(folders, _)| {
        let mut names = folders.split('/');
        names.any(|p| p.starts_with('.'))
    });
    !hidden && model.file_type_for(&model.root.join(rel)).is_some()
}

/// Where a version of a file is read from when its change carries no content handle.
#[derive(Debug, Clone, Copy)]
pub(super) enum At<'a> {
    Rev(&'a str),
    WorkingTree,
    /// Only through handles: no handle means no such version.
    Nowhere,
    /// Only through handles too: the version that this commit made.
    Made(&'a str),
}

/// A version of a file: its text, where each line of it starts, the items with an id in it,
/// and the document it is.
pub(super) struct Scanned {
    /// Empty in a version without items: nobody asks for its lines.
    pub(super) lines: Vec<usize>,
    pub(super) text: String,
    pub(super) items: Vec<Item>,
    /// Apart from the items (ADR 0024); `None` in a file without a tag of tyr's.
    pub(super) doc: Option<Document>,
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
pub(in crate::api) fn take_parsed() -> Vec<String> {
    PARSED.with(|p| std::mem::take(&mut *p.borrow_mut()))
}

fn scan_version(model: &Model, rel: &str, text: String) -> Scanned {
    #[cfg(test)]
    PARSED.with(|p| p.borrow_mut().push(rel.to_string()));
    // Most versions of most files hold no item, and no fields of their own where the model
    // gives documents some: skip the scan.
    let fields = || !model.documents.fields.is_empty() && text.contains("<tyr-doc");
    if !text.contains("tyr-item") && !fields() {
        return Scanned {
            lines: Vec::new(),
            text,
            items: Vec::new(),
            doc: None,
        };
    }
    let path = model.root.join(rel);
    let mut scan = scan_text(model, &path, rel, &text);
    let doc = (scan.as_mut()).map(|s| Document::new(model, rel.to_string(), s, 0..0));
    let items: Vec<Item> = (scan.map(|s| s.items).unwrap_or_default().into_iter())
        .filter(|it| !it.id.is_empty())
        .collect();
    Scanned {
        lines: line_starts(&text),
        text,
        items,
        doc,
    }
}

/// The version of `rel` named by `handle`, else read `at`.
pub(super) fn version(
    model: &Model,
    vcs: &dyn Vcs,
    cache: &mut ScanCache,
    handle: Option<&str>,
    at: At,
    rel: &str,
) -> Result<Option<Rc<Scanned>>> {
    crate::stop::here();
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
        At::Nowhere | At::Made(_) => None,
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
/// fingerprints, at least one of them new.
fn reviewed_only(before: &Scanned, b: &Item, now: &Scanned, it: &Item) -> bool {
    let strip = |v, x| item_lines(v, x).map(crate::review::without_reviewed);
    strip(before, b).eq(strip(now, it))
        && (b.links.iter().zip(&it.links))
            .any(|(o, l)| super::diff::is_marked(l) && o.reviewed != l.reviewed)
}

/// What became of an item of both versions of a changed file, of a project with `model`:
/// whether it affects what is downstream, its [`ChangedItem::parts`] so far, and whether it was
/// made obsolete or put in force again; `None` where it is as it was.
fn changed_between(
    model: &Model,
    (b, bv): (&Item, &Scanned),
    (it, v): (&Item, &Scanned),
) -> Option<(Change, bool, Vec<String>, Option<Became>)> {
    if b.file == it.file && item_lines(bv, b).eq(item_lines(v, it)) {
        return None;
    }
    let removed = !super::diff::reviews_removed(b, it).is_empty();
    if !removed && b.file == it.file && reviewed_only(bv, b, v, it) {
        return Some((Change::Reviewed, false, Vec::new(), None));
    }
    let affects = crate::review::fingerprint(model, b) != crate::review::fingerprint(model, it);
    let parts = removed.then(|| super::diff::REVIEW_REMOVED.to_string());
    let parts = parts.into_iter().collect();
    Some((Change::Modified, affects, parts, Became::of(b, it)))
}

/// The line on a model that changed from `base` to `head` (none: the working tree), with the
/// command that says how: of the whole project, since `diff` of paths does not look at the model.
fn model_changed_words(ws: &Workspace, base: &str, head: Option<&str>) -> String {
    let mut command = crate::words!("{} diff", super::review::tyr_here(ws));
    if base != "HEAD" || head.is_some() {
        command = crate::words!("{} {}", command, crate::api::option_word("--base", base));
    }
    if let Some(head) = head {
        command = crate::words!("{} {}", command, crate::api::option_word("--head", head));
    }
    crate::hint!("The model changed: `{}` shows how", command)
}

/// What `impact` says when nothing changed: who plans a change asks another command.
const BEFORE_A_CHANGE: &str = "impact follows changes already made: `tyr trace ITEM --down` \
     shows what a change of an item would reach";

pub fn impact(ws: &Workspace, args: &ImpactArgs) -> Result<ImpactResult> {
    let Some(head) = &args.head else {
        return impact_given(ws, args, ws);
    };
    let vcs = ws.vcs()?;
    let at = super::version::at(ws, vcs.as_ref(), head, false)?;
    let mut notes = at.notes.clone();
    let mut r = impact_given(ws, args, &at.workspace(ws, vcs.as_ref(), head)?)?;
    notes.append(&mut r.notes);
    crate::model::shared::said_once(&mut notes);
    r.notes = notes;
    Ok(r)
}

/// [`impact`], where the caller has the changed version read whole: `there`, `ws` itself up to
/// the working tree. Its links, model and externals say what is affected and how that stands, so
/// that the answer is the one of a checkout of it; `ws` only says where version control is.
pub(super) fn impact_given(
    ws: &Workspace,
    args: &ImpactArgs,
    there: &Workspace,
) -> Result<ImpactResult> {
    let project = there.project();
    let model = &project.model;
    let scope = Scope::resolve_or(there, &args.paths, |name| {
        Some(crate::hint!(
            "{name} is an item, and impact follows changes already made: \
             `tyr trace {} --down` shows what a change of it would reach",
            crate::api::command_word(name)
        ))
    })?;
    let vcs = ws.vcs()?;
    let base = args.base.as_deref().unwrap_or(vcs.head());
    let head = args.head.as_deref();
    let changes = changes(project, vcs.as_ref(), base, head)?;

    let head_at = head.map_or(At::WorkingTree, At::Rev);
    let at = (At::Rev(base), head_at);
    let v = versions(
        model,
        vcs.as_ref(),
        &mut ScanCache::default(),
        at,
        &changes.files,
    )?;
    let untouched = Untouched::between(model, vcs.as_ref(), at);
    // `there` has every item of the newer version.
    let mut changed = classify(there, &v, (true, &untouched), &scope, None);
    with_parts(project, None, &v, &mut changed);
    let outside = outside::of(
        model,
        vcs.as_ref(),
        &outside::Asked {
            changes: &changes,
            versions: &v,
            base: at.0,
            head: head_at,
            scope: &scope,
            told: Vec::new(),
            moved: (changed.iter())
                .filter_map(|c| c.document.moved.as_ref())
                .map(|m| (m.from.as_str(), m.to.as_str()))
                .collect(),
        },
        outside::NAMED,
    )?;
    // As `diff` lists it, whatever paths the changes are limited to: a rule is about items in
    // any of them.
    let (model_lines, model_notes) = model_diff(
        model,
        &Repositories::new(vcs.as_ref()),
        Between::Versions(at.0, at.1),
        &changes.all,
    )?
    .with_notes();
    let types = super::report::test_types(there);
    let test_code_changed = super::diff::test_code_changed(there, &v, &types, &scope, true);
    let mut reviews = Reviews::new();
    reviewed_since(&v, 0, &mut reviews);
    let mut notes: Vec<String> = changes.note().into_iter().chain(model_notes).collect();
    let w = there.snapshot().world();
    let listed = Listed::new(&w);
    if scope.is_all() {
        let home =
            super::diff::Home::new(vcs.as_ref(), model).with_uncommitted(model, &changes.all);
        for k in 1..w.members.len() {
            // One that only a listed project lists is no business of this one: another
            // customer's, say.
            let pid = w.ids[k].unwrap_or_default();
            if !listed.names(&w, pid) {
                continue;
            }
            let Some(m) = w.member(k) else {
                notes.push(format!(
                    "project '{pid}': its changes are not counted: it is not available ({})",
                    w.problems[k].unwrap_or("not loaded")
                ));
                continue;
            };
            match external_changes(
                (ws, there),
                &home,
                (k, pid),
                m.project,
                args.base.as_deref(),
                head,
                &mut reviews,
            ) {
                Ok((c, note)) => {
                    changed.extend(c);
                    notes.extend(note.map(|n| format!("project '{pid}': {n}")));
                }
                Err(e) => notes.push(format!(
                    "project '{pid}': its changes are not counted: {}",
                    e.message
                )),
            }
        }
    }

    changed.sort_by_key(ChangedItem::order);
    let Reach {
        affected,
        also_changed,
        upstream,
        reaches,
    } = affected(there, &w, &listed, &reviews, &mut changed);
    let refers = refers(there, &w, &changed, &affected);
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
        model_changed: (!model_lines.is_empty()).then(|| model_changed_words(ws, base, head)),
        outside: Some(outside).filter(|o| o.count > 0),
        test_code_changed,
        note: changed.is_empty().then(|| BEFORE_A_CHANGE.to_string()),
        changed,
        affected,
        also_changed,
        upstream,
        refers,
        reaches,
        notes,
    })
}

/// The changed items of external project `k` (id `pid`), read through its own version
/// control.
fn external_changes(
    (ws, there): (&Workspace, &Workspace),
    home: &super::diff::Home,
    (k, pid): (usize, &str),
    project: &crate::scan::Project,
    base: Option<&str>,
    head: Option<&str>,
    reviews: &mut Reviews,
) -> Result<(Vec<ChangedItem>, Option<String>)> {
    let model = &project.model;
    let Some(vcs) = then::history_of(ws, there, k)? else {
        bail!(
            NotAllowed,
            "it sets no `vcs:` and is not in this project's repository"
        );
    };
    let revs = home.both(vcs.as_ref(), &model.root, ("impact", pid), (base, head))?;
    let (base, head) = (revs.0.as_deref().unwrap_or(vcs.head()), revs.1.as_deref());
    let changes = changes(project, vcs.as_ref(), base, head)?;
    let head_at = head.map_or(At::WorkingTree, At::Rev);
    let at = (At::Rev(base), head_at);
    let v = versions(
        model,
        vcs.as_ref(),
        &mut ScanCache::default(),
        at,
        &changes.files,
    )?;
    let untouched = Untouched::between(model, vcs.as_ref(), at);
    let mut changed = classify_external(there, k, project, &v, (true, &untouched));
    with_parts(project, Some(pid), &v, &mut changed);
    reviewed_since(&v, k, reviews);
    Ok((changed, changes.left_out))
}

/// The links reviewed since the base: the project and id of the item that has the link, its
/// type and its target.
type Reviews = HashSet<(usize, String, String, String)>;

/// Add to `reviews` the links of project `k` whose fingerprint in the newer version of `v` is
/// not the one the older has.
fn reviewed_since(v: &Versions, k: usize, reviews: &mut Reviews) {
    for (id, (it, _)) in &v.now {
        let before = (v.before.get(id)).map_or(&[][..], |(b, _)| b.links.as_slice());
        for l in it.links.iter().filter(|l| l.reviewed.is_some()) {
            let same = |b: &&crate::scan::Link| {
                b.link_type == l.link_type && b.target == l.target && b.project == l.project
            };
            if before
                .iter()
                .find(same)
                .is_none_or(|b| b.reviewed != l.reviewed)
            {
                let target = crate::scan::canonical_id(&l.target);
                reviews.insert((k, it.id.clone(), l.link_type.clone(), target));
            }
        }
    }
}

/// Say of each modified item of `changed`, compared between the versions `v` of `project`,
/// what changed in it.
fn with_parts(
    project: &crate::scan::Project,
    pid: Option<&str>,
    v: &Versions,
    changed: &mut [ChangedItem],
) {
    let items = (changed.iter_mut()).filter(|c| c.change == Change::Modified && !c.is_document());
    for c in items {
        let (parts, other) = super::diff::parts_changed(project, pid, v, v.name(&c.item, false));
        (c.parts, c.other_fields) = (parts, c.became.is_some() && other);
    }
}

/// The items of external project `k` added, modified or removed between two versions of
/// its changed files, by file and line, marked with the project.
fn classify_external(
    ws: &Workspace,
    k: usize,
    project: &crate::scan::Project,
    vs: &Versions,
    (working_tree, untouched): (bool, &Untouched),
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
        Some(&i)
            if working_tree
                && project.items[i].file == it.file
                && project.items[i].line == it.line =>
        {
            ws.summary_ref(crate::graph::ItemRef {
                project: k,
                item: i,
            })
        }
        _ => ItemSummary {
            project: pid.clone(),
            ..ItemSummary::new(project, it)
        },
    };
    let mut out = Vec::new();
    for (id, (it, v)) in now {
        let (change, affects, parts, became) = match before.get(id) {
            None => (Change::Added, true, Vec::new(), None),
            Some((b, bv)) => match changed_between(model, (b, bv), (it, v)) {
                Some(changed) => changed,
                None => continue,
            },
        };
        out.push(ChangedItem {
            change,
            became,
            item: summary(it),
            affects,
            prose: (change == Change::Added)
                .then(|| vs.prose(model, it, true))
                .flatten()
                .map(|f| f.prose.clone()),
            review: None,
            other_fields: false,
            parts,
            document: DocumentChange::default(),
        });
    }
    for (id, (b, _)) in before {
        let here = || index.get(b.id.as_str()).map(|&i| &project.items[i]);
        let still_there = now.contains_key(id)
            || working_tree && here().is_some_and(|it| !vs.is_another(it, untouched));
        if !still_there {
            out.push(ChangedItem {
                change: Change::Removed,
                became: None,
                item: ItemSummary {
                    project: pid.clone(),
                    ..ItemSummary::new(project, b)
                },
                affects: true,
                prose: vs.prose(model, b, false).map(|f| f.prose.clone()),
                review: None,
                other_fields: false,
                parts: Vec::new(),
                document: DocumentChange::default(),
            });
        }
    }
    out.extend(document::changed(model, pid.as_deref(), vs));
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

/// The versions of files that are not committed yet, before or after (`true`) the change,
/// by path: git names no content for these.
type UncommittedVersions = HashMap<(String, bool), Option<Rc<Scanned>>>;

/// The version control the history of `t`'s project is read through, for the versions its
/// items were reviewed against; `None`: no history to look in.
pub(super) fn reviewed_in(ws: &Workspace, t: ItemRef) -> Result<Option<Box<dyn Vcs>>> {
    if !t.is_local() {
        return Ok(vcs_of(ws, t).ok());
    }
    // Its own version control fails loudly; without one, the home repository's (opened as
    // an external), else no history.
    match ws.vcs() {
        Ok(v) => Ok(Some(v)),
        Err(_) if ws.project().model.vcs.is_none() => Ok(None),
        Err(e) => Err(e),
    }
}

/// The version of an item that a link to it was reviewed against ([`reviewed_version`]).
pub(super) struct Reviewed {
    /// The commit that made it so.
    pub(super) commit: Commit,
    /// The item as it was, its fields read by `model`.
    pub(super) item: Item,
    /// The model that gives it the fingerprint recorded; `None`: the model as it is now.
    pub(super) model: Option<Rc<Model>>,
}

/// What [`reviewed_version`] read, for the next lookup in the same project (one per
/// project: its files are read with its model, its commits from its history).
pub(super) struct ReviewedCache<'a> {
    /// The project's version control ([`reviewed_in`]).
    vcs: &'a dyn Vcs,
    reads: ItemReads,
    /// Each file at a commit, by commit and path: the handle of its content.
    at: HashMap<(String, String), Option<String>>,
    /// What is not committed yet (`None` in it: git could not tell), and the versions of
    /// these files.
    changed: OnceCell<Option<Vec<FileChange>>>,
    versions: UncommittedVersions,
    models: PastModels<'a>,
}

impl<'a> ReviewedCache<'a> {
    pub(super) fn new(vcs: &'a dyn Vcs) -> ReviewedCache<'a> {
        ReviewedCache {
            vcs,
            reads: ItemReads::default(),
            at: HashMap::new(),
            changed: OnceCell::new(),
            versions: HashMap::new(),
            models: PastModels::new(vcs),
        }
    }

    /// The model of the project, as it is now `now`, at `commit`; `None` when it is the same,
    /// and when none there loads.
    pub(super) fn model_at(&mut self, now: &Model, commit: &str) -> Result<Option<Rc<Model>>> {
        self.models.at(now, commit)
    }

    /// Every model but today's that the project's history holds, each once.
    pub(super) fn every_model(&mut self, now: &Model) -> Result<Rc<[Rc<Model>]>> {
        self.models.every(now)
    }

    /// [`PastModels::all_read_but`].
    pub(super) fn all_read_but(&self, words: &[&str]) -> Result<bool> {
        self.models.all_read_but(words)
    }
}

/// The version of item `t` that a link recording fingerprint `recorded` was reviewed
/// against (ADR 0006): the commit, the item as it was, and by which model. `written`: the commit that last
/// wrote that fingerprint into the link's file, when it is known and in the item's
/// history. When the item has the fingerprint there, the walk starts there
/// ([`reviewed_from`]): the item's last change at or before it. Otherwise the newest of
/// the commits that changed the item after which it had that fingerprint, read from the
/// last commit back to the item's first. A fingerprint depends on the model too, so each
/// version is read by the model as it is now, then by those of its time ([`as_recorded`]).
/// `None` for an item without an id, and when no such commit is found in its history
/// (reviewed while uncommitted, the history was rewritten, the model of then does not
/// load). An item of an external project is looked up in its history, read as `log`
/// reads it ([`vcs::open_external`]). Each list of commits, each version of a file and each
/// model is read once for all the lookups that share `cache`.
pub(super) fn reviewed_version(
    ws: &Workspace,
    t: ItemRef,
    recorded: &str,
    written: Option<&str>,
    cache: &mut ReviewedCache,
) -> Result<Option<Reviewed>> {
    let snap = ws.snapshot();
    let w = snap.world();
    let Some(m) = w.member(t.project) else {
        return Ok(None);
    };
    let it = w.item(t);
    let model = &m.project.model;
    if it.raw_id.is_none() || it.id.is_empty() {
        return Ok(None);
    }
    let ReviewedCache {
        vcs,
        reads,
        at,
        changed,
        versions,
        models,
    } = cache;
    let vcs = *vcs;
    let history = (model, vcs);
    // `then`: commits whose models may have made the fingerprint, beside that of the commit
    // that changed the item: the model can change where the item does not.
    let first_with = |reads: &mut ItemReads,
                      models: &mut PastModels,
                      start: Option<&str>,
                      paths: Vec<String>,
                      then: &[&str]| {
        let mut walk = ItemWalk::new(history, reads, &it.id, paths, start).of(it, false);
        while let Some(c) = walk.next()? {
            let Some(now) = c.now else { continue };
            let then: Vec<&str> = (std::iter::once(c.commit.id.as_str()))
                .chain(then.iter().copied())
                .collect();
            if let Some((item, model)) = as_recorded(model, models, recorded, now, &then)? {
                let commit = c.commit;
                return Ok(Some(Reviewed {
                    commit,
                    item,
                    model,
                }));
            }
        }
        Ok(None)
    };
    if let Some(c) = written
        && let Some(v) = reads.at_commit(history, at, c, &it.file)?
        && let Some(there) = v.items.iter().find(|v| v.id == it.id)
        && as_recorded(model, models, recorded, there.clone(), &[c])?.is_some()
        && let Some(found) =
            first_with(reads, models, reviewed_from(c), vec![it.file.clone()], &[c])?
    {
        return Ok(Some(found));
    }
    let head = reads.at_commit(history, at, vcs.head(), &it.file)?;
    let there = head.is_some_and(|v| v.items.iter().any(|v| v.id == it.id));
    let paths = match there {
        true => vec![it.file.clone()],
        false => {
            let changed = changed
                .get_or_init(|| (changes(m.project, vcs, vcs.head(), None).ok()).map(|c| c.files));
            committed(model, vcs, it, changed.as_deref().ok_or(()), versions)?.1
        }
    };
    let then: Vec<&str> = written.into_iter().chain([vcs.head()]).collect();
    if let Some(found) = first_with(reads, models, None, paths.clone(), &then)? {
        return Ok(Some(found));
    }
    // Reviewed by a model between those, and the commit that wrote the fingerprint not
    // known: the link moved to another file since, say.
    let others = models.others(model)?;
    if others.is_empty() {
        return Ok(None);
    }
    let then: Vec<&str> = others.iter().map(String::as_str).collect();
    first_with(reads, models, None, paths, &then)
}

/// Item `it` of an earlier version as the fingerprint `recorded` was made of it, if it was:
/// read by `model`, the model as it is now, which it was read with, else by the model of
/// one of the commits `then`. A renamed value, field or type is told only by its own model:
/// what a field's values are, and which fields count. With the model that gave it, `None` for
/// `model`.
fn as_recorded(
    model: &Model,
    models: &mut PastModels,
    recorded: &str,
    mut it: Item,
    then: &[&str],
) -> Result<Option<(Item, Option<Rc<Model>>)>> {
    if crate::review::matches(model, recorded, &it) {
        return Ok(Some((it, None)));
    }
    let mut tried: Vec<Rc<Model>> = Vec::new();
    for commit in then {
        let Some(m) = models.at(model, commit)? else {
            continue;
        };
        if tried.iter().any(|t| Rc::ptr_eq(t, &m)) {
            continue;
        }
        it.fields = typed_fields(m.item_type(&it.item_type), &it.raw_fields);
        if crate::review::matches(&m, recorded, &it) {
            return Ok(Some((it, Some(m))));
        }
        tried.push(m);
    }
    Ok(None)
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

/// The last commit that changed item `it`, which is as that commit left it; `None` for an
/// item in no commit or without an id.
pub(super) fn last_change(model: &Model, vcs: &dyn Vcs, it: &Item) -> Option<Commit> {
    if it.raw_id.is_none() || it.id.is_empty() {
        return None;
    }
    let mut reads = ItemReads::of(&it.id);
    let paths = vec![it.file.clone()];
    let mut walk = ItemWalk::new((model, vcs), &mut reads, &it.id, paths, None).of(it, false);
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
    versions: &mut UncommittedVersions,
) -> Result<(bool, Vec<String>)> {
    let own = || vec![it.file.clone()];
    let Ok(changes) = changes else {
        return Ok((true, own()));
    };
    let Some(change) = changes.iter().find(|c| c.path == it.file) else {
        return Ok((false, own()));
    };
    let mut read = |c: &FileChange, new: bool| -> Result<Option<(Item, Rc<Scanned>)>> {
        let (handle, at) = match new {
            true => (&c.new, At::WorkingTree),
            false => (&c.old, At::Rev(vcs.head())),
        };
        let key = (c.path.clone(), new);
        if !versions.contains_key(&key) {
            let mut once = ScanCache::default();
            let v = version(model, vcs, &mut once, handle.as_deref(), at, &c.path)?;
            versions.insert(key.clone(), v);
        }
        let v = versions[&key].clone();
        let find = |v: &Rc<Scanned>| v.items.iter().find(|x| x.id == it.id).cloned();
        Ok(v.and_then(|v| Some((find(&v)?, v))))
    };
    if change.status != FileStatus::Added
        && let Some((old, before)) = read(change, false)?
    {
        // Line ends that git converts are no change: git tells which lines are, of most files.
        let touched =
            change.hunks.is_empty() || change.hunks.iter().any(|h| h.touches(it.line, it.end_line));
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

/// The items of changed files, by id, each with the version of the file it is in. Of items that
/// share an id, all but one have a name of their own ([`pair::by_id`]).
pub(super) type ItemsById = BTreeMap<String, (Item, Rc<Scanned>)>;

/// The two versions of changed files: their items by id, and each file's versions.
pub(super) struct Versions {
    pub(super) before: ItemsById,
    pub(super) now: ItemsById,
    /// Where the items that share an id stand, before and now.
    shared: [pair::Shared; 2],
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
    /// Whether `path` is one of the files read.
    pub(super) fn has_file(&self, path: &str) -> bool {
        self.files.contains_key(path)
    }

    /// The name that the item `it`, as it stands in the newer version, has in `now`, or with
    /// `gone` the one that `it` of the older version has in `before`: its id, but for one that
    /// shares it.
    pub(super) fn name<'s>(&'s self, it: &'s ItemSummary, gone: bool) -> &'s str {
        self.shared[usize::from(!gone)].name(&it.id, &it.file, it.line)
    }

    /// The name of the item that stands as `now` in the newer version, or as `was` in the older
    /// one: `id`, but for one that shares it.
    fn name_of<'s>(&'s self, id: &'s str, now: Option<&Item>, was: Option<&Item>) -> &'s str {
        let [before, after] = &self.shared;
        let at = |shared: &'s pair::Shared, it: &Item| shared.name(id, &it.file, it.line);
        match (now, was) {
            (Some(it), _) => at(after, it),
            (None, Some(it)) => at(before, it),
            (None, None) => id,
        }
    }

    /// The name of item `it` of `project`, which may be older or newer than the two versions: of
    /// items that share its id, the one with its key, else in its file.
    pub(super) fn name_here(&self, project: &crate::scan::Project, it: &Item) -> String {
        let like = |all: &ItemsById| {
            let all: Vec<(&String, &Item)> = (pair::names(all, &it.id))
                .filter_map(|name| Some((name, &all.get(name)?.0)))
                .collect();
            let at = pair::which(&project.model, all.iter().map(|(_, x)| *x), it, None)?;
            Some(all[at].0.clone())
        };
        (like(&self.now).or_else(|| like(&self.before))).unwrap_or_else(|| it.id.clone())
    }

    /// Whether `it` of the working tree, with the id of one that is gone from the changed files,
    /// is another item than that: it stands among these files as itself, or stood where it
    /// stands before.
    fn is_another(&self, it: &Item, untouched: &Untouched) -> bool {
        pair::names(&self.now, &it.id).next().is_some() || untouched.has(self, &it.file, &it.id)
    }

    /// Whether `it` is the item that has its id itself in `all`.
    fn has_its_id(all: &ItemsById, it: &Item) -> bool {
        (all.get(&it.id)).is_some_and(|(x, _)| x.file == it.file && x.line == it.line)
    }

    /// The prose the added item `it` was made from (`made`), or the removed item `it` was
    /// turned into, in the other version of its file (see [`super::from_text`]).
    pub(super) fn prose(&self, model: &Model, it: &Item, made: bool) -> Option<&Found> {
        // Of items that share an id only the one that has it.
        if !Self::has_its_id(if made { &self.now } else { &self.before }, it) {
            return None;
        }
        let f = self.files.get(&it.file)?;
        let (Some(old), Some(new)) = (&f.old, &f.new) else {
            return None;
        };
        let found = if made {
            f.made.get_or_init(|| {
                let added: Vec<&Item> = (new.items.iter())
                    .filter(|x| !self.before.contains_key(&x.id) && Self::has_its_id(&self.now, x))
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
                    .filter(|x| !self.now.contains_key(&x.id) && Self::has_its_id(&self.before, x))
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
    let mut now = pair::WithId::new();
    let mut before = pair::WithId::new();
    let add = |to: &mut pair::WithId, v: &Rc<Scanned>| {
        for it in &v.items {
            let all = to.entry(it.id.clone()).or_default();
            all.push((it.clone(), v.clone()));
        }
    };
    let mut files = HashMap::new();
    for c in changes {
        let mut new = None;
        let mut old = None;
        if c.status == FileStatus::LeftOut {
            continue;
        }
        if c.status != FileStatus::Deleted
            && let Some(v) = version(model, vcs, cache, c.new.as_deref(), head, &c.path)?
        {
            add(&mut now, &v);
            new = Some(v);
        }
        if c.status != FileStatus::Added
            && let Some(v) = version(model, vcs, cache, c.old.as_deref(), base, &c.path)?
        {
            add(&mut before, &v);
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
    let ([before, now], shared) = pair::by_id(model, before, now);
    Ok(Versions {
        before,
        now,
        shared,
        files,
    })
}

/// The items added, modified or removed between the two versions of changed files, in
/// `scope`, by file and line, and the documents whose own fields changed; with `only`, that
/// item alone. An item is modified when its
/// lines changed or it moved to another file. Items of the working tree are summarised as the
/// project has them now; others as they were in that version.
fn classify(
    ws: &Workspace,
    vs: &Versions,
    (working_tree, untouched): (bool, &Untouched),
    scope: &Scope,
    only: Option<&str>,
) -> Vec<ChangedItem> {
    let wanted = |id: &String| only.is_none_or(|o| o == id);
    let (before, now) = (&vs.before, &vs.now);
    let project = ws.project();
    let graph = ws.graph();
    let summary = |it: &Item| match graph.by_id.get(&it.id) {
        Some(&i) if working_tree && ws.item(i).file == it.file && ws.item(i).line == it.line => {
            ws.summary(i)
        }
        _ => ItemSummary::new(project, it),
    };
    let mut changed = Vec::new();
    for (id, (it, v)) in now.iter().filter(|(id, _)| wanted(id)) {
        let (change, affects, parts, became) = match before.get(id) {
            None => (Change::Added, true, Vec::new(), None),
            Some((b, bv)) => match changed_between(&project.model, (b, bv), (it, v)) {
                Some(changed) => changed,
                None => continue,
            },
        };
        if scope.contains(&it.file) {
            let made = change == Change::Added;
            changed.push(ChangedItem {
                change,
                became,
                item: summary(it),
                affects,
                prose: made
                    .then(|| vs.prose(&project.model, it, true))
                    .flatten()
                    .map(|f| f.prose.clone()),
                review: None,
                other_fields: false,
                parts,
                document: DocumentChange::default(),
            });
        }
    }
    for (id, (b, _)) in before.iter().filter(|(id, _)| wanted(id)) {
        // Gone from the changed files and, for the working tree, from the whole project.
        let here = || graph.by_id.get(&b.id).map(|&i| ws.item(i));
        let still_there = now.contains_key(id)
            || working_tree && here().is_some_and(|it| !vs.is_another(it, untouched));
        if !still_there && scope.contains(&b.file) {
            changed.push(ChangedItem {
                change: Change::Removed,
                became: None,
                item: ItemSummary::new(project, b),
                affects: true,
                prose: vs.prose(&project.model, b, false).map(|f| f.prose.clone()),
                review: None,
                other_fields: false,
                parts: Vec::new(),
                document: DocumentChange::default(),
            });
        }
    }
    if only.is_none() {
        let documents = document::changed(&project.model, None, vs);
        // As `diff`: one that moved by its old and its new place.
        changed.extend(documents.into_iter().filter(|c| {
            let was = c.document.moved.as_ref().map(|m| &m.from);
            scope.contains(&c.item.file) || was.is_some_and(|f| scope.contains(f))
        }));
    }
    changed.sort_by(|a, b| (&a.item.file, a.item.line).cmp(&(&b.item.file, b.item.line)));
    changed
}

// log

#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LogArgs {
    /// One item. Without: the project's items, or those in `paths`.
    #[serde(default)]
    pub item: Option<String>,
    /// Only items in these files, directories or globs. Not with `item`.
    #[serde(default, deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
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
    #[serde(default, deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub fields: Vec<String>,
    /// Unchanged lines around each change (default 3).
    #[serde(default)]
    pub context: Option<usize>,
    /// Ignore changes in whitespace only.
    #[serde(default)]
    pub ignore_whitespace: bool,
    /// The project's log for a choice of its versions: only commits that changed an item of this
    /// project or its model, with those items alone. No argument of a front end.
    #[serde(skip)]
    pub own: bool,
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
    fn subject(&self, item: Option<&str>) -> [u8; 8] {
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
        std::array::from_fn(|n| h[n])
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
    /// For an item that is not here, or not by the name asked for: how it went, or what it is
    /// called now. `item` is then as it was last written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gone: Option<String>,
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
    /// For the project's log: how many of the commits looked at are not listed, since they
    /// changed no item, or nothing of what was asked for. Without merges and the commits of
    /// other repositories.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub unlisted: usize,
    /// Whether only some paths or parts of the items were asked for.
    #[serde(skip)]
    pub asked: bool,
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
    /// For an item's log, of a merge: what it did not keep of the item, which another branch
    /// had changed, or joined that no branch had together. Such a merge is listed though the item is as on one of its sides.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_kept: Option<NotKept>,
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
    pub gone: Option<String>,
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
    /// [`LogResult::unlisted`].
    pub unlisted: usize,
    /// [`LogResult::asked`].
    pub asked: bool,
    pub next: Option<String>,
}

impl LogEnd {
    /// What the log says of the commits it leaves out; `None` without one.
    pub fn unlisted_words(&self) -> Option<String> {
        unlisted_words(self.unlisted, self.asked)
    }
}

/// What a log says of the commits it leaves out (`unlisted`), for every front end; `None`
/// without one. `asked`: only some paths or parts were asked for.
pub fn unlisted_words(unlisted: usize, asked: bool) -> Option<String> {
    let are = if unlisted == 1 { "is" } else { "are" };
    let what = match asked {
        true => "nothing that was asked for",
        false => "no item",
    };
    (unlisted > 0).then(|| {
        format!("{unlisted} of the commits looked at changed {what} and {are} not listed.")
    })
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
                    gone: s.gone,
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
                    unlisted: 0,
                    asked: false,
                    next: None,
                })
            }
            LogEvent::End(end) => {
                if let Some(r) = &mut result {
                    r.looked_at = end.looked_at;
                    r.read_to = end.read_to;
                    r.unlisted = end.unlisted;
                    r.asked = end.asked;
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
    mut on: impl FnMut(LogEvent) -> Result<bool>,
) -> Result<()> {
    check_fields(&models_compared(ws), "compared", &args.fields)?;
    if args.limit == Some(0) {
        let what = args.item.iter().chain(&args.paths);
        let words: Vec<crate::shell::Word> = ([crate::shell::Word::plain("tyr log")].into_iter())
            .chain(what.map(|a| super::name_word(a)))
            .collect();
        bail!(
            InvalidInput,
            "{}",
            crate::hint!(
                "a limit of 0 lists no commit: give 1 or more, or for the uncommitted changes \
                 alone a depth of 0 (`{} --depth 0`)",
                crate::shell::Word::all(&words)
            )
        );
    }
    // It would give the same `next` back: no step further.
    if matches!(args.depth, Some(Depth::Commits(0))) && args.next.is_some() {
        bail!(
            InvalidInput,
            "a depth of 0 looks at no commit, so `next` cannot read on with it: leave the depth out (`tyr log --next NEXT`), or give one above 0"
        );
    }
    match &args.item {
        Some(_) if !args.paths.is_empty() => bail!(InvalidInput, "give an item or paths, not both"),
        Some(item) => item_log_each(ws, item, args, &mut on),
        None => project_log_each(ws, args, on),
    }
}

/// The diff of item `it` of the working tree between the two versions of `changes`; none when
/// nothing compared differs.
fn item_diff(
    names: &Names,
    vcs: &dyn Vcs,
    args: &LogArgs,
    at: (At, At),
    changes: Vec<FileChange>,
    it: &Item,
) -> Result<Vec<ItemDiff>> {
    let ws = names.ws;
    let model = &ws.project().model;
    let changes: Vec<FileChange> = changes
        .into_iter()
        .filter(|c| in_project(model, &c.path))
        .collect();
    let v = versions(model, vcs, &mut ScanCache::default(), at, &changes)?;
    if Untouched::between(model, vcs, at).has(&v, &it.file, &it.id) {
        return Ok(Vec::new());
    }
    Ok(item_diffs(
        ws,
        &v,
        &[v.name_of(&it.id, Some(it), None).to_string()],
        &args.selection(),
        &args.options(),
        &Ends::new(names, (0, vcs), &v, at, Given::default()),
        false,
    ))
}

/// One item that is asked for alone: its id, and how it stands in the newer version and the older.
type Only<'a> = (&'a str, Option<&'a Item>, Option<&'a Item>);

/// The items a change of `files` touched, in `scope` (with `only`, that one alone), and with
/// diffs what it did to each. With diffs, an item counts as changed only when its diff shows
/// something.
#[allow(clippy::too_many_arguments)]
fn changed_in(
    names: &Names,
    vcs: &dyn Vcs,
    args: &LogArgs,
    cache: &mut ScanCache,
    at: (At, At),
    files: &[FileChange],
    scope: &Scope,
    only: Option<Only>,
) -> Result<(Vec<ChangedItem>, Vec<ItemDiff>)> {
    let ws = names.ws;
    let working_tree = matches!(at.1, At::WorkingTree);
    let model = &ws.project().model;
    let v = versions(model, vcs, cache, at, files)?;
    let only = only.map(|(id, now, was)| v.name_of(id, now, was));
    let untouched = Untouched::between(model, vcs, at);
    let mut changed = classify(ws, &v, (working_tree, &untouched), scope, only);
    if !args.with_diffs() {
        return Ok((changed, Vec::new()));
    }
    let ids: Vec<String> = (changed.iter().filter(|c| !c.is_document()))
        .map(|c| v.name(&c.item, c.change == Change::Removed).to_string())
        .collect();
    let mut found = item_diffs(
        ws,
        &v,
        &ids,
        &args.selection(),
        &args.options(),
        &Ends::new(names, (0, vcs), &v, at, Given::default()),
        false,
    );
    if changed.iter().any(ChangedItem::is_document) {
        let documents = document::diffs(&ws.project().model, None, &v, &args.selection());
        found.extend((documents.into_iter()).filter(|d| scope.contains(&d.item.file)));
        found.sort_by(|a, b| (&a.item.file, a.item.line).cmp(&(&b.item.file, b.item.line)));
    }
    with_a_diff(&v, &mut changed, &found);
    names.checked()?;
    Ok((changed, found))
}

/// Of the items `changed` between the versions `v`, those alone of which `found` has a diff.
fn with_a_diff(v: &Versions, changed: &mut Vec<ChangedItem>, found: &[ItemDiff]) {
    let found: HashSet<&str> = (found.iter())
        .map(|d| v.name(&d.item, d.change == ItemChange::Removed))
        .collect();
    changed.retain(|c| found.contains(v.name(&c.item, c.change == Change::Removed)));
}

fn item_log_each(
    ws: &Workspace,
    item: &str,
    args: &LogArgs,
    on: &mut dyn FnMut(LogEvent) -> Result<bool>,
) -> Result<()> {
    let i = match ws.resolve_own(item, "show the history of") {
        Ok(i) => i,
        Err(e) if e.kind == crate::ErrorKind::NotFound && ws.project().model.vcs.is_some() => {
            let Ok(vcs) = ws.vcs() else {
                return Err(e);
            };
            let gone = gone::find(ws, vcs.as_ref(), item, e, gone::AT_MOST)?;
            if gone.here {
                let words = Some(gone.words);
                return item_log_each(ws, &gone.id, args, &mut |mut e| {
                    if let LogEvent::Start(s) = &mut e {
                        s.gone = words.clone();
                    }
                    on(e)
                });
            }
            return gone_log_each(ws, vcs.as_ref(), gone, args, on);
        }
        Err(e) => return Err(e),
    };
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
        .map(|n| Next::decode(n, of))
        .transpose()?;
    if let Some(from) = &from {
        // Going on: the start came with the first answer.
        if !on(LogEvent::Start(Box::new(LogStart {
            vcs: vcs.name().to_string(),
            since: None,
            item: Some(ws.summary(i)),
            gone: None,
            uncommitted: None,
            scope: Vec::new(),
            working_tree: Vec::new(),
            working_tree_diffs: Vec::new(),
            working_tree_model: Vec::new(),
            notes: Vec::new(),
        })))? {
            return Ok(());
        }
        let after = from.after.clone();
        let place = Place {
            at: from.own.clone(),
            paths: from.paths.clone(),
            given: from.given,
            key: from.key.clone(),
        };
        return item_log_commits(ws, vcs.as_ref(), args, (it, false), place, after, of, on);
    }
    let since = (args.since.as_deref())
        .map(|s| since_commit(vcs.as_ref(), s))
        .transpose()?;

    let changes = changes(ws.project(), vcs.as_ref(), vcs.head(), None).map(|c| c.files);
    let model = &ws.project().model;
    let (mut uncommitted, paths) = {
        let mut versions = UncommittedVersions::new();
        committed(model, vcs.as_ref(), it, changes.as_deref(), &mut versions)?
    };
    let mut working_tree_diffs = Vec::new();
    if diffs && let Ok(changes) = changes {
        let at = (At::Rev(vcs.head()), At::WorkingTree);
        working_tree_diffs = item_diff(
            &Names::new(ws, Some(vcs.as_ref())),
            vcs.as_ref(),
            args,
            at,
            changes,
            it,
        )?;
        // What is shown as uncommitted is what the diff shows.
        uncommitted = !working_tree_diffs.is_empty();
    }
    if !on(LogEvent::Start(Box::new(LogStart {
        vcs: vcs.name().to_string(),
        since: since.clone(),
        item: Some(ws.summary(i)),
        gone: None,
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
    let place = Place {
        at: vcs::Position::default(),
        paths,
        given: 0,
        key: None,
    };
    item_log_commits(ws, vcs.as_ref(), args, (it, false), place, after, of, on)
}

/// The log of an item that is not here under the name asked for.
fn gone_log_each(
    ws: &Workspace,
    vcs: &dyn Vcs,
    gone: gone::Gone,
    args: &LogArgs,
    mut on: impl FnMut(LogEvent) -> Result<bool>,
) -> Result<()> {
    let of = args.subject(Some(&gone.id));
    let from = (args.next.as_deref())
        .map(|n| Next::decode(n, of))
        .transpose()?;
    let since = match (&from, args.since.as_deref()) {
        (None, Some(s)) => Some(since_commit(vcs, s)?),
        _ => None,
    };
    if !on(LogEvent::Start(Box::new(LogStart {
        vcs: vcs.name().to_string(),
        since: since.clone(),
        item: Some(gone.item),
        gone: Some(gone.words),
        uncommitted: from.is_none().then_some(gone.uncommitted),
        scope: Vec::new(),
        working_tree: Vec::new(),
        working_tree_diffs: Vec::new(),
        working_tree_model: Vec::new(),
        notes: Vec::new(),
    })))? {
        return Ok(());
    }
    let (place, after) = match from {
        Some(f) => (
            Place {
                at: f.own,
                paths: f.paths,
                given: f.given,
                key: f.key,
            },
            f.after,
        ),
        None => (
            Place {
                at: vcs::Position {
                    start: gone.start.unwrap_or_default(),
                    read: 0,
                },
                paths: gone.paths,
                given: 0,
                key: None,
            },
            since.map(|c| c.id),
        ),
    };
    item_log_commits(
        ws,
        vcs,
        args,
        (&gone.then, gone.apart),
        place,
        after,
        of,
        on,
    )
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

/// The commits that changed item `it` from a position and the files it is in there on, then
/// the end (`apart`: its id is known to be another item's too); `after`: only those not in that commit's own history.
#[allow(clippy::too_many_arguments)]
fn item_log_commits(
    ws: &Workspace,
    vcs: &dyn Vcs,
    args: &LogArgs,
    (it, apart): (&Item, bool),
    place: Place,
    after: Option<String>,
    of: [u8; 8],
    mut on: impl FnMut(LogEvent) -> Result<bool>,
) -> Result<()> {
    let model = &ws.project().model;
    let limit = args.limit.unwrap_or(20).max(1);
    let depth = args.depth();
    let id = it.id.as_str();
    let mut reads = ItemReads::of(id);
    let mut walk = ItemWalk::from((model, vcs), &mut reads, id, place, after.clone())
        .with_losses(ws)
        .of(it, apart);
    let mut cache = ScanCache::default();
    let names = Names::new(ws, Some(vcs));
    let mut end = LogEnd::default();
    let mut found = 0;
    loop {
        // One more than listed tells whether the history goes on: no `next` for an empty
        // answer.
        let place = walk.position();
        let Some(c) = walk.next()? else {
            break;
        };
        if found == limit || depth.is_some_and(|d| end.looked_at >= d) {
            let next = Next {
                of,
                own: vcs::Position {
                    start: walk.position().at.start,
                    ..place.at
                },
                after,
                ext: Vec::new(),
                paths: place.paths,
                given: place.given,
                key: place.key,
            };
            end.next = Some(next.encode());
            break;
        }
        end.looked_at += 1;
        end.read_to = Some(c.commit.date.clone());
        let mut diffs = Vec::new();
        let not_kept = (c.not_kept.clone())
            .and_then(|n| of_these_parts(n, &args.selection()))
            .map(NotKept::for_its_log);
        if args.with_diffs() {
            // Both versions come from the changes' content handles.
            let at = (At::Nowhere, At::Made(&c.commit.id));
            let all = Scope::default();
            let only = (id, c.now.as_ref(), c.was.as_ref());
            cache.next_generation();
            (_, diffs) = of_the_commit(&c.sides(model, vcs)?, |files| {
                changed_in(&names, vcs, args, &mut cache, at, files, &all, Some(only))
            })?;
            // Commits that changed nothing compared are left out, and not counted as found.
            if diffs.is_empty() && not_kept.is_none() && args.filters() {
                continue;
            }
        }
        let entry = CommitLog {
            commit: c.commit,
            changed: Vec::new(),
            not_kept,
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
    // The commits of this project that changed nothing to list, until an external project
    // lists one of them.
    let unlisted = std::cell::RefCell::new(HashSet::new());
    let mut on = |e: LogEvent| {
        if let LogEvent::Commit(c) = &e {
            unlisted.borrow_mut().remove(&c.commit.id);
        }
        on(e)
    };
    let model = &ws.project().model;
    let scope = Scope::resolve(ws, &args.paths)?;
    let vcs = ws.vcs()?;
    let limit = args.limit.unwrap_or(20).max(1);
    let of = args.subject(None);
    let from = args
        .next
        .as_deref()
        .map(|n| Next::decode(n, of))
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
    let names = &Names::new(ws, Some(vcs.as_ref()));
    let changed_in = |cache: &mut ScanCache, at: (At, At), files: &[FileChange]| {
        changed_in(names, vcs.as_ref(), args, cache, at, files, &scope, None)
    };

    // The model's changes count for the whole project, not for some paths.
    let with_model = scope.is_all() && args.selection().everything();
    // Without a first commit there is nothing to compare the working tree with; going on
    // from an earlier answer, the uncommitted changes came with it.
    let now = if from.is_some() {
        Ok(Changes::default())
    } else {
        changes(ws.project(), vcs.as_ref(), vcs.head(), None)
    };
    let repositories = Repositories::new(vcs.as_ref());
    let mut left_out = None;
    let (working_tree, working_tree_diffs, working_tree_model) = match now {
        Ok(changes) if from.is_some() && changes.all.is_empty() => Default::default(),
        Ok(changes) => {
            let at = (At::Rev(vcs.head()), At::WorkingTree);
            let model_lines = if with_model {
                let between = Between::Versions(at.0, at.1);
                model_diff(model, &repositories, between, &changes.all)?
            } else {
                ModelDiff::default()
            };
            left_out = changes.left_out;
            let (c, d) = changed_in(&mut cache, at, &changes.files)?;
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
    notes.extend(left_out);
    let snap = ws.snapshot();
    let w = snap.world();
    let mut opened: Vec<(usize, &crate::scan::Project, Box<dyn Vcs>)> = Vec::new();
    if scope.is_all() {
        let listed = Listed::new(&w);
        for k in 1..w.members.len() {
            let pid = w.ids[k].unwrap_or_default();
            if !listed.names(&w, pid) {
                continue;
            }
            // A definition this model takes there is this project's too.
            let takes =
                |t: &crate::model::shared::Taken| t.home == pid || t.through().contains(&pid);
            if args.own && !model.taken.iter().any(takes) {
                continue;
            }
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
    // A commit of another repository is no version of this project.
    if args.own {
        opened.retain(|(_, _, v)| own_repository.is_some() && v.repository() == own_repository);
    }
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
        let started = if at.is_some() || args.own {
            Ok((Vec::new(), Vec::new()))
        } else {
            external_working_tree(names, args, *k, project, ev.as_ref())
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
        gone: None,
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
    let mut last_read = None;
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
                let Some(p) = next_external(&mut externals, names, args, before) else {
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
        last_read = own_key.map(|k| (cc.commit.id.clone(), k));
        // Both versions come from the changes' content handles.
        let at = (At::Nowhere, At::Made(&cc.commit.id));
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
        // What a merge joined is in the commits of its branches.
        let not_listed = || {
            if cc.parents.len() < 2 {
                unlisted.borrow_mut().insert(cc.commit.id.clone());
            }
        };
        let mut sides = vec![cc.files];
        sides.extend(cc.other_sides);
        for files in &mut sides {
            files.retain(relevant);
        }
        let in_scope = |c: &FileChange| scope.contains(&c.path);
        if model_lines.is_empty() && !sides.iter().flatten().any(in_scope) {
            not_listed();
            continue;
        }
        cache.next_generation();
        let (changed, diffs) = of_the_commit(&sides, |f| changed_in(&mut cache, at, f))?;
        if changed.is_empty() && model_lines.is_empty() {
            not_listed();
            continue;
        }
        // External commits newer than this one come first; this one itself is merged.
        let key = date_key(&cc.commit.committed);
        let before = Some((key, cc.commit.id.as_str()));
        while let Some(p) = next_external(&mut externals, names, args, before) {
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
            not_kept: None,
            commit: cc.commit,
            changed,
            diffs,
            model: model_lines,
            project: None,
        };
        same_external(
            &mut externals,
            names,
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
            let Some(p) = next_external(&mut externals, names, args, None) else {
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
            of,
            own: vcs::Position {
                start: own_start,
                read: own_base + own_read - usize::from(pending),
            },
            after: own_after,
            ext,
            ..Next::default()
        }
        .encode()
    });
    // One that an external project lists in the answer that goes on from here is listed.
    let mut unlisted = unlisted.take();
    for e in externals.iter_mut().filter(|e| e.shared) {
        if let Some((id, key)) = &last_read {
            e.position(names, args, id, *key);
        }
        for c in &e.ahead {
            unlisted.remove(&c.commit.id);
        }
    }
    let unlisted = unlisted.len();
    on(LogEvent::End(LogEnd {
        looked_at: looked(&externals),
        read_to,
        unlisted,
        asked: !(scope.is_all() && args.selection().everything()),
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
    // Two documents may have one id by mistake (a copied file): their path tells them apart. So
    // does the place of two items with one id (`several`), which is one for all sides where the
    // merge has the item.
    type Key = (String, Option<(String, usize)>);
    fn key(c: &ChangedItem, several: &HashSet<String>) -> Key {
        let i = &c.item;
        let place = match (c.is_document(), several.contains(&i.id)) {
            (true, _) => Some((i.file.clone(), 0)),
            (false, true) if c.change == Change::Removed => Some((String::new(), 0)),
            (false, true) => Some((i.file.clone(), i.line)),
            (false, false) => None,
        };
        (i.id.clone(), place)
    }
    // One that the merge has is called the same against each side: with another key it is another
    // item.
    let alike = |a: &ChangedItem, b: &ChangedItem| {
        let named = a.item.key.is_some() && b.item.key.is_some();
        let removed = a.change == Change::Removed && b.change == Change::Removed;
        a.is_document() || removed || !named || a.item.key == b.item.key
    };
    let mut several: HashSet<String> = HashSet::new();
    // The fewest files first: mostly they alone tell that the merge changed nothing itself.
    let mut order: Vec<usize> = (0..sides.len()).collect();
    order.sort_by_key(|&k| sides[k].len());
    let mut found: Vec<(usize, Vec<ChangedItem>, Vec<ItemDiff>)> = Vec::new();
    for k in order {
        let (mut items, diffs) = changed(&sides[k])?;
        let mut ids: HashSet<&str> = HashSet::new();
        for c in items.iter().filter(|c| !c.is_document()) {
            if !ids.insert(&c.item.id) {
                several.insert(c.item.id.clone());
            }
        }
        if let Some((_, before, _)) = found.last() {
            let before: HashMap<Key, &ChangedItem> =
                before.iter().map(|b| (key(b, &several), b)).collect();
            items.retain(|c| (before.get(&key(c, &several))).is_some_and(|b| alike(b, c)));
        }
        if items.is_empty() {
            return Ok((Vec::new(), Vec::new()));
        }
        found.push((k, items, diffs));
    }
    // The last has the items that all have.
    let own: HashSet<Key> = (found.last().iter())
        .flat_map(|(_, items, _)| items.iter().map(|c| key(c, &several)))
        .collect();
    found.sort_by_key(|(k, ..)| *k);
    let by_key: Vec<HashMap<Key, Vec<&ChangedItem>>> = (found.iter())
        .map(|(_, items, _)| {
            let mut all: HashMap<Key, Vec<&ChangedItem>> = HashMap::new();
            for c in items {
                all.entry(key(c, &several)).or_default().push(c);
            }
            all
        })
        .collect();
    let (mut items, mut diffs) = (Vec::new(), Vec::new());
    for c in found.first().map_or(&[][..], |f| &f.1) {
        let its_key = key(c, &several);
        if !own.contains(&its_key) {
            continue;
        }
        let (c, of) = (found.iter().zip(&by_key))
            .find_map(|((.., diffs), by_key)| {
                // Of several removed with one id, the one that was called so there.
                let all = by_key.get(&its_key)?;
                let c = (all.iter().find(|o| o.item.key == c.item.key)).or(all.first())?;
                (c.change != Change::Added).then_some((*c, diffs))
            })
            .unwrap_or((c, &found[0].2));
        items.push(c.clone());
        let its = |d: &&ItemDiff| {
            let (a, b) = (&d.item, &c.item);
            a.id == b.id && a.file == b.file && (c.is_document() || a.line == b.line)
        };
        diffs.extend(of.iter().filter(its).cloned());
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
    fn read_one(&mut self, names: &Names, args: &LogArgs) -> bool {
        match self.next_commit(names, args) {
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

    fn next_commit(&mut self, names: &Names, args: &LogArgs) -> Result<Option<CommitLog>> {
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
                files.retain(|c| !args.own && in_project(&self.project.model, &c.path));
            }
            if sides[0].is_empty() && model.is_empty() {
                continue;
            }
            self.cache.next_generation();
            let (changed, diffs) = of_the_commit(&sides, |files| {
                external_changed_in(
                    names,
                    args,
                    (self.k, self.project, self.vcs),
                    &mut self.cache,
                    (At::Nowhere, At::Made(&cc.commit.id)),
                    files,
                )
            })?;
            if changed.is_empty() && model.is_empty() {
                continue;
            }
            return Ok(Some(CommitLog {
                not_kept: None,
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
    fn fill(&mut self, names: &Names, args: &LogArgs) {
        if self.ahead.is_empty() {
            self.read_one(names, args);
        }
    }

    /// Where commit `id` (made at `key`) is among its commits not yet listed, up to the
    /// first that is a week older than it: in a shared repository, the commits
    /// before it come before it in the log whatever their dates say (a clock set wrong).
    /// How far it reads does not depend on how many commits are asked for, so that a log
    /// read in parts lists what it lists in one.
    fn position(&mut self, names: &Names, args: &LogArgs, id: &str, key: i64) -> Option<usize> {
        // Looked at in order, whatever earlier calls read ahead: the answer depends only
        // on the commits, not on what was read before.
        for i in 0..READ_AHEAD {
            if i == self.ahead.len() && !self.read_one(names, args) {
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
    names: &Names,
    args: &LogArgs,
    before: Option<(i64, &str)>,
) -> Option<CommitLog> {
    let mut first = None;
    for (i, e) in externals.iter_mut().enumerate() {
        e.floor = before.map(|(key, _)| key - CLOCK_SKEW);
        e.fill(names, args);
        let Some(date) = e.ahead.front().map(|c| date_key(&c.commit.committed)) else {
            continue;
        };
        let comes_first = match before {
            None => true,
            Some((key, id)) => {
                let at = if e.shared {
                    e.position(names, args, id, key)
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
    same_external(externals, names, args, (&repository, Some(from)), &mut c);
    Some(c)
}

/// Add to `listed` what the external projects' entries for the same commit changed, taken
/// from those not yet listed: a commit of a repository they share with this project, or
/// with each other. `listed` is of `repository`, and of external `from` unless it is this
/// project's. The same line about the model found through two projects is there once.
fn same_external(
    externals: &mut [ExternalLog],
    names: &Names,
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
        e.fill(names, args);
        // Of one repository, it may be behind commits that this one's project does not have.
        let at = if repository.is_some() && e.repository == *repository {
            e.position(names, args, &listed.commit.id, key)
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
    names: &Names,
    args: &LogArgs,
    (k, project, vcs): (usize, &crate::scan::Project, &dyn Vcs),
    cache: &mut ScanCache,
    at: (At, At),
    files: &[FileChange],
) -> Result<(Vec<ChangedItem>, Vec<ItemDiff>)> {
    let ws = names.ws;
    let working_tree = matches!(at.1, At::WorkingTree);
    let v = versions(&project.model, vcs, cache, at, files)?;
    let untouched = Untouched::between(&project.model, vcs, at);
    let mut changed = classify_external(ws, k, project, &v, (working_tree, &untouched));
    if !args.with_diffs() {
        return Ok((changed, Vec::new()));
    }
    let pid = ws.snapshot().world().ids[k].unwrap_or_default().to_string();
    let found = super::diff::external_item_diffs(
        project,
        &pid,
        &v,
        &args.selection(),
        &args.options(),
        &Ends::new(names, (k, vcs), &v, at, Given::default()),
    );
    with_a_diff(&v, &mut changed, &found);
    names.checked()?;
    Ok((changed, found))
}

/// External project `k`'s uncommitted changes: its items, and with diffs what they are.
fn external_working_tree(
    names: &Names,
    args: &LogArgs,
    k: usize,
    project: &crate::scan::Project,
    vcs: &dyn Vcs,
) -> Result<(Vec<ChangedItem>, Vec<ItemDiff>)> {
    match changes(project, vcs, vcs.head(), None) {
        Ok(changes) => {
            let at = (At::Rev(vcs.head()), At::WorkingTree);
            let mut cache = ScanCache::default();
            external_changed_in(
                names,
                args,
                (k, project, vcs),
                &mut cache,
                at,
                &changes.files,
            )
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
    /// For four times as many items in one file, `log`, `diff` and `impact` of commits that (`impact`
    /// also up to a version before the last)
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
        let work = |items: usize| -> [(&str, u64, u64); 4] {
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
                // Of a version read whole.
                count("impact --head", &|| {
                    let args = ImpactArgs {
                        base: Some("HEAD~2".to_string()),
                        head: base(),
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
