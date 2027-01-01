//! The commit that recorded a link's review (`tyr review --list --all`, `tyr report`): going
//! back from the version read, the newest one after which the item has the mark and before
//! which it has not, in whatever file it stood. A review is found by its item's id, its target
//! and the fingerprint it records, never by a line of text: a file renamed, an item moved, a
//! line written otherwise or a merge records nothing.
//!
//! One `git log` is read for all links of a project, however many. What a commit says is when
//! the mark came into the history, not who judged, nor that anybody did: a mark can be copied
//! with its item. Where the history does not tell, the reason is given and no commit named.

mod before;
pub(in crate::api) use before::marks_before;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use serde::Serialize;

use super::item::{self, ItemReads, Slices, slices_of};
use super::{Scanned, changes, in_project};
use crate::Result;
use crate::api::Workspace;
use crate::api::review::kept::{AsOf, Review};
use crate::api::version::AtVersion;
use crate::graph::{ItemRef, Member, World, key_in};
use crate::model::Model;
use crate::review::{self, same::Counted};
use crate::scan::{Item, Link, canonical_id};
use crate::vcs::{Commit, CommitChanges, FileChange, FileStatus, Vcs};

/// The commit that recorded a link's review as it stands, or why it is not known. It holds the
/// mark first; who judged is not recorded, so nobody is named.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct ReviewedIn {
    /// The commit's id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// ISO 8601: when the commit was written (the date `log` gives).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    /// ISO 8601: when it was committed, if that was on another day: it was rebased or amended
    /// since.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub committed: Option<String>,
    /// How many links' reviews the commit recorded in that project, this one among them; left
    /// out when it also wrote fingerprints of an earlier tyr anew.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub together: Option<usize>,
    /// The commit added the item too: the mark came with it, as a copied one does.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub with_item: bool,
    /// The project whose repository the commit is in, when it is not this one's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// Why no commit is named.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_known: Option<String>,
    /// What of the item the link is written in changed since that commit, of what counts in a
    /// review: `type`, `text`, names of fields. The review stands all the same.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changed_since: Vec<String>,
    /// With `changed_since`, that item by key, for its words.
    #[serde(skip)]
    pub item: String,
}

/// The day of a date in ISO 8601.
fn day(date: &str) -> &str {
    date.get(..10).unwrap_or(date)
}

impl ReviewedIn {
    fn unknown(why: impl Into<String>) -> ReviewedIn {
        ReviewedIn {
            not_known: Some(why.into()),
            ..ReviewedIn::default()
        }
    }

    /// In the words every front end uses: `recorded in commit 9aef1fec of 2026-12-20,
    /// one of 30 links; SW-7 changed since (text)`, or why that is not known.
    pub fn words(&self) -> String {
        match &self.not_known {
            Some(why) => format!("when is not known: {why}"),
            None => format!("recorded in commit {}", self.named()),
        }
    }

    /// The short form, at the end of a UI's row: `recorded 2026-12-20 in 9aef1fec`.
    pub fn short(&self) -> String {
        let (Some(id), Some(date)) = (&self.commit, &self.date) else {
            return match self.not_known.as_deref() {
                Some(NOT_YET) => "not in a commit yet".to_string(),
                _ => "commit not known".to_string(),
            };
        };
        let with = if self.with_item {
            ", with the item"
        } else {
            ""
        };
        format!(
            "recorded {} in {}{with}",
            day(date),
            id.get(..8).unwrap_or(id)
        )
    }

    /// The line of a UI that was asked when: `recorded 2026-12-20 in 9aef1fec, one of 30 links`,
    /// or why it is not known.
    pub fn when(&self) -> String {
        let (Some(id), Some(date)) = (&self.commit, &self.date) else {
            return self.words();
        };
        let mut out = format!("recorded {} in {}", day(date), id.get(..8).unwrap_or(id));
        if let Some(p) = &self.project {
            out += &format!(" of project {p}");
        }
        out + &self.beside()
    }

    /// [`ReviewedIn::words`] for a column that says what it holds.
    pub fn cell(&self) -> String {
        match &self.not_known {
            Some(why) => format!("not known: {why}"),
            None => self.named(),
        }
    }

    fn named(&self) -> String {
        let id = self.commit.as_deref().unwrap_or_default();
        let mut out = id.get(..8).unwrap_or(id).to_string();
        if let Some(p) = &self.project {
            out += &format!(" of project {p}");
        }
        if let Some(d) = &self.date {
            out += &format!(" of {}", day(d));
        }
        out + &self.beside()
    }

    /// What stands beside the commit and its day.
    fn beside(&self) -> String {
        let mut out = String::new();
        if let Some(d) = &self.committed {
            out += &format!(", committed {}", day(d));
        }
        if let Some(n) = self.together.filter(|n| *n > 1) {
            out += &format!(", one of {n} links");
        }
        if self.with_item {
            out += ", with the item";
        }
        if !self.changed_since.is_empty() {
            let parts = self.changed_since.join(", ");
            out += &format!("; {} changed since ({parts})", self.item);
        }
        out
    }
}

/// A link whose review is current: the item it is written in, its place there, its target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::api) struct Mark {
    pub item: ItemRef,
    pub link: usize,
    pub target: ItemRef,
}

/// What a history says of a review.
#[derive(Debug, Clone, Default)]
pub(in crate::api) struct Recorded {
    at: ReviewedIn,
    /// What counted of the item in that commit. It is kept and not what changed since: the item
    /// can change again without a commit.
    then: Option<Arc<Counted>>,
}

impl Recorded {
    fn unknown(why: impl Into<String>) -> Recorded {
        Recorded {
            at: ReviewedIn::unknown(why),
            then: None,
        }
    }
}

/// What is said of a mark that the working tree alone has.
const NOT_YET: &str = "it is not in the last commit yet";

/// What is said of a version of a file that git holds another text for.
const STANDS_FOR: &str = "git holds another text in place of its file (Git LFS, or encrypted)";

/// The commit that recorded each of `marks`, of the working tree of `ws` or of the version
/// `at`, whose workspace `ws` is; in their order. Only what git cannot be asked for fails.
pub(in crate::api) fn recorded(
    ws: &Workspace,
    at: Option<&AtVersion>,
    marks: &[Mark],
) -> Result<Vec<ReviewedIn>> {
    let mut out = vec![ReviewedIn::default(); marks.len()];
    let projects: BTreeSet<usize> = marks.iter().map(|m| m.item.project).collect();
    let mut own = None;
    for k in projects {
        let these: Vec<usize> = (0..marks.len())
            .filter(|&n| marks[n].item.project == k)
            .collect();
        let history = match history_of(ws, at, k) {
            Ok(h) => h,
            Err(why) => {
                for n in these {
                    out[n] = ReviewedIn::unknown(&why);
                }
                continue;
            }
        };
        let w = ws.snapshot().world();
        let elsewhere = (k != 0)
            .then(|| {
                let home = own.get_or_insert_with(|| {
                    (history_of(ws, at, 0).ok()).and_then(|h| h.vcs.repository())
                });
                (history.vcs.repository() != *home).then(|| w.ids[k].map(str::to_string))
            })
            .flatten()
            .flatten();
        let found = history.kept(ws, marks, &these)?;
        let changed = changed_since(ws, marks, &these, &found);
        for ((n, found), changed) in these.iter().zip(found).zip(changed) {
            let mut r = found.at;
            r.project = elsewhere.clone().filter(|_| r.commit.is_some());
            if !changed.is_empty() {
                r.item = ws.summary_ref(marks[*n].item).full_name();
                r.changed_since = changed;
            }
            out[*n] = r;
        }
    }
    Ok(out)
}

/// For each of the `these` of `marks`, all of one project, what of its item is not any more as
/// the commit `found` left it. Each item is read once, however many links it has.
fn changed_since(
    ws: &Workspace,
    marks: &[Mark],
    these: &[usize],
    found: &[Recorded],
) -> Vec<Vec<String>> {
    let w = ws.snapshot().world();
    let mut now: HashMap<ItemRef, Counted> = HashMap::new();
    (these.iter().zip(found))
        .map(|(&n, f)| {
            let r = marks[n].item;
            let (Some(then), Some(m)) = (&f.then, w.member(r.project)) else {
                return Vec::new();
            };
            let model = &m.project.model;
            let now =
                (now.entry(r)).or_insert_with(|| Counted::of(w.item(r)).resolved(&w, r.project));
            let then = Counted::clone(then).resolved(&w, r.project);
            then.told(model, now, model)
        })
        .collect()
}

/// The history of a project of the world.
struct History {
    vcs: Box<dyn Vcs>,
    /// The commit the items read are of, when they are of a version.
    at: Option<String>,
}

/// The history of project `k` of the world (0: the opened one), or why it has none.
fn history_of(
    ws: &Workspace,
    at: Option<&AtVersion>,
    k: usize,
) -> std::result::Result<History, String> {
    let none = || "no version control".to_string();
    // Version control is asked with the project as it is now, whatever version is read.
    let now = at.map_or(ws, |a| a.now());
    let commit = match (at, k) {
        (None, _) => None,
        (Some(a), 0) => Some(a.commit().to_string()),
        (Some(a), _) => Some(a.external_commit(k)?.to_string()),
    };
    let vcs = match k {
        0 => now.vcs().map_err(|_| none())?,
        _ => {
            let m = ws.snapshot().world().member(k).ok_or_else(none)?;
            let model = at.and_then(|a| a.model_now(k)).unwrap_or(&m.project.model);
            (crate::vcs::open_external(&now.project().model, model)
                .ok()
                .flatten())
            .ok_or_else(none)?
        }
    };
    Ok(History { vcs, at: commit })
}

/// A review looked for in the versions of its item.
struct Asked<'a> {
    item: &'a Item,
    link: &'a Link,
    /// The item it was given of, and the model that reads it.
    target: &'a Item,
    model: &'a Model,
    key: Option<String>,
    /// The names the link's type had, when it was renamed since.
    types: Vec<String>,
}

impl<'a> Asked<'a> {
    /// The review `mark` of the world `w`.
    fn of(w: &World<'a>, mark: &Mark) -> Asked<'a> {
        let item = w.item(mark.item);
        let target = w.item(mark.target);
        let model = &w
            .member(mark.target.project)
            .unwrap_or(w.own())
            .project
            .model;
        let link = &item.links[mark.link];
        Asked {
            item,
            link,
            target,
            model,
            key: key_in(model, target),
            types: vec![link.link_type.clone()],
        }
    }

    /// Whether `l`, a link of a version of the item, leads to the same target.
    fn to_target(&self, l: &Link) -> bool {
        l.target == self.link.target
            || canonical_id(&l.target) == self.target.id
            || self.key.as_deref() == Some(l.target.trim())
    }

    /// Whether `l`, a link of a version of the item, records the same review of the same
    /// target: also in the form of an earlier tyr, which `check --fix` rewrites where it still
    /// matches.
    fn same(&self, l: &Link) -> bool {
        let (Some(then), Some(now)) = (&l.reviewed, &self.link.reviewed) else {
            return false;
        };
        self.to_target(l)
            && (then == now
                || (review::is_fingerprint(then)
                    && (then.starts_with(now.as_str())
                        || now.starts_with(then.as_str())
                        || review::is_old_form(then) != review::is_old_form(now))
                    && review::matches(self.model, then, self.target)))
    }

    fn typed(&self, ty: &str) -> bool {
        self.types.iter().any(|t| t == ty)
    }

    /// Whether version `it` of the item has the review.
    fn is_in(&self, it: &Item) -> bool {
        (it.links.iter()).any(|l| self.typed(&l.link_type) && self.same(l))
    }

    /// The type under which `old`, the item before `new`, had the review when the link's type
    /// was renamed between them: one that the model does not have any more. Another link to
    /// the target, that either of them has too, is not this one.
    fn renamed_from(&self, model: &Model, old: &Item, new: &[&Item]) -> Option<String> {
        if (old.links.iter()).any(|l| self.typed(&l.link_type) && self.to_target(l)) {
            return None;
        }
        let kept = |ty: &str| {
            (new.iter().flat_map(|n| &n.links)).any(|l| l.link_type == ty && self.same(l))
        };
        (old.links.iter())
            .find(|l| {
                self.same(l)
                    && !kept(&l.link_type)
                    && !model.links.iter().any(|d| d.name == l.link_type)
            })
            .map(|l| l.link_type.clone())
    }
}

/// The items of a version of a file, by id.
type ById<'v> = HashMap<&'v str, Vec<&'v Item>>;

fn by_id(v: &Scanned) -> ById<'_> {
    let mut out = ById::new();
    for it in &v.items {
        out.entry(&it.id).or_default().push(it);
    }
    out
}

/// A walk back through a project's history.
struct Walk<'a> {
    vcs: &'a dyn Vcs,
    model: &'a Model,
    asked: Vec<Asked<'a>>,
    answers: Vec<Option<Recorded>>,
    /// Those without an answer yet, by their item's id, and these hashed.
    left: HashMap<&'a str, Vec<usize>>,
    hashed: HashSet<u64>,
    /// The files their items were in so far.
    paths: HashSet<String>,
    /// The reviews to look for in each commit to come: those a version made on it has from it.
    live: HashMap<String, Rc<BTreeSet<usize>>>,
    reads: ItemReads,
    /// Of each file the version read last, which the next older commit most often left behind.
    last: HashMap<String, (String, Rc<Slices>)>,
    /// The commits where a history that was cut off begins.
    begins: HashSet<String>,
}

impl History {
    /// [`History::recorded`], with what a front end that keeps running remembers.
    fn kept(&self, ws: &Workspace, marks: &[Mark], these: &[usize]) -> Result<Vec<Recorded>> {
        let w = ws.snapshot().world();
        let m = these.first().and_then(|&n| w.member(marks[n].item.project));
        let (Some(kept), Some(m), None) = (&ws.judged, m, &self.at) else {
            return self.recorded(ws, marks, these);
        };
        let (root, as_of) = (
            &m.project.model.root,
            AsOf::now(&*self.vcs, &m.project.model)?,
        );
        let review = |n: usize| -> Review {
            let it = w.item(marks[n].item);
            let l = &it.links[marks[n].link];
            let target = w.item(marks[n].target).id.clone();
            let mark = l.reviewed.clone().unwrap_or_default();
            (it.id.clone(), l.link_type.clone(), target, mark)
        };
        // An item whose id another one has now is not looked up: the files decide that.
        let mut out: Vec<Option<Recorded>> = (these.iter())
            .map(|&n| {
                has_own_id(&m, marks[n].item, w.item(marks[n].item))
                    .then(|| kept.recorded(root, &as_of, &review(n)))
                    .flatten()
            })
            .collect();
        let left: Vec<usize> = (0..these.len()).filter(|&i| out[i].is_none()).collect();
        let ask: Vec<usize> = left.iter().map(|&i| these[i]).collect();
        let mut found = Vec::new();
        for (i, r) in left.into_iter().zip(self.recorded(ws, marks, &ask)?) {
            if r.at.commit.is_some() {
                found.push((review(these[i]), r.clone()));
            }
            out[i] = Some(r);
        }
        if !found.is_empty() {
            kept.keep_recorded(root, &as_of, found);
        }
        Ok(out.into_iter().flatten().collect())
    }

    /// The answers for the `these` of `marks`, all of one project.
    fn recorded(&self, ws: &Workspace, marks: &[Mark], these: &[usize]) -> Result<Vec<Recorded>> {
        let w = ws.snapshot().world();
        let vcs = &*self.vcs;
        let Some(m) = these.first().and_then(|&n| w.member(marks[n].item.project)) else {
            return Ok(Vec::new());
        };
        let model = &m.project.model;
        let mut walk = Walk {
            vcs,
            model,
            asked: Vec::new(),
            answers: vec![None; these.len()],
            left: HashMap::new(),
            hashed: HashSet::new(),
            paths: HashSet::new(),
            live: HashMap::new(),
            reads: ItemReads::default(),
            last: HashMap::new(),
            begins: HashSet::new(),
        };
        for &n in these {
            let mark = marks[n];
            let item = w.item(mark.item);
            walk.asked.push(Asked::of(&w, &mark));
            let i = walk.asked.len() - 1;
            if !has_own_id(&m, mark.item, item) {
                walk.answers[i] = Some(Recorded::unknown("its item has no id of its own"));
            }
        }
        let start = match &self.at {
            Some(c) => Some(c.clone()),
            None => vcs.last_commit()?,
        };
        let Some(start) = start else {
            return Ok(walk.finish(NOT_YET));
        };
        let elsewhere = || -> Result<Vec<FileChange>> {
            match self.at {
                Some(_) => Ok(Vec::new()),
                None => Ok(changes(m.project, vcs, vcs.head(), None)?.files),
            }
        };
        let missing = match self.at {
            Some(_) => "it is not found in the version read",
            None => NOT_YET,
        };
        let mut read = || -> Result<()> {
            walk.begin(&start, elsewhere, missing)?;
            if !walk.left.is_empty() {
                walk.begins = (vcs.begins()?.unwrap_or_default().lines())
                    .map(|l| l.trim().to_string())
                    .collect();
                walk.back(&start)?;
            }
            Ok(())
        };
        // A history that cannot be read whole, as in a partial clone away from its server,
        // fails no list and no report: what it does not tell is said.
        let otherwise = match read() {
            Ok(()) => "it is not found in the history".to_string(),
            Err(e) => format!("the history cannot be read: {}", e.message),
        };
        Ok(walk.finish(&otherwise))
    }
}

/// Whether `item`, `r` of the project `m`, has an id that no other item has.
fn has_own_id(m: &Member, r: ItemRef, item: &Item) -> bool {
    item.raw_id.is_some()
        && !item.id.is_empty()
        && (m.graph.shared_id(&m.project.items, r.item)).is_none()
}

/// Whether `text` has a tag with the id `id`: the tag of the item, not a link to it.
fn has_id(text: &str, id: &str) -> bool {
    text.match_indices(id).any(|(at, _)| {
        let before = text[..at].trim_end_matches(['"', '\'', ' ', '=']);
        before.len() < at && before.ends_with("id") && !before.ends_with("-id")
    })
}

/// Whether `v` holds the fingerprint `mark` in the lines of `it` more often than its links do:
/// in a tag that could not be read.
fn holds_unread(v: &Scanned, it: &Item, mark: &str) -> bool {
    let lines = v.text.lines().skip(it.line.saturating_sub(1));
    let there: usize = (lines.take(it.end_line + 1 - it.line.min(it.end_line)))
        .map(|l| l.matches(mark).count())
        .sum();
    let read = |l: &&Link| l.reviewed.as_deref().is_some_and(|r| r.contains(mark));
    there > it.links.iter().filter(read).count()
}

impl<'a> Walk<'a> {
    fn finish(self, otherwise: &str) -> Vec<Recorded> {
        (self.answers.into_iter())
            .map(|a| a.unwrap_or_else(|| Recorded::unknown(otherwise)))
            .collect()
    }

    /// Find each item in the commit `start`, in its file or in one that `elsewhere` gives,
    /// changed since: a review that is not there is answered with `missing`.
    fn begin(
        &mut self,
        start: &str,
        elsewhere: impl FnOnce() -> Result<Vec<FileChange>>,
        missing: &str,
    ) -> Result<()> {
        let mut by_file: HashMap<&'a str, Vec<usize>> = HashMap::new();
        for (n, a) in self.asked.iter().enumerate() {
            if self.answers[n].is_none() {
                by_file.entry(&a.item.file).or_default().push(n);
            }
        }
        // Moved to another file since the commit, or in none of its files.
        let mut moved: Vec<usize> = Vec::new();
        for (file, these) in by_file {
            crate::stop::here();
            let text = self.vcs.read_at_with_handle(start, file)?.map(|(_, t)| t);
            let stands_for = text.as_deref().is_some_and(review::stands_for_a_file);
            let v = text.map(|t| super::scan_version(self.model, file, t));
            let items = v.as_ref().map(by_id).unwrap_or_default();
            for n in these {
                match items.get(self.asked[n].item.id.as_str()) {
                    Some(its) => self.stands(n, file, its, missing),
                    None if stands_for => {
                        self.answers[n] = Some(Recorded::unknown(STANDS_FOR));
                    }
                    None => moved.push(n),
                }
            }
        }
        if moved.is_empty() {
            return Ok(());
        }
        for f in elsewhere()? {
            crate::stop::here();
            if f.status == FileStatus::Added || !in_project(self.model, &f.path) {
                continue;
            }
            let Some((_, text)) = self.vcs.read_at_with_handle(start, &f.path)? else {
                continue;
            };
            let v = super::scan_version(self.model, &f.path, text);
            let items = by_id(&v);
            moved.retain(|&n| match items.get(self.asked[n].item.id.as_str()) {
                Some(its) => {
                    self.stands(n, &f.path, its, missing);
                    false
                }
                None => true,
            });
        }
        for n in moved {
            self.answers[n] = Some(Recorded::unknown(missing));
        }
        Ok(())
    }

    /// Look for review `n` on from `its`, the item in `file` of the commit it starts at.
    fn stands(&mut self, n: usize, file: &str, its: &[&Item], missing: &str) {
        let a = &mut self.asked[n];
        if !its.iter().any(|it| a.is_in(it)) {
            // Its link's type renamed since the commit.
            let Some(ty) = its
                .iter()
                .find_map(|it| a.renamed_from(self.model, it, &[a.item]))
            else {
                self.answers[n] = Some(Recorded::unknown(missing));
                return;
            };
            a.types.push(ty);
        }
        let id = a.item.id.as_str();
        self.left.entry(id).or_default().push(n);
        self.hashed.insert(item::hash(id));
        self.paths.insert(file.to_string());
    }

    /// Back from commit `start` along the lines each review came by, until it has its answer.
    fn back(&mut self, start: &str) -> Result<()> {
        let all: BTreeSet<usize> = self.left.values().flatten().copied().collect();
        self.live.insert(start.to_string(), Rc::new(all));
        // Git lists a commit after one that was made on it, but where clocks went wrong not
        // after all: what comes to one already passed is looked for in another round.
        while !self.live.is_empty() && !self.left.is_empty() {
            let before = self.live.len();
            let mut any = false;
            for c in self.vcs.every(start)? {
                let c = c?;
                if let Some(these) = self.live.remove(&c.commit.id) {
                    any = true;
                    self.commit(&c, these)?;
                    if self.left.is_empty() {
                        return Ok(());
                    }
                }
            }
            if !any && self.live.len() == before {
                return Ok(());
            }
        }
        Ok(())
    }

    /// Follow the reviews `these`, which commit `c` has: each to one version before it that has
    /// it, or answered with `c` where none does.
    fn commit(&mut self, c: &CommitChanges, these: Rc<BTreeSet<usize>>) -> Result<()> {
        let open = |w: &Self| -> Rc<BTreeSet<usize>> {
            match these.iter().all(|&n| w.answers[n].is_none()) {
                true => these.clone(),
                false => Rc::new(
                    (these.iter().copied())
                        .filter(|&n| w.answers[n].is_none())
                        .collect(),
                ),
            }
        };
        let these = open(self);
        let sides = self.sides(c)?;
        // Which of them each version before lacks in the files it is known to be in.
        let mut lacks = Vec::new();
        for (_, files) in &sides {
            let mut here = BTreeSet::new();
            for f in *files {
                if self.paths.contains(&f.path) {
                    here.extend(self.appear(f, &these)?);
                }
            }
            lacks.push(here);
        }
        // What stands in none of these files may stand in another one.
        if lacks.iter().any(|l| !l.is_empty()) {
            self.answer(c, &sides, &these, &mut lacks)?;
        }
        for ((parent, _), lacks) in sides.iter().zip(&lacks) {
            let Some(parent) = parent else { continue };
            let on = match lacks.is_empty() {
                true => these.clone(),
                false => Rc::new(these.difference(lacks).copied().collect()),
            };
            if on.is_empty() {
                continue;
            }
            match self.live.get_mut(*parent) {
                Some(l) if !Rc::ptr_eq(l, &on) => {
                    *l = Rc::new(l.union(&on).copied().collect());
                }
                Some(_) => {}
                None => {
                    self.live.insert(parent.to_string(), on);
                }
            }
        }
        Ok(())
    }

    /// The versions before commit `c`, each with the files that differ from it; for the first
    /// commit, one that is none.
    fn sides<'c>(&self, c: &'c CommitChanges) -> Result<Vec<Side<'c>>> {
        const SAME: &[FileChange] = &[];
        if c.parents.len() < 2 {
            return Ok(vec![(c.parents.first().map(String::as_str), &c.files)]);
        }
        // Of a merge git leaves out those it is the same as, and does not say which.
        let differs = |f: &&FileChange| f.old != f.new && in_project(self.model, &f.path);
        let mut given = (std::iter::once(&c.files).chain(&c.other_sides))
            .filter_map(|files| Some((files, files.iter().find(differs)?)))
            .peekable();
        let mut out: Vec<Side> = Vec::new();
        for parent in &c.parents {
            let files = match given.peek() {
                Some((files, f)) => {
                    let there = self.vcs.read_at_with_handle(parent, &f.path)?;
                    let there = there.and_then(|(handle, _)| handle);
                    (there == f.old).then_some(files.as_slice())
                }
                None => None,
            };
            if files.is_some() {
                given.next();
            }
            out.push((Some(parent), files.unwrap_or(SAME)));
        }
        Ok(out)
    }

    /// The slices of the version of `path` that `handle` names.
    fn slices(&mut self, path: &str, handle: Option<&str>) -> Result<Rc<Slices>> {
        let Some(handle) = handle else {
            return Ok(Rc::default());
        };
        if let Some((h, s)) = self.last.get(path)
            && h == handle
        {
            return Ok(s.clone());
        }
        let Some(ft) = self.model.file_type_for(&self.model.root.join(path)) else {
            return Ok(Rc::default());
        };
        let Some(text) = self.vcs.read_content(handle)? else {
            return Err(gone(path));
        };
        Ok(Rc::new(slices_of(ft, &text, None)))
    }

    /// Those of the reviews `these` that file `f` has after a commit's change and had not before
    /// it.
    fn appear(&mut self, f: &FileChange, these: &BTreeSet<usize>) -> Result<Vec<usize>> {
        crate::stop::here();
        if !in_project(self.model, &f.path) {
            return Ok(Vec::new());
        }
        let (old, new) = (item::handle(f, false), item::handle(f, true));
        let (before, after) = (self.slices(&f.path, old)?, self.slices(&f.path, new)?);
        if let Some(h) = old {
            (self.last).insert(f.path.clone(), (h.to_string(), before.clone()));
        }
        // Whose lines are the same is the same: no parse for it.
        let has = |s: &Slices, x: &(u64, u64)| s.binary_search(x).is_ok();
        let changed = (after.iter()).any(|x| self.hashed.contains(&x.0) && !has(&before, x));
        if !changed {
            return Ok(Vec::new());
        }
        let now = self.version(new, &f.path)?;
        let then = self.version(old, &f.path)?;
        let now = now.as_deref().map(by_id).unwrap_or_default();
        let then = then.as_deref().map(by_id).unwrap_or_default();
        let mut out = Vec::new();
        for (id, items) in now.iter() {
            let Some(left) = self.left.get(id) else {
                continue;
            };
            for &n in left.iter().filter(|n| these.contains(n)) {
                let a = &self.asked[n];
                let before = then.get(id).is_some_and(|t| t.iter().any(|it| a.is_in(it)));
                if items.iter().any(|it| a.is_in(it)) && !before {
                    out.push(n);
                }
            }
        }
        Ok(out)
    }

    fn version(&mut self, handle: Option<&str>, path: &str) -> Result<Option<Rc<Scanned>>> {
        match handle {
            Some(h) => match self.reads.parsed(self.model, self.vcs, h, path)? {
                None if self
                    .model
                    .file_type_for(&self.model.root.join(path))
                    .is_some() =>
                {
                    Err(gone(path))
                }
                v => Ok(v),
            },
            None => Ok(None),
        }
    }

    /// `lacks` are those of the reviews `these` that each version before commit `c` has not in the
    /// files known: take out what it has in another file, or under a link type renamed since, and
    /// answer with `c` those that none of them has.
    fn answer(
        &mut self,
        c: &CommitChanges,
        sides: &[Side],
        these: &BTreeSet<usize>,
        lacks: &mut [BTreeSet<usize>],
    ) -> Result<()> {
        // The reviews recorded against every version before, and of each looked for whether its
        // item is there.
        let mut written: Option<Counts> = None;
        let mut had_item: HashSet<usize> = HashSet::new();
        let mut unread: HashMap<usize, String> = HashMap::new();
        let mut broken: HashMap<usize, String> = HashMap::new();
        // Of each review, its item as the commit left it.
        let mut as_it_was: HashMap<usize, Arc<Counted>> = HashMap::new();
        for ((_, files), new) in sides.iter().zip(lacks.iter_mut()) {
            let mut counts = Counts::new();
            let mut now = Vec::new();
            let mut then = Vec::new();
            for f in *files {
                crate::stop::here();
                let (old, after) = (item::handle(f, false), item::handle(f, true));
                if !in_project(self.model, &f.path) {
                    continue;
                }
                now.extend(self.version(after, &f.path)?);
                if let Some(v) = self.version(old, &f.path)? {
                    if review::stands_for_a_file(&v.text) {
                        for &n in new.iter() {
                            unread.entry(n).or_insert_with(|| STANDS_FOR.to_string());
                        }
                    }
                    then.push((f.path.clone(), v));
                }
            }
            let after: Vec<ById> = now.iter().map(|v| by_id(v)).collect();
            for v in &now {
                count(v, 1, &mut counts);
            }
            for (path, v) in &then {
                count(v, -1, &mut counts);
                let items = by_id(v);
                new.retain(|&n| {
                    let a = &mut self.asked[n];
                    let id = a.item.id.as_str();
                    let Some(its) = items.get(id) else {
                        if has_id(&v.text, id) {
                            unread.entry(n).or_insert_with(|| cannot_read(path));
                        }
                        return true;
                    };
                    had_item.insert(n);
                    let mut had = its.iter().any(|it| a.is_in(it));
                    if !had {
                        let now: Vec<&Item> = (after.iter())
                            .flat_map(|v| v.get(id).into_iter().flatten().copied())
                            .collect();
                        let from = its
                            .iter()
                            .find_map(|it| a.renamed_from(self.model, it, &now));
                        had = from.is_some();
                        a.types.extend(from);
                    }
                    let mark = a.link.reviewed.as_deref().unwrap_or_default();
                    if !had && its.iter().any(|it| holds_unread(v, it, mark)) {
                        broken.insert(n, cannot_read(path));
                    }
                    if had {
                        self.paths.insert(path.clone());
                    }
                    !had
                });
            }
            // Once for all reviews of one item.
            let mut read: HashMap<*const Item, Arc<Counted>> = HashMap::new();
            for &n in new.iter() {
                let a = &self.asked[n];
                let its =
                    (after.iter()).flat_map(|v| v.get(a.item.id.as_str()).into_iter().flatten());
                if let Some(it) = its.copied().find(|it| a.is_in(it)) {
                    let it = read
                        .entry(std::ptr::from_ref(it))
                        .or_insert_with(|| Arc::new(Counted::of(it)));
                    as_it_was.insert(n, it.clone());
                }
            }
            written = Some(match written {
                None => counts,
                Some(w) => (w.into_iter())
                    .filter_map(|(k, n)| {
                        let n = n.min(*counts.get(&k)?);
                        Some((k, n))
                    })
                    .collect(),
            });
        }
        let new: Vec<usize> = (these.iter().copied())
            .filter(|n| lacks.iter().all(|l| l.contains(n)))
            .collect();
        if new.is_empty() {
            return Ok(());
        }
        // Where no version had the item it may stand in one that is not read here.
        for (_, files) in sides {
            let lone = |n: &&usize| !had_item.contains(*n) && !unread.contains_key(*n);
            let lone: Vec<usize> = new.iter().filter(lone).copied().collect();
            if lone.is_empty() {
                break;
            }
            for f in *files {
                let Some(h) = item::handle(f, false).filter(|_| !in_project(self.model, &f.path))
                else {
                    continue;
                };
                crate::stop::here();
                let text = self.vcs.read_content(h)?.unwrap_or_default();
                for &n in &lone {
                    if has_id(&text, &self.asked[n].item.id) {
                        unread.entry(n).or_insert_with(|| {
                            format!("it came from {}, which tyr does not read here", f.path)
                        });
                    }
                }
            }
        }
        let written = written.unwrap_or_default();
        // A fingerprint of an earlier tyr written anew is no review, and which of them are is not
        // told without the targets as they were: then no number is given.
        let of = |new: bool| -> HashSet<(&str, &str)> {
            (written.iter())
                .filter(|((_, _, r), n)| review::is_old_form(r) != new && (**n > 0) == new)
                .map(|((id, target, _), _)| (id.as_str(), target.as_str()))
                .collect()
        };
        let anew = !of(true).is_disjoint(&of(false));
        let sum: i64 = written.values().filter(|n| **n > 0).sum();
        let together = (!anew).then(|| usize::try_from(sum).unwrap_or(0).max(new.len()));
        for n in new {
            let answer = if self.begins.contains(&c.commit.id) {
                Recorded::unknown(format!(
                    "it was recorded in or before commit {} of {}, where this clone's history begins (`git fetch --unshallow` gets the rest)",
                    c.commit.id.get(..8).unwrap_or(&c.commit.id),
                    day(&c.commit.date)
                ))
            } else if let Some(why) = broken.remove(&n) {
                Recorded::unknown(why)
            } else if let Some(why) = unread.remove(&n).filter(|_| !had_item.contains(&n)) {
                Recorded::unknown(why)
            } else {
                Recorded {
                    at: named(&c.commit, together, !had_item.contains(&n)),
                    then: as_it_was.remove(&n),
                }
            };
            self.answers[n] = Some(answer);
            let id = self.asked[n].item.id.as_str();
            if let Some(left) = self.left.get_mut(id) {
                left.retain(|x| *x != n);
                if left.is_empty() {
                    self.left.remove(id);
                    self.hashed.remove(&item::hash(id));
                }
            }
        }
        Ok(())
    }
}

/// A version that git lists and does not have, as in a partial clone.
fn gone(path: &str) -> crate::Error {
    crate::err!(NotFound, "git does not have an earlier version of {path}")
}

fn cannot_read(path: &str) -> String {
    format!("the version before it, in {path}, has a tag that cannot be read")
}

fn named(c: &Commit, together: Option<usize>, with_item: bool) -> ReviewedIn {
    ReviewedIn {
        commit: Some(c.id.clone()),
        date: Some(c.date.clone()),
        committed: (day(&c.date) != day(&c.committed)).then(|| c.committed.clone()),
        together,
        with_item,
        ..ReviewedIn::default()
    }
}

/// A version before a commit, by its commit's id, and the files that differ from it.
type Side<'c> = (Option<&'c str>, &'c [FileChange]);

/// How many more reviews there are after a commit than before it, by item, target and
/// fingerprint: one moved with its item to another file is none.
type Counts = HashMap<(String, String, String), i64>;

fn count(v: &Scanned, by: i64, counts: &mut Counts) {
    for it in &v.items {
        for l in &it.links {
            if let Some(r) = l.reviewed.as_deref().filter(|r| review::is_fingerprint(r)) {
                let key = (it.id.clone(), canonical_id(&l.target), r.to_string());
                *counts.entry(key).or_default() += by;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::api::Access;
    use crate::api::review::{ReviewArgs, run};
    use crate::vcs::take_runs;
    use crate::vcs::testing::{file_url, git, git_input, has_git};

    const MODEL: &str = "vcs: git
files:
  - {name: markdown, tags: hidden}
items:
  - name: req
    fields: [{name: key, type: string, unique: true}]
  - name: test
links:
  - {name: verifies, from: test, to: [req], review: true}
";

    fn id(n: usize) -> String {
        format!("{n:08x}-1111-4111-8111-111111111111")
    }

    fn req(n: usize) -> String {
        let id = id(n);
        format!(
            "<tyr-item id=\"{id}\" type=\"req\" key=\"R-{n}\">\n\nThe valve {n}.\n\n</tyr-item>\n\n"
        )
    }

    /// Test `n`, an item with a link to requirement `to` that holds the fingerprint `mark`, if any.
    fn tests(n: usize, to: usize, mark: &str) -> String {
        let mark = match mark {
            "" => String::new(),
            m => format!(" reviewed=\"{m}\""),
        };
        format!(
            "<tyr-item id=\"{}\" type=\"test\">\n\nTest {n}.\n\n<tyr-link type=\"verifies\" target=\"{}\"{mark}/>\n\n</tyr-item>\n\n",
            id(0x100 + n),
            id(to)
        )
    }

    /// The fingerprint of requirement `n`.
    fn print(n: usize) -> String {
        let model = Model::from_str(MODEL, Path::new("p"), Path::new("p/tyr-model.yaml")).unwrap();
        let v = super::super::scan_version(&model, "r.md", req(n));
        review::fingerprint(&model, &v.items[0])
    }

    /// A commit: its name, those it is made on (by number, its line first), its day of
    /// January 2026, and all its files beside the model and R-1 and R-2.
    type Step<'t> = (&'t str, &'t [usize], usize, Vec<(&'t str, String)>);

    /// Make `steps` the history of a new project, the last one checked out.
    fn project(model: &str, steps: &[Step]) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        git(d.path(), &["init", "-q", "-b", "main"]);
        let mut s = String::new();
        for (n, (name, on, day, files)) in steps.iter().enumerate() {
            let when = 1_767_268_800 + 86_400 * (day - 1);
            s += &format!(
                "commit refs/heads/main\nmark :{}\nauthor Ana <a@example.com> {when} +0000\ncommitter Bo <b@example.com> {when} +0000\ndata {}\n{name}\n",
                n + 1,
                name.len() + 1
            );
            for (k, p) in on.iter().enumerate() {
                s += &format!("{} :{}\n", ["from", "merge"][k.min(1)], p + 1);
            }
            s += "deleteall\n";
            let own = [
                ("tyr-model.yaml", model.to_string()),
                ("r.md", req(1) + &req(2)),
            ];
            for (path, text) in own.iter().chain(files) {
                s += &format!("M 100644 inline {path}\ndata {}\n{text}\n", text.len());
            }
        }
        git_input(d.path(), &["fast-import", "--quiet"], &s);
        git(d.path(), &["reset", "-q", "--hard", "main"]);
        d
    }

    fn list(dir: &Path) -> Vec<(String, ReviewedIn)> {
        let mut ws = Workspace::open(dir, Access::ReadOnly).unwrap();
        let args = ReviewArgs {
            list: true,
            all: true,
            ..Default::default()
        };
        (run(&mut ws, &args).unwrap().current.into_iter())
            .map(|l| (l.item.title, l.reviewed_in.unwrap()))
            .collect()
    }

    /// Of each reviewed link its item, and the name of the commit found with what is said of it
    /// after its date, or why it is not known.
    fn found(dir: &Path) -> Vec<String> {
        (list(dir).into_iter())
            .map(|(item, r)| {
                let Some(c) = &r.commit else {
                    return format!("{item} {}", r.words());
                };
                let name = git(dir, &["log", "-1", "--format=%s", c]);
                let words = r.words();
                let at = format!(
                    "recorded in commit {} of {}",
                    &c[..8],
                    day(r.date.as_ref().unwrap())
                );
                let rest = words.strip_prefix(&at).expect(&words);
                format!("{item} {}{rest}", name.trim())
            })
            .collect()
    }

    /// <tyr-item id="af20f976-767a-4e29-b74d-676ced123bd1" type="unittest">
    /// The commit named is the one that recorded the review: not one that renamed the file,
    /// moved the item to another file, wrote the line otherwise, changed its text or recorded
    /// the review of another link with the same fingerprint in the same file. Several recorded
    /// together are counted, those a commit only moved are not.
    /// <tyr-link type="verifies" target="c0092e11-3088-47d4-8f2b-bc1191d8991b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_commit_that_recorded_a_review() {
        if !has_git() {
            return;
        }
        let f = &print(1);
        let two = |a: &str, b: &str| tests(1, 1, a) + &tests(2, 1, b);
        let otherwise =
            |t: String| t.replace("type=\"verifies\" target", "type=\"verifies\"\n  target");
        let d = project(
            MODEL,
            &[
                (
                    "made",
                    &[],
                    1,
                    vec![("t.md", two("", "") + &tests(3, 2, ""))],
                ),
                (
                    "first",
                    &[0],
                    2,
                    vec![("t.md", two(f, "") + &tests(3, 2, &print(2)))],
                ),
                (
                    "second",
                    &[1],
                    3,
                    vec![("t.md", two(f, f) + &tests(3, 2, &print(2)))],
                ),
                (
                    "line",
                    &[2],
                    4,
                    vec![("t.md", otherwise(two(f, f)) + &tests(3, 2, &print(2)))],
                ),
                (
                    "renamed",
                    &[3],
                    5,
                    vec![("u.md", two(f, f) + &tests(3, 2, &print(2)))],
                ),
                (
                    "moved",
                    &[4],
                    6,
                    vec![
                        ("u.md", two(f, f)),
                        (
                            "v.md",
                            tests(3, 2, &print(2)).replace("Test 3.", "Test 3, longer."),
                        ),
                    ],
                ),
            ],
        );
        let want = [
            "Test 1. first, one of 2 links",
            "Test 2. second",
            "Test 3, longer. first, one of 2 links; 00000103 changed since (text)",
        ];
        assert_eq!(found(d.path()), want);
        let r = &list(d.path())[0].1;
        let id = git(d.path(), &["log", "--format=%H", "--grep=^first"]);
        let short = &id[..8];
        assert_eq!(
            r.words(),
            format!("recorded in commit {short} of 2026-01-02, one of 2 links")
        );
        assert_eq!(r.short(), format!("recorded 2026-01-02 in {short}"));
        // Moved on in the working tree alone, and a review recorded there alone.
        std::fs::rename(d.path().join("u.md"), d.path().join("w.md")).unwrap();
        assert_eq!(found(d.path()), [want[2], want[0], want[1]]);
        let new = tests(4, 1, f);
        std::fs::write(d.path().join("n.md"), new).unwrap();
        assert_eq!(
            found(d.path())[0],
            "Test 4. when is not known: it is not in the last commit yet"
        );
        assert_eq!(list(d.path())[0].1.short(), "not in a commit yet");
    }

    /// <tyr-item id="0e92b36f-a426-45a9-9bc8-4141df6ded2d" type="unittest">
    /// Through merges a review is followed on the lines it came by: a merge is never named, nor
    /// a commit on a line whose version was not taken. One removed and recorded again is of the
    /// later commit; one that came with its item says so; one rebased says when it was committed.
    /// <tyr-link type="verifies" target="c0092e11-3088-47d4-8f2b-bc1191d8991b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_review_through_merges_and_copies() {
        if !has_git() {
            return;
        }
        let f = &print(1);
        let t = |m: &str| vec![("t.md", tests(1, 1, m))];
        let and = |m: &str| vec![("t.md", tests(1, 1, m)), ("n.md", "Notes.\n".to_string())];
        // Reviewed on a branch, merged beside another change.
        let d = project(
            MODEL,
            &[
                ("made", &[], 1, t("")),
                ("branch", &[0], 2, t(f)),
                ("beside", &[0], 3, and("")),
                ("merge", &[2, 1], 4, and(f)),
            ],
        );
        assert_eq!(found(d.path()), ["Test 1. branch"]);
        // A later line, its review removed again before the merge, gives nothing.
        let d = project(
            MODEL,
            &[
                ("made", &[], 1, t("")),
                ("ours", &[0], 2, t(f)),
                ("theirs", &[0], 3, and(f)),
                ("removed", &[2], 4, and("")),
                ("merge", &[1, 3], 5, and(f)),
            ],
        );
        assert_eq!(found(d.path()), ["Test 1. ours"]);
        let d = project(
            MODEL,
            &[
                ("made", &[], 1, t("")),
                ("first", &[0], 2, t(f)),
                ("away", &[1], 3, t("v2:sha256:0123456789abcdef")),
                ("again", &[2], 4, t(f)),
            ],
        );
        assert_eq!(found(d.path()), ["Test 1. again"]);
        // The item copied under a new id, its mark with it; the first one replaced by it.
        let d = project(
            MODEL,
            &[
                ("made", &[], 1, t("")),
                ("first", &[0], 2, t(f)),
                ("copied", &[1], 3, vec![("t.md", tests(2, 1, f))]),
            ],
        );
        assert_eq!(found(d.path()), ["Test 2. copied, with the item"]);
        assert!(list(d.path())[0].1.short().ends_with(", with the item"));
        let amend = crate::vcs::command_outside_repository("git")
            .args(["-c", "user.name=Bo", "-c", "user.email=b@example.com"])
            .args(["commit", "-q", "--amend", "--no-edit"])
            .env("GIT_COMMITTER_DATE", "2026-02-09T12:00:00Z")
            .current_dir(d.path())
            .status();
        assert!(amend.unwrap().success());
        assert_eq!(
            found(d.path()),
            ["Test 2. copied, committed 2026-02-09, with the item"]
        );
    }

    /// <tyr-item id="6d3c8f04-d208-4945-97ea-5e4e84d81c64" type="unittest">
    /// Where the history does not tell which commit recorded a review, the reason stands in its
    /// place: a shallow clone names the commit it begins with as the latest it can be, a file
    /// that Git LFS keeps elsewhere, an item from a file tyr does not read, and an item without
    /// an id of its own are said, and so is a project without version control.
    /// <tyr-link type="verifies" target="c0092e11-3088-47d4-8f2b-bc1191d8991b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn where_the_commit_is_not_known() {
        if !has_git() {
            return;
        }
        let f = &print(1);
        let not = |dir: &Path| -> String {
            let all = list(dir);
            assert_eq!(all.len(), 1, "{all:?}");
            let r = all.into_iter().next().unwrap().1;
            assert_eq!((&r.commit, &r.date, r.together), (&None, &None, None));
            assert_eq!(
                r.words(),
                format!("when is not known: {}", r.not_known.clone().unwrap())
            );
            r.not_known.unwrap()
        };
        let d = project(
            MODEL,
            &[
                ("made", &[], 1, vec![("t.md", tests(1, 1, ""))]),
                ("first", &[0], 2, vec![("t.md", tests(1, 1, f))]),
                (
                    "later",
                    &[1],
                    3,
                    vec![("t.md", tests(1, 1, f)), ("n.md", "N.\n".into())],
                ),
            ],
        );
        let top = tempfile::tempdir().unwrap();
        let clone = top.path().join("c");
        let (from, to) = (file_url(d.path()), clone.to_str().unwrap());
        git(top.path(), &["clone", "-q", "--depth", "1", &from, to]);
        let head = git(&clone, &["rev-parse", "HEAD"]);
        assert_eq!(
            not(&clone),
            format!(
                "it was recorded in or before commit {} of 2026-01-03, where this clone's history begins (`git fetch --unshallow` gets the rest)",
                &head[..8]
            )
        );
        git(&clone, &["fetch", "-q", "--unshallow"]);
        assert_eq!(found(&clone), ["Test 1. first"]);

        // Git holds a pointer in place of the file.
        let pointer = "version https://git-lfs.github.com/spec/v1\noid sha256:4d7a214614ab2935c943f9e0ff69d22eadbb8f32b1258daaa5e2ca24d17e2393\nsize 12345\n";
        let d = project(MODEL, &[("made", &[], 1, vec![("t.md", pointer.into())])]);
        std::fs::write(d.path().join("t.md"), tests(1, 1, f)).unwrap();
        assert_eq!(not(d.path()), STANDS_FOR);
        let d = project(
            MODEL,
            &[
                ("made", &[], 1, vec![("t.md", pointer.into())]),
                ("text", &[0], 2, vec![("t.md", tests(1, 1, f))]),
            ],
        );
        assert_eq!(not(d.path()), STANDS_FOR);

        // A file the model does not read held the item.
        let d = project(
            MODEL,
            &[
                ("made", &[], 1, vec![("t.txt", tests(1, 1, f))]),
                ("read", &[0], 2, vec![("t.md", tests(1, 1, f))]),
            ],
        );
        assert_eq!(
            not(d.path()),
            "it came from t.txt, which tyr does not read here"
        );

        // Its tag, or that of its link, was broken for a while.
        for (of, to) in [
            ("type=\"test\"", "type=\"test"),
            ("type=\"verifies\"", "type=\"verifies"),
        ] {
            let broken = tests(1, 1, f).replace(of, to);
            let d = project(
                MODEL,
                &[
                    ("made", &[], 1, vec![("t.md", tests(1, 1, f))]),
                    ("broken", &[0], 2, vec![("t.md", broken)]),
                    ("mended", &[1], 3, vec![("t.md", tests(1, 1, f))]),
                ],
            );
            let why = "the version before it, in t.md, has a tag that cannot be read";
            assert_eq!(not(d.path()), why);
        }

        // The project's folder was renamed in its repository; the text of a file that names the
        // item without holding it says nothing.
        let d = tempfile::tempdir().unwrap();
        git(d.path(), &["init", "-q", "-b", "main"]);
        let put = |to: &str| {
            let to = d.path().join(to);
            std::fs::create_dir_all(&to).unwrap();
            std::fs::write(to.join("tyr-model.yaml"), MODEL).unwrap();
            std::fs::write(to.join("r.md"), req(1)).unwrap();
            std::fs::write(to.join("t.md"), tests(1, 1, f)).unwrap();
        };
        let name = |s: &str| {
            git(d.path(), &["add", "-A"]);
            git(d.path(), &["commit", "-qm", s]);
        };
        put("a/p");
        name("made");
        std::fs::rename(d.path().join("a/p"), d.path().join("a/q")).unwrap();
        name("folder");
        assert_eq!(
            not(&d.path().join("a/q")),
            "it came from ../../a/p/t.md, which tyr does not read here"
        );
        std::fs::remove_dir_all(d.path().join("a/q")).unwrap();
        std::fs::write(d.path().join("plan.txt"), format!("Do {}.\n", id(0x101))).unwrap();
        name("gone");
        put("a/r");
        std::fs::write(d.path().join("plan.txt"), "Done.\n").unwrap();
        name("back");
        let r = list(&d.path().join("a/r")).remove(0).1;
        assert!(r.with_item && r.commit.is_some(), "{r:?}");

        // A version that git lists and does not have, as in a partial clone.
        let d = project(
            MODEL,
            &[
                ("made", &[], 1, vec![("t.md", tests(1, 1, ""))]),
                ("first", &[0], 2, vec![("t.md", tests(1, 1, f))]),
                ("text", &[1], 3, vec![("t.md", tests(1, 1, f) + "More.\n")]),
            ],
        );
        git(d.path(), &["config", "uploadpack.allowFilter", "true"]);
        let part = top.path().join("part");
        let (from, to) = (file_url(d.path()), part.to_str().unwrap());
        git(
            top.path(),
            &["clone", "-q", "--filter=blob:none", &from, to],
        );
        drop(d);
        let why = not(&part);
        assert!(why.starts_with("the history cannot be read: "), "{why}");

        let bare = MODEL.replace("vcs: git\n", "");
        let d = project(&bare, &[("made", &[], 1, vec![("t.md", tests(1, 1, f))])]);
        assert_eq!(not(d.path()), "no version control");
    }

    /// <tyr-item id="37185d34-db27-432a-a875-c599b6e0cda1" type="unittest">
    /// A link type renamed since, and a fingerprint of an earlier tyr that `check --fix` wrote
    /// in the present form, are the same review; another link of the item to the same target,
    /// reviewed earlier, is not.
    /// <tyr-link type="verifies" target="c0092e11-3088-47d4-8f2b-bc1191d8991b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_review_written_otherwise_is_the_same() {
        if !has_git() {
            return;
        }
        let f = &print(1);
        let model = MODEL.replace(
            "links:\n",
            "links:\n  - {name: tests, from: test, to: [req], review: true}\n",
        );
        let now = MODEL.replace("name: verifies", "name: tests");
        let renamed = |m: &str| tests(1, 1, m).replace("\"verifies\"", "\"tests\"");
        let d = project(
            &now,
            &[
                ("made", &[], 1, vec![("t.md", tests(1, 1, ""))]),
                ("first", &[0], 2, vec![("t.md", tests(1, 1, f))]),
                ("type", &[1], 3, vec![("t.md", renamed(f))]),
            ],
        );
        assert_eq!(found(d.path()), ["Test 1. first"]);
        // Both links stand beside each other: each has a review of its own.
        let both = |m: &str| {
            let l = format!(
                "<tyr-link type=\"tests\" target=\"{}\"{m}/>\n\n</tyr-item>",
                id(1)
            );
            tests(1, 1, f).replace("</tyr-item>", &l)
        };
        let d = project(
            &model,
            &[
                ("made", &[], 1, vec![("t.md", both(""))]),
                (
                    "second",
                    &[0],
                    2,
                    vec![("t.md", both(&format!(" reviewed=\"{f}\"")))],
                ),
            ],
        );
        assert_eq!(
            found(d.path()),
            ["Test 1. made, with the item", "Test 1. second"]
        );
        // One link removed and the other reviewed since: that is not the first one's review.
        let gone = |t: &str| {
            let at = t.find("<tyr-link type=\"verifies\"").unwrap();
            let end = at + t[at..].find("/>").unwrap() + 2;
            format!("{}{}", &t[..at], &t[end..])
        };
        let last = gone(&both(&format!(" reviewed=\"{f}\"")));
        let d = project(
            &model,
            &[
                ("made", &[], 1, vec![("t.md", both(""))]),
                ("other", &[0], 2, vec![("t.md", gone(&both("")))]),
                ("judged", &[1], 3, vec![("t.md", last.clone())]),
            ],
        );
        assert_eq!(found(d.path()), ["Test 1. judged"]);
        let d = project(
            &model,
            &[
                ("made", &[], 1, vec![("t.md", both(""))]),
                ("judged", &[0], 3, vec![("t.md", last)]),
            ],
        );
        assert_eq!(found(d.path()), ["Test 1. judged"]);
        let m = Model::from_str(MODEL, Path::new("p"), Path::new("p/tyr-model.yaml")).unwrap();
        let v = super::super::scan_version(&m, "r.md", req(1));
        let old = review::older_fingerprint(&m, &v.items[0]);
        assert!(review::is_old_form(&old) && old != *f);
        let d = project(
            MODEL,
            &[
                ("made", &[], 1, vec![("t.md", tests(1, 1, ""))]),
                ("first", &[0], 2, vec![("t.md", tests(1, 1, &old))]),
                ("form", &[1], 3, vec![("t.md", tests(1, 1, f))]),
            ],
        );
        assert_eq!(found(d.path()), ["Test 1. first"]);
        // Another one reviewed in the commit that wrote it anew: how many, is not told.
        let two = |a: &str, b: &str| vec![("t.md", tests(1, 1, a) + &tests(2, 1, b))];
        let d = project(
            MODEL,
            &[
                ("first", &[], 1, two(&old, "")),
                ("second", &[0], 2, two(f, f)),
            ],
        );
        assert_eq!(
            found(d.path()),
            ["Test 1. first, with the item", "Test 2. second"]
        );
    }

    /// <tyr-item id="3421f58a-2105-4bb9-aa56-a6d78a3e1431" type="unittest">
    /// The history is read once for all reviewed links: as many git runs for 40 links in 20
    /// files as for one, and in a front end that keeps running none again for those found.
    /// <tyr-link type="verifies" target="c0092e11-3088-47d4-8f2b-bc1191d8991b"></tyr-link>
    /// <tyr-link type="verifies" target="f40dffaf-c18f-4021-aaa4-b57feb12c263"></tyr-link>
    /// </tyr-item>
    #[test]
    fn as_many_runs_for_many_links() {
        if !has_git() {
            return;
        }
        let f = &print(1);
        let runs = |links: usize| {
            let names: Vec<String> = (0..links.div_ceil(2)).map(|k| format!("t{k}.md")).collect();
            let files = |marked: usize| {
                (names.iter().enumerate())
                    .map(|(k, name)| {
                        let of = |n: usize| match n {
                            n if n >= links => String::new(),
                            n => tests(n, 1, if n < marked { f } else { "" }),
                        };
                        (name.as_str(), of(2 * k) + &of(2 * k + 1))
                    })
                    .collect::<Vec<_>>()
            };
            let d = project(
                MODEL,
                &[
                    ("made", &[], 1, files(0)),
                    ("half", &[0], 2, files(links / 2)),
                    ("all", &[1], 3, files(links)),
                ],
            );
            let _ = take_runs();
            let all = list(d.path());
            let runs = take_runs().len();
            assert_eq!(
                all.iter().filter(|(_, r)| r.commit.is_some()).count(),
                links
            );
            (d, runs)
        };
        let ((_one, few), (d, many)) = (runs(1), runs(40));
        assert_eq!(few, many);
        let mut ws = (Workspace::open(d.path(), Access::ReadOnly).unwrap()).watched();
        let args = ReviewArgs {
            list: true,
            all: true,
            ..Default::default()
        };
        let first = run(&mut ws, &args).unwrap().current;
        let _ = take_runs();
        let again = run(&mut ws, &args).unwrap().current;
        let logs = take_runs()
            .into_iter()
            .filter(|r| r.iter().any(|a| a == "log"));
        assert_eq!(
            logs.filter(|r| r.iter().any(|a| a == "--sparse")).count(),
            0
        );
        for (a, b) in first.iter().zip(&again) {
            assert_eq!(a.reviewed_in, b.reviewed_in);
            assert!(a.reviewed_in.as_ref().unwrap().commit.is_some());
        }
        // A copy of an item takes its id from it, also where the answer was kept.
        std::fs::write(d.path().join("copy.md"), tests(0, 1, f)).unwrap();
        ws.refresh().unwrap();
        let copied = run(&mut ws, &args).unwrap().current;
        let of = (copied.iter()).find(|l| l.item.title == "Test 0.").unwrap();
        assert_eq!(
            of.reviewed_in.as_ref().unwrap().not_known.as_deref(),
            Some("its item has no id of its own")
        );
    }

    /// <tyr-item id="29388853-9d4a-479b-b0ef-5c9596d4ce38" type="unittest">
    /// The review of a link written in another project is looked for in that project's
    /// repository, and the project is named with the commit, unless both are in one repository.
    /// <tyr-link type="verifies" target="c0092e11-3088-47d4-8f2b-bc1191d8991b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_review_in_another_repository() {
        if !has_git() {
            return;
        }
        let f = &print(1);
        let lib = format!("id: x/lib\n{MODEL}");
        let steps = |to: &str| -> Vec<(String, String)> {
            vec![
                (format!("{to}tyr-model.yaml"), lib.clone()),
                (format!("{to}r.md"), req(1)),
                (format!("{to}t.md"), tests(1, 1, f)),
            ]
        };
        let look = |app: &Path| -> ReviewedIn {
            let ws = Workspace::open(app, Access::ReadOnly).unwrap();
            let w = ws.snapshot().world();
            let items = &w.member(1).expect("the library is read").project.items;
            let at = |ty: &str| ItemRef {
                project: 1,
                item: items.iter().position(|i| i.item_type == ty).unwrap(),
            };
            let mark = Mark {
                item: at("test"),
                link: 0,
                target: at("req"),
            };
            recorded(&ws, None, &[mark]).unwrap().remove(0)
        };
        let model = format!("id: x/app\nexternals:\n  - {{id: x/lib, path: ../lib}}\n{MODEL}");
        let d = tempfile::tempdir().unwrap();
        for apart in [true, false] {
            let top = d.path().join(if apart { "two" } else { "one" });
            let (app, of) = (top.join("app"), if apart { "" } else { "lib/" });
            std::fs::create_dir_all(&app).unwrap();
            let lib = top.join("lib");
            let repository = if apart { &lib } else { &top };
            std::fs::create_dir_all(repository).unwrap();
            git(repository, &["init", "-q", "-b", "main"]);
            crate::vcs::testing::commit_all(repository, &[("made".into(), steps(of))]);
            std::fs::write(app.join("tyr-model.yaml"), &model).unwrap();
            if apart {
                git(&app, &["init", "-q", "-b", "main"]);
            }
            let r = look(&app);
            let made = git(repository, &["rev-parse", "HEAD"]);
            assert_eq!(r.commit.as_deref(), Some(made.trim()));
            assert_eq!(r.project.as_deref(), apart.then_some("x/lib"));
            assert_eq!(r.words().contains(" of project x/lib of "), apart, "{r:?}");
        }
    }

    /// A test that names R-1 by key in its text, with a field that counts in a review, one that
    /// does not and a derived one; `links` more links to R-2.
    fn worded(text: &str, rationale: &str, status: &str, more: &str) -> String {
        format!(
            "<tyr-item id=\"{}\" type=\"test\" key=\"T-1\" rationale=\"{rationale}\" status=\"{status}\">\n\n{text} <tyr-ref target=\"R-2\"/>\n\n<tyr-link type=\"verifies\" target=\"{}\" reviewed=\"{}\"/>\n{more}</tyr-item>\n\n",
            id(0x101),
            id(1),
            print(1)
        )
    }

    const WORDED: &str = "  - name: test
    fields:
      - {name: key, type: string, unique: true}
      - {name: rationale, type: string}
      - {name: status, type: string, suspect: false}
      - {name: label, derive: '{key}/{status}'}
";

    /// <tyr-item id="c8150446-4464-4d4d-9aa1-c10e8cbcf010" type="unittest">
    /// With the commit of a review stands what of the link's own item changed since: its text, a
    /// field that counts in a review. A status, a derived field, another link, another key of an
    /// item it names, a review, the line
    /// ends, another file and another way to name the same item in a reference are not told. A
    /// front end that runs on says it of the item as it is at each look, when it changes again,
    /// and back, without a commit; a commit made since and a version read say the same.
    /// <tyr-link type="verifies" target="c0092e11-3088-47d4-8f2b-bc1191d8991b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_of_the_item_changed_since_its_review() {
        if !has_git() {
            return;
        }
        let model = MODEL.replace("  - name: test\n", WORDED);
        let first = worded("Try.", "Why.", "draft", "");
        let d = project(
            &model,
            &[
                ("made", &[], 1, vec![("t.md", first.clone())]),
                (
                    "other",
                    &[0],
                    2,
                    vec![("t.md", first.clone()), ("o.md", tests(9, 2, ""))],
                ),
            ],
        );
        let mut ws = (Workspace::open(d.path(), Access::ReadOnly).unwrap()).watched();
        let all = ReviewArgs {
            list: true,
            all: true,
            ..Default::default()
        };
        let mut look = |text: &str| -> Vec<String> {
            std::fs::write(d.path().join("t.md"), text).unwrap();
            ws.refresh().unwrap();
            let r = run(&mut ws, &all).unwrap();
            assert_eq!(r.current.len(), 1, "the review stands");
            let found = r.current.into_iter().next().unwrap().reviewed_in.unwrap();
            assert!(found.commit.is_some());
            let said = match found.changed_since.is_empty() {
                true => String::new(),
                false => format!("; T-1 changed since ({})", found.changed_since.join(", ")),
            };
            assert!(found.words().ends_with(&format!("with the item{said}")));
            assert!(found.when().ends_with(&format!("with the item{said}")));
            assert!(found.cell().ends_with(&format!("with the item{said}")));
            found.changed_since
        };
        assert_eq!(look(&first), Vec::<String>::new());
        assert_eq!(look(&worded("Try it.", "Why.", "draft", "")), ["text"]);
        let both = worded("Try it.", "Since.", "draft", "");
        assert_eq!(look(&both), ["text", "rationale"]);
        assert_eq!(look(&worded("Try.", "Since.", "draft", "")), ["rationale"]);
        assert_eq!(look(&first), Vec::<String>::new());
        // What is not told.
        let link = format!("<tyr-link type=\"verifies\" target=\"{}\"/>\n", id(2));
        for same in [
            worded("Try.", "Why.", "agreed", ""),
            worded("Try.", "Why.", "draft", &link),
            first.replace('\n', "\r\n"),
            first.replace("target=\"R-2\"", &format!("target=\"{}\"", id(2))),
            first.replace("target=\"R-2\"", "target=\"00000002\""),
        ] {
            assert_eq!(look(&same), Vec::<String>::new(), "{same}");
        }
        // The reference names another item.
        let other = first.replace("target=\"R-2\"", "target=\"R-1\"");
        assert_eq!(look(&other), ["text"]);

        // The item it names gets another key, and the reference follows.
        let reqs = std::fs::read_to_string(d.path().join("r.md")).unwrap();
        let moved = reqs.replace("key=\"R-2\"", "key=\"R-20\"");
        std::fs::write(d.path().join("r.md"), moved).unwrap();
        let follows = first.replace("target=\"R-2\"", "target=\"R-20\"");
        assert_eq!(look(&follows), Vec::<String>::new());
        std::fs::write(d.path().join("r.md"), reqs).unwrap();

        // Committed, moved to another file, and read at a version.
        std::fs::remove_file(d.path().join("t.md")).unwrap();
        std::fs::write(d.path().join("moved.md"), &both).unwrap();
        git(d.path(), &["add", "-A"]);
        git(d.path(), &["commit", "-qm", "reworded"]);
        let now = || list(d.path()).remove(0).1.changed_since;
        assert_eq!(now(), ["text", "rationale"]);
        std::fs::write(d.path().join("moved.md"), &first).unwrap();
        assert_eq!(now(), Vec::<String>::new());
        let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
        let at = |rev: &str| {
            let args = crate::api::report::ReportArgs {
                head: Some(rev.to_string()),
                ..Default::default()
            };
            let r = crate::api::report::report(&ws, &args).unwrap();
            let row = r.reviewed.unwrap().rows.remove(0);
            row.reviewed_in.changed_since
        };
        assert_eq!(at("HEAD"), ["text", "rationale"]);
        assert_eq!(at("HEAD~1"), Vec::<String>::new());
    }

    /// <tyr-item id="4da6028a-7ea0-4f71-ac23-7317009e575a" type="unittest">
    /// Where the commit that recorded the review is not known, nothing is said of what changed
    /// since; a review recorded again after the change is of the item as it was then.
    /// <tyr-link type="verifies" target="c0092e11-3088-47d4-8f2b-bc1191d8991b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn nothing_changed_since_a_later_or_unknown_review() {
        if !has_git() {
            return;
        }
        let f = &print(1);
        let reworded = |mark: &str| tests(1, 1, mark).replace("Test 1.", "Test one.");
        let d = project(
            MODEL,
            &[
                ("judged", &[], 1, vec![("t.md", tests(1, 1, f))]),
                ("taken off", &[0], 2, vec![("t.md", reworded(""))]),
                ("again", &[1], 3, vec![("t.md", reworded(f))]),
            ],
        );
        assert_eq!(found(d.path()), ["Test one. again"]);
        std::fs::write(
            d.path().join("t.md"),
            reworded(f) + &tests(2, 1, f).replace("Test 2.", "New."),
        )
        .unwrap();
        let none = "New. when is not known: it is not in the last commit yet";
        assert_eq!(found(d.path()), ["Test one. again", none]);
        assert_eq!(list(d.path())[1].1.changed_since, Vec::<String>::new());
    }

    /// <tyr-item id="8da619cf-9492-4714-bd1b-dad3387ec59b" type="unittest">
    /// What changed since costs one reading of each item as its commit left it and one of it as it
    /// is, however many links it has and however many commits changed it since.
    /// <tyr-link type="verifies" target="c0092e11-3088-47d4-8f2b-bc1191d8991b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_changed_since_grows_with_the_items() {
        if !has_git() {
            return;
        }
        let f = &print(1);
        let cost = |items: usize, links: usize, commits: usize| {
            let link = format!(
                "<tyr-link type=\"verifies\" target=\"{}\" reviewed=\"{f}\"/>\n",
                id(1)
            );
            let text = |n: usize| -> String {
                (0..items)
                    .map(|k| {
                        (tests(k, 1, f)
                            .replace("</tyr-item>", &(link.repeat(links - 1) + "</tyr-item>")))
                        .replace(&format!("Test {k}."), &format!("Test {k}, wording {n}."))
                    })
                    .collect()
            };
            let names: Vec<String> = (0..=commits).map(|n| format!("c{n}")).collect();
            let on: Vec<[usize; 1]> = (0..=commits).map(|n| [n.wrapping_sub(1)]).collect();
            let steps: Vec<Step> = (0..=commits)
                .map(|n| {
                    let on: &[usize] = if n == 0 { &[] } else { &on[n] };
                    (names[n].as_str(), on, n + 1, vec![("t.md", text(n))])
                })
                .collect();
            let d = project(MODEL, &steps);
            let read = || review::same::broken::COUNTED.with(|n| n.get());
            let before = read();
            let all = list(d.path());
            assert_eq!(all.len(), items * links);
            assert!(all.iter().all(|(_, r)| r.changed_since == ["text"]));
            read() - before
        };
        assert_eq!(cost(4, 1, 2), 8);
        assert_eq!(cost(4, 1, 20), 8, "ten times the commits");
        assert_eq!(cost(4, 16, 2), 8, "16 times the links");
        assert_eq!(cost(64, 1, 2), 128, "16 times the items");
    }
}
