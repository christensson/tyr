//! The commits that changed an item, found by its id: in each commit that touched a file
//! it was in, the item before is compared with the item after, by the rule of the project's
//! log. When it was not in these files before, it is looked for in all the commit changed,
//! and followed into the file it came from (ADR 0007).

use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use memchr::memmem;

use super::{At, ScanCache, Scanned, in_project, item_lines, pair, version};
use crate::api::Workspace;
use crate::api::merge::{self, Merge, NotKept};
use crate::model::{FileType, Model};
use crate::scan::{Item, canonical_id};
use crate::vcs::{Commit, CommitChanges, CommitStream, FileChange, FileStatus, Position, Vcs};
use crate::{Result, err};

/// What following items read of one project's history, kept for the next item: the lists
/// of commits, and of each version of a file where its items are.
#[derive(Default)]
pub(in crate::api) struct ItemReads {
    /// By start (as given), files and `after`.
    listings: HashMap<Listed, Listing>,
    /// The listings whose stream is open, the one opened last at the end.
    open: Vec<Listed>,
    /// By content handle, and whether it was read as Markdown.
    slices: HashMap<(String, bool), Rc<Slices>>,
    /// The one item that is followed (hashed), whose slices are enough to keep.
    only: Option<u64>,
    scans: ScanCache,
    /// All that commits changed ([`whole`]), by id.
    wholes: HashMap<String, Rc<CommitChanges>>,
}

type Listed = (String, Vec<String>, Option<String>);

/// How many listings stay open at once, each a program that runs; one closed is read on
/// from where it was.
const OPEN: usize = 8;

/// How many bytes of file versions are kept parsed (twice as many with the generation
/// before): enough for all the items of long files, not for a whole history of them.
const PARSED: usize = 32 << 20;

/// The commits that touched some files, as far as they were read.
#[derive(Default)]
struct Listing {
    /// The commit it starts at, once it was opened.
    start: String,
    /// How many commits come before the first of `commits`.
    from: usize,
    commits: Vec<Rc<CommitChanges>>,
    stream: Option<CommitStream<'static>>,
    ended: bool,
}

impl ItemReads {
    /// For the history of item `id` alone.
    pub(super) fn of(id: &str) -> ItemReads {
        ItemReads {
            only: Some(hash(id)),
            ..ItemReads::default()
        }
    }

    /// Commit `n` of the listing `key`, which is read from its commit `from` on.
    fn commit(
        &mut self,
        vcs: &dyn Vcs,
        key: &Listed,
        from: usize,
        n: usize,
    ) -> Result<Option<Rc<CommitChanges>>> {
        if self.listings.get(key).is_none_or(|l| l.from > n) {
            let l = Listing {
                start: key.0.clone(),
                from,
                ..Listing::default()
            };
            self.listings.insert(key.clone(), l);
        }
        loop {
            let l = self.listings.get_mut(key).expect("put there above");
            let have = l.from + l.commits.len();
            if n < have {
                return Ok(Some(l.commits[n - l.from].clone()));
            }
            if l.ended {
                return Ok(None);
            }
            if let Some(stream) = &mut l.stream {
                match stream.next() {
                    Some(c) => l.commits.push(Rc::new(c?)),
                    None => (l.ended, l.stream) = (true, None),
                }
                continue;
            }
            let at = (!l.start.is_empty()).then(|| Position {
                start: l.start.clone(),
                read: have,
            });
            let (stream, start) = vcs.touching(&key.1, at.as_ref(), key.2.as_deref())?;
            (l.start, l.stream) = (start, Some(stream));
            self.open.retain(|k| k != key);
            self.open.push(key.clone());
            if self.open.len() > OPEN {
                let first = self.open.remove(0);
                if let Some(l) = self.listings.get_mut(&first) {
                    l.stream = None;
                }
            }
        }
    }

    /// The lines of the item `id` (hashed) in the content `handle` names, hashed: nothing
    /// when it is not there. That two versions have the same tells that the item is the
    /// same; that they differ does not tell that it differs ([`slices`]).
    fn lines(
        &mut self,
        model: &Model,
        vcs: &dyn Vcs,
        handle: Option<&str>,
        path: &str,
        id: u64,
    ) -> Result<Vec<u64>> {
        let Some(handle) = handle else {
            return Ok(Vec::new());
        };
        let Some(ft) = model.file_type_for(&model.root.join(path)) else {
            return Ok(Vec::new());
        };
        let key = (handle.to_string(), ft.is_markdown());
        let found = match self.slices.get(&key) {
            Some(s) => s.clone(),
            None => {
                let text = vcs.read_content(handle)?.unwrap_or_default();
                let s = Rc::new(slices_of(ft, &text, self.only));
                self.slices.insert(key, s.clone());
                s
            }
        };
        let first = found.partition_point(|(k, _)| *k < id);
        Ok((found[first..].iter())
            .take_while(|(k, _)| *k == id)
            .map(|(_, lines)| *lines)
            .collect())
    }

    /// File `path` at commit `commit`, parsed; `handles` keeps which content it had.
    pub(super) fn at_commit(
        &mut self,
        (model, vcs): (&Model, &dyn Vcs),
        handles: &mut HashMap<(String, String), Option<String>>,
        commit: &str,
        path: &str,
    ) -> Result<Option<Rc<Scanned>>> {
        let key = (commit.to_string(), path.to_string());
        let handle = match handles.get(&key) {
            Some(h) => h.clone(),
            None => match vcs.read_at_with_handle(commit, path)? {
                // Nothing to keep it by.
                Some((None, text)) => {
                    return Ok(Some(Rc::new(super::scan_version(model, path, text))));
                }
                read => {
                    let h = read.and_then(|(h, _)| h);
                    handles.insert(key, h.clone());
                    h
                }
            },
        };
        match handle {
            Some(h) => self.parsed(model, vcs, &h, path),
            None => Ok(None),
        }
    }

    /// All that `commit` changed, against each version before it.
    fn whole(&mut self, vcs: &dyn Vcs, commit: &Commit) -> Result<Rc<CommitChanges>> {
        if let Some(c) = self.wholes.get(&commit.id) {
            return Ok(c.clone());
        }
        let c = whole(vcs, commit)?;
        self.wholes.insert(commit.id.clone(), c.clone());
        Ok(c)
    }

    /// The version of file `path` that `handle` names, parsed.
    pub(super) fn parsed(
        &mut self,
        model: &Model,
        vcs: &dyn Vcs,
        handle: &str,
        path: &str,
    ) -> Result<Option<Rc<Scanned>>> {
        if self.scans.bytes() > PARSED {
            self.scans.next_generation();
        }
        version(model, vcs, &mut self.scans, Some(handle), At::Nowhere, path)
    }
}

/// Each item tag's id and the lines it may reach over, both hashed, in order.
pub(super) type Slices = Vec<(u64, u64)>;

/// The [`slices`] of `text`, a version of a file of type `ft`.
pub(super) fn slices_of(ft: &FileType, text: &str, only: Option<u64>) -> Slices {
    match text.contains("<tyr-item") {
        true => slices(text, &ft.format.views(text).scan, only),
        false => Vec::new(),
    }
}

pub(super) fn hash(x: impl Hash) -> u64 {
    let mut h = std::hash::DefaultHasher::new();
    x.hash(&mut h);
    h.finish()
}

/// The slices of `text`, whose tags are looked for in `scan`, its view without the tags in
/// code and strings (as long as it): without a parse, so taken rather too long than too
/// short, and for a tag that may be none too.
/// - The id is any `id="…"` up to the next item tag, whatever stands between (a long tag in
///   a comment has the comment's marks between its attributes).
/// - It ends at the last closing tag before the next opening tag that begins a line, since
///   an item's text may name either tag.
/// - It starts with the comment the tag is in, or the line before (a code fence), and ends
///   with the line after.
///
/// With `only`, the slices of that id.
fn slices(text: &str, scan: &str, only: Option<u64>) -> Slices {
    let (t, s) = (text.as_bytes(), scan.as_bytes());
    let line_start = |i: usize| memchr::memrchr(b'\n', &t[..i]).map_or(0, |n| n + 1);
    let line_end = |i: usize| memchr::memchr(b'\n', &t[i..]).map_or(t.len(), |n| i + n + 1);
    let opens: Vec<usize> = memmem::find_iter(s, b"<tyr-item").collect();
    let closes: Vec<usize> = memmem::find_iter(s, b"</tyr-item").collect();
    let ids: Vec<Vec<u64>> = (opens.iter().enumerate())
        .map(|(n, &open)| {
            let end = opens.get(n + 1).copied().unwrap_or(s.len());
            ids_in(&scan[open + "<tyr-item".len()..end])
        })
        .collect();
    // The openings that begin a line and have an id: where an item before must have ended.
    let begins: Vec<usize> = (opens.iter().zip(&ids))
        .filter(|(o, ids)| {
            !ids.is_empty() && !(t[line_start(**o)..**o].iter()).any(|b| b.is_ascii_alphanumeric())
        })
        .map(|(o, _)| *o)
        .collect();
    let mut out = Slices::new();
    for (&open, mut ids) in opens.iter().zip(ids) {
        ids.retain(|id| only.is_none_or(|only| *id == only));
        if ids.is_empty() {
            continue;
        }
        let next = closes.partition_point(|c| *c < open);
        let end = closes.get(next).map_or(t.len(), |close| {
            let before = begins.get(begins.partition_point(|b| b < close));
            let last = before.map_or(closes.len(), |b| closes.partition_point(|c| c < b));
            line_end(line_end(closes[last - 1]))
        });
        let floor = next.checked_sub(1).map_or(0, |n| closes[n]);
        let mut start = line_start(open);
        let mark =
            |line: usize| (t[line..line_end(line)].iter()).find(|b| !b.is_ascii_whitespace());
        let own = mark(start);
        while start > floor {
            let before = line_start(start - 1);
            let goes_on = mark(before) == own;
            start = before;
            if !goes_on {
                break;
            }
        }
        let lines = hash(&t[start..end]);
        out.extend(ids.into_iter().map(|id| (id, lines)));
    }
    out.sort_unstable();
    out
}

/// The values of all that reads as an `id` attribute in `tag`, canonical and hashed.
fn ids_in(tag: &str) -> Vec<u64> {
    let b = tag.as_bytes();
    let mut out: Vec<u64> = memmem::find_iter(b, b"id")
        .filter_map(|i| {
            let name = |c: &u8| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'.' | b':');
            if i.checked_sub(1).is_some_and(|p| name(&b[p])) {
                return None;
            }
            let value = tag[i + 2..].trim_start().strip_prefix('=')?.trim_start();
            let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
            let (value, _) = value[1..].split_once(quote)?;
            Some(hash(canonical_id(&crate::parse::decode_entities(value))))
        })
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// A commit that changed the item.
pub(in crate::api) struct ItemCommit {
    pub(in crate::api) commit: Commit,
    /// Of a merge, what it did not keep of the item ([`ItemWalk::with_losses`]).
    pub(super) not_kept: Option<NotKept>,
    /// The item after it; `None` when it removed the item.
    pub(super) now: Option<Item>,
    /// The item before it; `None` when it added the item.
    pub(super) was: Option<Item>,
    /// It added the item beside another one of its id: what comes before is the other's.
    beside: bool,
    /// All it changed against each version before it, when that was read.
    whole: Option<Rc<CommitChanges>>,
}

impl ItemCommit {
    /// All it changed in the project against each version before it, more than one for a
    /// merge.
    pub(super) fn sides(&self, model: &Model, vcs: &dyn Vcs) -> Result<Vec<Vec<FileChange>>> {
        let whole = match &self.whole {
            Some(w) => w.clone(),
            None => whole(vcs, &self.commit)?,
        };
        let sides = std::iter::once(&whole.files).chain(&whole.other_sides);
        Ok(sides
            .map(|files| {
                (files.iter())
                    .filter(|c| in_project(model, &c.path))
                    .cloned()
                    .collect()
            })
            .collect())
    }
}

/// All that `commit` changed, against each version before it.
pub(super) fn whole(vcs: &dyn Vcs, commit: &Commit) -> Result<Rc<CommitChanges>> {
    let at = Position {
        start: commit.id.clone(),
        read: 0,
    };
    let (mut commits, _) = vcs.touching(&[], Some(&at), None)?;
    match commits.next().transpose()? {
        Some(c) if c.commit.id == commit.id => Ok(Rc::new(c)),
        _ => Err(err!(
            Internal,
            "commit {} is not where its history starts",
            commit.id
        )),
    }
}

/// The item in one version of the files a commit changed, with its file parsed.
type Found = Option<(Item, Rc<Scanned>)>;

/// Every item of the id, in one version of the files a commit changed.
type Copies = Vec<(Item, Rc<Scanned>)>;

/// The item before and after a commit, and whether it was added beside another one of its id.
type Sides = (Found, Found, bool);

/// Where a walk is, for a later one to go on from.
#[derive(Clone)]
pub(super) struct Place {
    pub(super) at: Position,
    /// The files the item was in so far.
    pub(super) paths: Vec<String>,
    /// How many of the commits found when the next one is read were given already
    /// ([`ItemWalk::learn`]).
    pub(super) given: usize,
    /// The key of the item there, when it is known to share its id with another item.
    pub(super) key: Option<String>,
}

/// The commits that changed an item, newest first ([`ItemWalk::next`]).
pub(in crate::api) struct ItemWalk<'a> {
    model: &'a Model,
    vcs: &'a dyn Vcs,
    reads: &'a mut ItemReads,
    id: &'a str,
    hashed: u64,
    /// The files the item was in so far, in order: which commits are read.
    paths: Vec<String>,
    /// The start its listing is kept by: as given, so that the next item finds it.
    start: String,
    at: Position,
    /// The commit of the listing it began with.
    from: usize,
    after: Option<String>,
    /// Commits found together, to be given one by one ([`ItemWalk::learn`]).
    found: VecDeque<ItemCommit>,
    /// Where they were found, while some are left.
    found_at: Option<Place>,
    /// How many of the first ones found together an earlier walk gave.
    given: usize,
    /// List also the merges that did not keep a change of the item, with what they lost.
    lost: Option<Lost<'a>>,
    /// The item as the commits given so far found it: where several have its id, which it is.
    item: Option<Item>,
    /// The key it has there, once it is known to share its id.
    key: Option<String>,
    /// What comes before is another item's.
    ended: bool,
}

/// The project whose items a loss is told of, and what was found by merge.
struct Lost<'a> {
    ws: &'a Workspace,
    by_merge: HashMap<String, Option<NotKept>>,
}

impl<'a> ItemWalk<'a> {
    /// The same walk, that also gives each merge which did not keep a change of the item
    /// ([`ItemCommit::not_kept`]), though the item is there as on one of its sides.
    pub(super) fn with_losses(mut self, ws: &'a Workspace) -> ItemWalk<'a> {
        self.lost = Some(Lost {
            ws,
            by_merge: HashMap::new(),
        });
        self
    }

    /// The same walk, of the item that is `it` in the newest version: of several items with its
    /// id only this one is followed. `apart`: it is known to share its id.
    pub(in crate::api) fn of(mut self, it: &Item, apart: bool) -> ItemWalk<'a> {
        self.item = Some(it.clone());
        if apart && self.key.is_none() {
            self.key = crate::graph::key_in(self.model, it);
        }
        self
    }

    /// The commits that changed item `id`, from commit `start` (else the last one), where it
    /// is in one of `paths`.
    pub(in crate::api) fn new(
        (model, vcs): (&'a Model, &'a dyn Vcs),
        reads: &'a mut ItemReads,
        id: &'a str,
        paths: Vec<String>,
        start: Option<&str>,
    ) -> ItemWalk<'a> {
        let at = Position {
            start: start.unwrap_or_default().to_string(),
            read: 0,
        };
        let place = Place {
            at,
            paths,
            given: 0,
            key: None,
        };
        ItemWalk::from((model, vcs), reads, id, place, None)
    }

    /// [`ItemWalk::new`] from a position an earlier walk reached ([`ItemWalk::position`]);
    /// with `after`, only the commits not in that commit's own history.
    pub(super) fn from(
        (model, vcs): (&'a Model, &'a dyn Vcs),
        reads: &'a mut ItemReads,
        id: &'a str,
        place: Place,
        after: Option<String>,
    ) -> ItemWalk<'a> {
        let Place {
            at,
            mut paths,
            given,
            key,
        } = place;
        paths.sort();
        paths.dedup();
        ItemWalk {
            model,
            vcs,
            reads,
            id,
            hashed: hash(id),
            paths,
            start: at.start.clone(),
            from: at.read,
            at,
            after,
            found: VecDeque::new(),
            found_at: None,
            given,
            lost: None,
            item: None,
            key,
            ended: false,
        }
    }

    /// Where a later walk goes on from.
    pub(super) fn position(&self) -> Place {
        self.found_at.clone().unwrap_or_else(|| Place {
            at: self.at.clone(),
            paths: self.paths.clone(),
            given: self.given,
            key: self.key.clone(),
        })
    }

    /// Commit `n` of those that touched the item's files.
    fn commit(&mut self, n: usize) -> Result<Option<Rc<CommitChanges>>> {
        let key = (self.start.clone(), self.paths.clone(), self.after.clone());
        let found = self.reads.commit(self.vcs, &key, self.from, n)?;
        if self.at.start.is_empty() {
            self.at.start.clone_from(&self.reads.listings[&key].start);
        }
        Ok(found)
    }

    /// The next older commit that changed the item; `None` at the end of its history.
    pub(in crate::api) fn next(&mut self) -> Result<Option<ItemCommit>> {
        loop {
            if let Some(found) = self.found.pop_front() {
                match &mut self.found_at {
                    Some(place) if !self.found.is_empty() => place.given += 1,
                    place => *place = None,
                }
                if let Some(it) = found.was.as_ref().or(found.now.as_ref()) {
                    self.item = Some(it.clone());
                    if self.key.is_some() {
                        self.key = crate::graph::key_in(self.model, it);
                    }
                }
                if found.beside {
                    self.ended = true;
                    self.found.clear();
                }
                return Ok(Some(found));
            }
            if self.ended {
                return Ok(None);
            }
            let place = self.position();
            let Some(c) = self.commit(self.at.read)? else {
                return Ok(None);
            };
            self.at.read += 1;
            let mut learnt = Vec::new();
            let found = self.compare(&c, &mut learnt)?;
            learnt.retain(|p| !self.paths.contains(p));
            if !learnt.is_empty() {
                self.learn(&c.commit.id, learnt)?;
            }
            self.found.extend(found);
            let given = std::mem::take(&mut self.given).min(self.found.len());
            self.found.drain(..given);
            self.found_at = (!self.found.is_empty()).then_some(Place { given, ..place });
        }
    }

    /// Go on after commit `c` with the files `learnt` there too. The commits before `c`
    /// that touched them were not read, and one may have changed the item in a branch that
    /// still had it there: these go into `found`. What the files known before showed was
    /// given already.
    fn learn(&mut self, c: &str, mut learnt: Vec<String>) -> Result<()> {
        let known = self.paths.clone();
        self.start.clone_from(&self.at.start);
        while !learnt.is_empty() {
            self.paths.append(&mut learnt);
            self.paths.sort();
            self.paths.dedup();
            (self.from, self.at.read) = (0, 0);
            self.found.clear();
            loop {
                let Some(passed) = self.commit(self.at.read)? else {
                    return Err(err!(Internal, "commit {c} is lost"));
                };
                self.at.read += 1;
                if passed.commit.id == c {
                    break;
                }
                let mut files = std::iter::once(&passed.files)
                    .chain(&passed.other_sides)
                    .flatten();
                if files.all(|f| known.contains(&f.path)) {
                    continue;
                }
                let Some(found) = self.compare(&passed, &mut learnt)? else {
                    continue;
                };
                let mut before = CommitChanges::clone(&passed);
                for side in std::iter::once(&mut before.files).chain(&mut before.other_sides) {
                    side.retain(|f| known.contains(&f.path));
                }
                if self.compare(&Rc::new(before), &mut Vec::new())?.is_none() {
                    self.found.push_back(found);
                }
            }
            learnt.retain(|p| !self.paths.contains(p));
        }
        Ok(())
    }

    /// What commit `c` did to the item: `None` when it is the same as before. A merge
    /// changed it when it differs from every version joined ([`super::of_the_commit`]).
    /// The files it was in before go into `learnt`.
    fn compare(
        &mut self,
        c: &Rc<CommitChanges>,
        learnt: &mut Vec<String>,
    ) -> Result<Option<ItemCommit>> {
        let sides = |c: &CommitChanges| -> Vec<Vec<FileChange>> {
            std::iter::once(&c.files)
                .chain(&c.other_sides)
                .cloned()
                .collect()
        };
        let mut found = Vec::new();
        let mut elsewhere = false;
        for files in sides(c) {
            let (old, new, beside) = self.versions(&files)?;
            elsewhere |= old.is_some() != new.is_some() || self.is_another(&old, &new);
            found.push((old, new, beside));
        }
        let mut all = None;
        if elsewhere {
            let c = self.reads.whole(self.vcs, &c.commit)?;
            let merge = !c.other_sides.is_empty();
            found.clear();
            for files in sides(&c) {
                found.push(self.versions_anywhere(&files, merge, learnt)?);
            }
            all = Some(c);
        }
        let changed = found.iter().all(|(old, new, _)| match (old, new) {
            (None, None) => false,
            (Some((old, before)), Some((new, now))) => {
                old.file != new.file || !item_lines(before, old).eq(item_lines(now, new))
            }
            _ => true,
        });
        let not_kept = match c.other_sides.is_empty() {
            true => None,
            false => self.not_kept(all.as_ref().unwrap_or(c), changed)?,
        };
        Ok((changed || not_kept.is_some()).then(|| ItemCommit {
            not_kept,
            commit: c.commit.clone(),
            beside: found.iter().all(|(.., beside)| *beside),
            was: (found.iter()).find_map(|(old, ..)| Some(old.as_ref()?.0.clone())),
            now: found.into_iter().find_map(|(_, new, _)| Some(new?.0)),
            whole: all,
        }))
    }

    /// What merge `c` did not keep of the item, when that is asked. A merge that has it as a
    /// branch changed it, the other one having left it alone, is told by the versions the
    /// branches began at: most are, for one question more.
    fn not_kept(&mut self, c: &CommitChanges, changed: bool) -> Result<Option<NotKept>> {
        let Some(lost) = &self.lost else {
            return Ok(None);
        };
        let ws = lost.ws;
        if let Some(known) = lost.by_merge.get(&c.commit.id) {
            return Ok(known.clone());
        }
        let look = changed || self.a_side_changed_it(c)?;
        let found = match look {
            true => {
                let merge = Merge::Commit(&c.commit.id);
                let of = merge::not_kept(ws, self.vcs, merge, Some(self.id))?;
                // Where it is not known, only the list of all it kept says so.
                of.filter(|n| n.unknown.is_none())
            }
            false => None,
        };
        if let Some(lost) = &mut self.lost {
            lost.by_merge.insert(c.commit.id.clone(), found.clone());
        }
        Ok(found)
    }

    /// Whether a branch that merge `c` joined, which has the item other than the merge, had
    /// changed it; also true where that is not told by the files it is known to be in.
    fn a_side_changed_it(&mut self, c: &CommitChanges) -> Result<bool> {
        let mut differ = Vec::new();
        for (n, files) in std::iter::once(&c.files).chain(&c.other_sides).enumerate() {
            let (mut old, mut new) = (Vec::new(), Vec::new());
            for f in files.iter().filter(|f| in_project(self.model, &f.path)) {
                old.extend(self.lines(f, false)?);
                new.extend(self.lines(f, true)?);
            }
            if old != new {
                differ.push((n, old));
            }
        }
        if differ.is_empty() {
            return Ok(false);
        }
        let (_, joined) = self.vcs.made_on(&c.commit.id)?;
        if joined.len() != 1 + c.other_sides.len() {
            return Ok(true);
        }
        for (n, old) in differ {
            for (_, other) in joined.iter().enumerate().filter(|(k, _)| *k != n) {
                let bases = self.vcs.common(&joined[n], other)?.unwrap_or_default();
                if bases.is_empty() || old.is_empty() {
                    return Ok(true);
                }
                for base in bases {
                    let mut was = Vec::new();
                    for path in &self.paths {
                        let Some(ft) = self.model.file_type_for(&self.model.root.join(path)) else {
                            continue;
                        };
                        if let Some(text) = self.vcs.read_at(Some(&base), path)? {
                            let of = slices_of(ft, &text, Some(self.hashed));
                            was.extend(of.into_iter().map(|(_, lines)| lines));
                        }
                    }
                    if was != old {
                        return Ok(true);
                    }
                }
            }
        }
        Ok(false)
    }

    /// The item before and after the change of `files`, neither when it is the same there.
    fn versions(&mut self, files: &[FileChange]) -> Result<Sides> {
        let mut same = true;
        for c in files.iter().filter(|c| in_project(self.model, &c.path)) {
            same = same && self.lines(c, false)? == self.lines(c, true)?;
        }
        if same {
            return Ok((None, None, false));
        }
        let old = self.copies_in(files.iter(), false)?;
        let new = self.copies_in(files.iter(), true)?;
        Ok(self.followed(old, new))
    }

    /// The item before and after the change of `files`, which are all a commit changed: in
    /// the files it is known to be in, else in any other. Each file it is found in goes
    /// into `learnt`. In a `merge` every version is read: one that has the item twice says
    /// so in the files against one side only.
    fn versions_anywhere(
        &mut self,
        files: &[FileChange],
        merge: bool,
        learnt: &mut Vec<String>,
    ) -> Result<Sides> {
        let (known, others): (Vec<&FileChange>, Vec<&FileChange>) =
            files.iter().partition(|c| self.paths.contains(&c.path));
        let mut found = [Copies::new(), Copies::new()];
        // The other files it was found in, when it was not in those it is known to be in.
        let mut came = [Vec::new(), Vec::new()];
        for (n, side) in found.iter_mut().enumerate() {
            let new = n == 1;
            if merge {
                *side = self.copies_in(files.iter(), new)?;
                continue;
            }
            *side = self.copies_in(known.iter().copied(), new)?;
            if side.is_empty() {
                *side = self.copies_in(others.iter().copied(), new)?;
                came[n] = side.iter().map(|(it, _)| it.file.clone()).collect();
            }
        }
        // Where these files do not say what became of the item, one of the others may have it: it
        // came into the file of another item of its id, or went from there.
        let pair = self.followed(found[0].clone(), found[1].clone());
        if !merge && (pair.0.is_some() != pair.1.is_some() || self.is_another(&pair.0, &pair.1)) {
            for (n, side) in found
                .iter_mut()
                .enumerate()
                .filter(|(n, _)| came[*n].is_empty())
            {
                side.extend(self.copies_in(others.iter().copied(), n == 1)?);
            }
        }
        // An item of this id that one of these files has in both versions is another one.
        for (n, came) in came.into_iter().enumerate() {
            let there = others.iter().filter(|c| came.contains(&c.path)).copied();
            for x in self.copies_in(there, n == 0)? {
                let side = &mut found[1 - n];
                if !side
                    .iter()
                    .any(|(it, _)| it.file == x.0.file && it.line == x.0.line)
                {
                    side.push(x);
                }
            }
        }
        let shared = found.iter().any(|side| side.len() > 1);
        if !shared {
            learnt.extend(found.iter().flatten().map(|(it, _)| it.file.clone()));
        }
        let there: Vec<Item> = match shared {
            true => found.iter().flatten().map(|(it, _)| it.clone()).collect(),
            false => Vec::new(),
        };
        let [old, new] = found;
        let (old, new, beside) = self.followed(old, new);
        if let Some((its, _)) = new.as_ref().or(old.as_ref()).filter(|_| shared) {
            let all = there
                .iter()
                .filter(|it| !pair::called_otherwise(self.model, it, its));
            learnt.extend(all.map(|it| it.file.clone()));
        }
        Ok((old, new, beside))
    }

    /// Whether the item before and after a commit has two keys: it got another one, or these are
    /// two items of one id.
    fn is_another(&self, old: &Found, new: &Found) -> bool {
        let both = old.as_ref().zip(new.as_ref());
        both.is_some_and(|((a, _), (b, _))| pair::called_otherwise(self.model, a, b))
    }

    /// Of the items of this id before and after a commit, the one that is followed.
    fn followed(&mut self, mut old: Copies, mut new: Copies) -> Sides {
        let model = self.model;
        if old.len() < 2 && new.len() < 2 {
            let (old, new) = (old.pop(), new.pop());
            // One with another key, where the item is known to share its id, is the other one.
            let Some(key) = &self.key else {
                return (old, new, false);
            };
            let other = |(it, _): &(Item, Rc<Scanned>)| {
                crate::graph::key_in(model, it).is_some_and(|k| k != *key)
            };
            return match (old, new) {
                (Some(old), Some(new)) if other(&new) => match other(&old) {
                    true => (None, None, false),
                    // It went, and the other one came into its file.
                    false => (Some(old), None, false),
                },
                (Some(one), None) | (None, Some(one)) if other(&one) => (None, None, false),
                sides => (sides.0, sides.1, false),
            };
        }
        let all = |side: &Copies| -> Vec<Item> { side.iter().map(|(it, _)| it.clone()).collect() };
        let (was, is) = (all(&old), all(&new));
        let paired = pair::pair(&pair::copies(model, &was), &pair::copies(model, &is));
        let which = |all: &[&Item]| match &self.item {
            Some(known) => pair::which(model, all.iter().copied(), known, self.key.as_deref()),
            None => (!all.is_empty()).then_some(0),
        };
        let now = which(&is.iter().collect::<Vec<_>>());
        let before = match now {
            Some(j) => (paired.both.iter()).find_map(|&(i, n)| (n == j).then_some(i)),
            // Gone by this commit, unless each of these is there after it too.
            None => {
                let gone: Vec<&Item> = paired.before.iter().map(|&i| &was[i]).collect();
                which(&gone).map(|n| paired.before[n])
            }
        };
        let beside = now.is_some() && before.is_none() && !old.is_empty();
        let (old, new) = (
            before.map(|i| old.swap_remove(i)),
            now.map(|j| new.swap_remove(j)),
        );
        if let Some((it, _)) = new.as_ref().or(old.as_ref()) {
            self.key = crate::graph::key_in(model, it);
        }
        (old, new, beside)
    }

    /// Every item of this id in the version before the change of `files`, or in the `new` one.
    fn copies_in<'f>(
        &mut self,
        files: impl Iterator<Item = &'f FileChange>,
        new: bool,
    ) -> Result<Copies> {
        let mut found = Copies::new();
        for c in files {
            let Some(handle) = handle(c, new) else {
                continue;
            };
            if !in_project(self.model, &c.path) || self.lines(c, new)?.is_empty() {
                continue;
            }
            if let Some(v) = (self.reads).parsed(self.model, self.vcs, handle, &c.path)? {
                let its = v.items.iter().filter(|it| it.id == self.id);
                found.extend(its.map(|it| (it.clone(), v.clone())));
            }
        }
        Ok(found)
    }

    /// The item's lines in one version of a changed file, hashed.
    fn lines(&mut self, c: &FileChange, new: bool) -> Result<Vec<u64>> {
        (self.reads).lines(self.model, self.vcs, handle(c, new), &c.path, self.hashed)
    }
}

/// The content of a changed file before the change, or the `new` one.
pub(super) fn handle(c: &FileChange, new: bool) -> Option<&str> {
    match new {
        true => c.new.as_deref().filter(|_| c.status != FileStatus::Deleted),
        false => c.old.as_deref().filter(|_| c.status != FileStatus::Added),
    }
}

#[cfg(test)]
mod tests {
    use super::super::{LogArgs, LogResult, log};
    use super::*;
    use crate::api::{Access, Workspace};
    use crate::vcs::testing::{git, git_input, has_git};
    use std::path::Path;

    const MODEL: &str = concat!(
        "vcs: git\n",
        "items:\n",
        "  - {name: req, files: [markdown], fields: [{name: key, type: string, unique: true}, {name: status, type: string}]}\n",
        "  - {name: test, files: [py], fields: [{name: key, type: string, unique: true}, {name: status, type: string}]}\n",
    );

    fn id(c: char) -> String {
        format!("{c}{c}{c}{c}{c}{c}{c}{c}-1111-4111-8111-111111111111")
    }

    /// Part of a file: an item, by its letter and text, or for `#` a heading.
    type Part<'t> = (char, &'t str);

    fn markdown(parts: &[Part]) -> String {
        (parts.iter())
            .map(|(c, text)| match c {
                '#' => format!("## {text}\n\n"),
                _ => format!(
                    "<tyr-item id=\"{}\" type=\"req\">\n\n### Item {c}\n\n{text}\n\n</tyr-item>\n\n",
                    id(*c)
                ),
            })
            .collect()
    }

    fn python(parts: &[Part]) -> String {
        (parts.iter())
            .map(|(c, text)| match c {
                '#' => format!("# {text}\n\n"),
                _ => format!(
                    "# <tyr-item id=\"{}\"\n#   type=\"test\">\n# Item {c}\n# {text}\n# </tyr-item>\ndef test_{c}():\n    assert run()\n\n",
                    id(*c)
                ),
            })
            .collect()
    }

    /// A commit: its summary, those before it (by number) and all its files.
    type Step = (&'static str, Vec<usize>, Vec<(String, String)>);

    /// Make `steps` the history of `dir`, a minute apart, the last one checked out.
    fn make(dir: &Path, steps: &[Step]) {
        git(dir, &["init", "-q"]);
        // What a user may have set changes no log.
        git(dir, &["config", "log.follow", "true"]);
        git(dir, &["config", "log.diffMerges", "none"]);
        let mut s = String::new();
        for (n, (summary, before, files)) in steps.iter().enumerate() {
            s += &format!(
                "commit refs/heads/main\nmark :{}\ncommitter t <t@example.com> {} +0000\ndata {}\n{summary}\n",
                n + 1,
                1_700_000_000 + 60 * n,
                summary.len() + 1
            );
            for (k, b) in before.iter().enumerate() {
                let word = if k == 0 { "from" } else { "merge" };
                s += &format!("{word} :{}\n", b + 1);
            }
            s += "deleteall\n";
            for (path, text) in files {
                s += &format!("M 100644 inline {path}\ndata {}\n{text}\n", text.len());
            }
        }
        // Each commit may start anywhere: the branch is set by force.
        git_input(dir, &["fast-import", "--quiet", "--force"], &s);
        git(dir, &["symbolic-ref", "HEAD", "refs/heads/main"]);
        git(dir, &["reset", "-q", "--hard", "main"]);
    }

    fn item_log(ws: &Workspace, args: LogArgs) -> LogResult {
        let args = LogArgs {
            item: Some(id('a')),
            ..args
        };
        log(ws, &args).unwrap()
    }

    fn summaries(r: &LogResult) -> Vec<String> {
        r.commits.iter().map(|c| c.commit.summary.clone()).collect()
    }

    /// The commits the project's log lists with item `a`.
    fn of_the_project(ws: &Workspace) -> Vec<String> {
        let args = LogArgs {
            limit: Some(1000),
            ..Default::default()
        };
        (log(ws, &args).unwrap().commits.iter())
            .filter(|c| c.changed.iter().any(|c| c.item.id == id('a')))
            .map(|c| c.commit.summary.clone())
            .collect()
    }

    /// Ways an item moves, by name, with the summaries of the commits that changed item `a`,
    /// and whether the project's log names more ([`super`]'s limit).
    fn layouts(
        write: fn(&[Part]) -> String,
        ext: &str,
    ) -> Vec<(&'static str, Vec<Step>, Vec<&'static str>, bool)> {
        let files = |all: &[(&str, &[Part])]| -> Vec<(String, String)> {
            let mut files = vec![("tyr-model.yaml".to_string(), MODEL.to_string())];
            files.extend((all.iter()).map(|(f, parts)| (format!("{f}.{ext}"), write(parts))));
            files
        };
        // Chapters of one file, with the text of `a` and of `b`.
        let one = |a, b| {
            vec![('#', "One"), ('b', b), ('c', "text c")]
                .into_iter()
                .chain([('#', "Two"), ('a', a), ('d', "text d")])
                .collect::<Vec<Part>>()
        };
        let moved = |a, b| {
            vec![('#', "Two"), ('a', a), ('d', "text d")]
                .into_iter()
                .chain([('#', "One"), ('b', b), ('c', "text c")])
                .collect::<Vec<Part>>()
        };
        let r = |parts: &[Part]| files(&[("r", parts)]);
        let rs = |r: &[Part], s: &[Part]| files(&[("r", r), ("s", s)]);
        let bac = |a| [('b', "one"), ('a', a), ('c', "x")];
        let bc = [('b', "one"), ('c', "x")];
        vec![
            (
                "a chapter moved over the item",
                vec![
                    ("start", vec![], r(&one("old", "one"))),
                    ("edit a", vec![0], r(&one("new", "one"))),
                    ("edit b", vec![1], r(&one("new", "two"))),
                    ("move chapter", vec![2], r(&moved("new", "two"))),
                ],
                vec!["edit a", "start"],
                false,
            ),
            (
                "to another file, then edited there",
                vec![
                    ("start", vec![], r(&bac("old"))),
                    ("edit a", vec![0], r(&bac("new"))),
                    ("move", vec![1], rs(&bc, &[('d', "x"), ('a', "new")])),
                    ("edit in s", vec![2], rs(&bc, &[('d', "x"), ('a', "newer")])),
                ],
                vec!["edit in s", "move", "edit a", "start"],
                false,
            ),
            (
                "a file split in two",
                vec![
                    ("start", vec![], r(&bac("old"))),
                    ("edit a", vec![0], r(&bac("new"))),
                    (
                        "split",
                        vec![1],
                        files(&[("p", &[('b', "one")]), ("q", &[('a', "new"), ('c', "x")])]),
                    ),
                ],
                vec!["split", "edit a", "start"],
                false,
            ),
            (
                "a file renamed",
                vec![
                    ("start", vec![], r(&bac("old"))),
                    ("edit a", vec![0], r(&bac("new"))),
                    ("rename", vec![1], files(&[("q", &bac("new"))])),
                ],
                vec!["rename", "edit a", "start"],
                false,
            ),
            (
                "moved on main, edited on a side",
                vec![
                    ("start", vec![], r(&one("old", "one"))),
                    ("edit a (side)", vec![0], r(&one("new", "one"))),
                    ("move chapter", vec![0], r(&moved("old", "one"))),
                    ("Merge", vec![2, 1], r(&moved("new", "one"))),
                ],
                vec!["edit a (side)", "start"],
                false,
            ),
            (
                "to another file on main, edited on a side",
                vec![
                    ("start", vec![], r(&bac("old"))),
                    ("edit a (side)", vec![0], r(&bac("new"))),
                    ("move", vec![0], rs(&bc, &[('a', "old")])),
                    ("Merge", vec![2, 1], rs(&bc, &[('a', "new")])),
                ],
                vec!["Merge", "move", "edit a (side)", "start"],
                false,
            ),
            (
                "to another file on main, deleted on a side that went on in the old one",
                vec![
                    ("start", vec![], r(&bac("old"))),
                    ("move", vec![0], rs(&bc, &[('a', "old")])),
                    ("edit a (side)", vec![0], r(&bac("new"))),
                    ("edit a again (side)", vec![2], r(&bac("newer"))),
                    ("delete (side)", vec![3], r(&bc)),
                    ("Merge", vec![1, 4], rs(&bc, &[('a', "old")])),
                    ("edit in s", vec![5], rs(&bc, &[('a', "last")])),
                ],
                vec![
                    "edit in s",
                    "Merge",
                    "delete (side)",
                    "edit a again (side)",
                    "edit a (side)",
                    "move",
                    "start",
                ],
                false,
            ),
            (
                "to two files on two branches, one of them kept",
                vec![
                    ("start", vec![], r(&bac("old"))),
                    (
                        "to u (side)",
                        vec![0],
                        files(&[("r", &bc), ("u", &[('a', "old")])]),
                    ),
                    (
                        "edit in u (side)",
                        vec![1],
                        files(&[("r", &bc), ("u", &[('a', "new")])]),
                    ),
                    ("to s", vec![0], rs(&bc, &[('a', "old")])),
                    ("Merge", vec![3, 2], rs(&bc, &[('a', "old")])),
                ],
                vec!["Merge", "to s", "edit in u (side)", "to u (side)", "start"],
                false,
            ),
            (
                "left twice by a merge, then one taken out",
                vec![
                    ("start", vec![], r(&bac("old"))),
                    ("move (side)", vec![0], rs(&bc, &[('a', "old")])),
                    ("edit in s (side)", vec![1], rs(&bc, &[('a', "side")])),
                    ("edit in r", vec![0], r(&bac("main"))),
                    ("Merge", vec![3, 2], rs(&bac("main"), &[('a', "side")])),
                    ("take out of s", vec![4], r(&bac("main"))),
                ],
                vec![
                    "take out of s",
                    "Merge",
                    "edit in r",
                    "edit in s (side)",
                    "move (side)",
                    "start",
                ],
                false,
            ),
            (
                "picked onto main, then its branch merged",
                vec![
                    ("start", vec![], r(&bac("old"))),
                    ("hotfix", vec![0], r(&bac("new"))),
                    ("picked", vec![0], r(&bac("new"))),
                    ("Merge", vec![2, 1], r(&bac("new"))),
                    (
                        "edit b",
                        vec![3],
                        r(&[('b', "two"), ('a', "new"), ('c', "x")]),
                    ),
                ],
                vec!["picked", "hotfix", "start"],
                false,
            ),
            (
                "a merge that keeps nothing of the side",
                vec![
                    ("start", vec![], r(&bac("old"))),
                    ("edit a (side)", vec![0], r(&bac("new"))),
                    (
                        "edit b",
                        vec![0],
                        r(&[('b', "two"), ('a', "old"), ('c', "x")]),
                    ),
                    (
                        "Merge",
                        vec![2, 1],
                        r(&[('b', "two"), ('a', "old"), ('c', "x")]),
                    ),
                ],
                vec!["Merge", "edit a (side)", "start"],
                false,
            ),
            (
                "edited in the merge itself",
                vec![
                    ("start", vec![], r(&bac("old"))),
                    ("edit a (side)", vec![0], r(&bac("side"))),
                    ("edit a (main)", vec![0], r(&bac("main"))),
                    ("Merge", vec![2, 1], r(&bac("both"))),
                ],
                vec!["Merge", "edit a (main)", "edit a (side)", "start"],
                false,
            ),
            (
                "reordered, then to another file",
                vec![
                    ("start", vec![], r(&bac("old"))),
                    ("edit a", vec![0], r(&bac("new"))),
                    (
                        "edit b",
                        vec![1],
                        r(&[('b', "two"), ('a', "new"), ('c', "x")]),
                    ),
                    (
                        "reorder",
                        vec![2],
                        r(&[('a', "new"), ('b', "two"), ('c', "x")]),
                    ),
                    ("move", vec![3], rs(&bc, &[('a', "new")])),
                ],
                vec!["move", "edit a", "start"],
                false,
            ),
            (
                "deleted and put back in the same file",
                vec![
                    ("start", vec![], r(&bac("old"))),
                    ("delete", vec![0], r(&bc)),
                    ("restore", vec![1], r(&bac("old"))),
                ],
                vec!["restore", "delete", "start"],
                false,
            ),
            (
                "copied, later deleted where it was",
                vec![
                    ("start", vec![], r(&bac("old"))),
                    ("copy", vec![0], rs(&bac("old"), &[('a', "old")])),
                    ("delete", vec![1], rs(&bc, &[('a', "old")])),
                ],
                vec!["copy"],
                true,
            ),
            (
                "deleted, later put back in another file",
                vec![
                    ("start", vec![], r(&bac("old"))),
                    ("delete", vec![0], r(&bc)),
                    ("put back", vec![1], rs(&bc, &[('a', "old")])),
                ],
                vec!["put back"],
                true,
            ),
        ]
    }

    /// Each layout's repository, opened, for a check of it.
    fn each_layout(mut check: impl FnMut(&str, &Workspace, &[&str], bool)) {
        if !has_git() {
            return;
        }
        for (write, ext) in [(markdown as fn(&[Part]) -> String, "md"), (python, "py")] {
            for (name, steps, want, more) in layouts(write, ext) {
                let d = tempfile::tempdir().unwrap();
                make(d.path(), &steps);
                let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
                check(&format!("{name} ({ext})"), &ws, &want, more);
            }
        }
    }

    /// <tyr-item id="5885d275-b80e-4ab1-afbf-ccd52650346c" type="unittest">
    /// An item's log names the commits that changed the item, the same as the project's log
    /// names with it, and the merges that did not keep a change of it, no other: in documents and in source comments: after a chapter
    /// moved, a move to another file, a file split or renamed, on both sides of a merge
    /// (moved on one and edited or deleted on the other, moved on both, left twice, picked
    /// onto the other, not kept, edited in the merge itself), and deleted and put back,
    /// whatever the user's git settings say of logs. An item copied in one commit and deleted in another, or the other way round, begins at the
    /// later one.
    /// <tyr-link type="verifies" target="913dddf3-1468-464f-b49e-7a8fe91f86e2"></tyr-link>
    /// </tyr-item>
    #[test]
    fn an_items_log_follows_it_by_its_id() {
        each_layout(|name, ws, want, more| {
            let r = item_log(ws, LogArgs::default());
            assert_eq!(summaries(&r), want, "{name}");
            assert_eq!(r.uncommitted, Some(false), "{name}");
            assert_eq!((r.looked_at, r.next), (want.len(), None), "{name}");
            let project = of_the_project(ws);
            // The merges that lost something of it changed it in no other way.
            let mut own = r.commits.iter().filter(|c| c.not_kept.is_none());
            match more {
                false => assert!(
                    project.iter().eq(own.by_ref().map(|c| &c.commit.summary)),
                    "{name}: {project:?}"
                ),
                true => assert!(project.len() > want.len(), "{name}: {project:?}"),
            }
        });
    }

    /// <tyr-item id="0448ca21-4c21-4aa8-9eaa-9e545e526edf" type="unittest">
    /// The log of an item read one or three commits at a time, each answer going on where
    /// the one before stopped, over moves to other files and merges, lists what one answer
    /// lists; `since` leaves out what the version named has already.
    /// <tyr-link type="verifies" target="7812c71b-bf8a-4ef0-aa2d-f39ada53e196"></tyr-link>
    /// </tyr-item>
    #[test]
    fn an_items_log_goes_on_over_moves_and_merges() {
        each_layout(|name, ws, want, _| {
            for (limit, depth) in [(1, None), (3, None), (20, Some(1)), (20, Some(3))] {
                let mut all = Vec::new();
                let mut next = None;
                loop {
                    let r = item_log(
                        ws,
                        LogArgs {
                            limit: Some(limit),
                            depth: depth.map(super::super::Depth::Commits),
                            next,
                            ..Default::default()
                        },
                    );
                    assert!(!r.commits.is_empty(), "{name}: an empty answer");
                    all.extend(summaries(&r));
                    next = r.next;
                    if next.is_none() {
                        break;
                    }
                }
                assert_eq!(all, want, "{name}, {limit} at a time");
            }
            if want.last() == Some(&"start") {
                let root = git(
                    &ws.project().model.root,
                    &["rev-list", "--max-parents=0", "main"],
                );
                let r = item_log(
                    ws,
                    LogArgs {
                        since: Some(root.trim().to_string()),
                        ..Default::default()
                    },
                );
                assert_eq!(summaries(&r), want[..want.len() - 1], "{name} since start");
            }
        });
    }

    /// <tyr-item id="9933c415-a57d-4295-a554-e1448b87ba7a" type="unittest">
    /// An item's log with diffs shows what the project's log shows for the item in each
    /// commit, a move with the file it came from and a merge against the version it
    /// joined; limited to a field it leaves out the commits that changed only the rest,
    /// on both sides of a move, which it lists.
    /// <tyr-link type="verifies" target="5dcfb12d-9802-40e9-833c-8d870dc318b7"></tyr-link>
    /// </tyr-item>
    #[test]
    fn an_items_log_shows_the_diffs_of_the_projects_log() {
        each_layout(|name, ws, _, more| {
            let patch = || LogArgs {
                patch: true,
                ..Default::default()
            };
            let diffs = |r: &LogResult| -> Vec<(String, String)> {
                (r.commits.iter())
                    .filter_map(|c| {
                        let d = c.diffs.iter().find(|d| d.item.id == id('a'))?;
                        Some((c.commit.summary.clone(), serde_json::to_string(d).unwrap()))
                    })
                    .collect()
            };
            let own = item_log(ws, patch());
            for c in &own.commits {
                let lost = c.not_kept.is_some();
                assert_eq!(c.diffs.len(), usize::from(!lost), "{name}");
            }
            if !more {
                assert_eq!(diffs(&own), diffs(&log(ws, &patch()).unwrap()), "{name}");
            }
        });
        if !has_git() {
            return;
        }
        let item = |status: &str, text: &str| {
            format!(
                "<tyr-item id=\"{}\" type=\"req\" status=\"{status}\">\n\n### A\n\n{text}\n\n</tyr-item>\n",
                id('a')
            )
        };
        let file = |f: &str, text: String| {
            let model = ("tyr-model.yaml".to_string(), MODEL.to_string());
            vec![model, (f.to_string(), text)]
        };
        let d = tempfile::tempdir().unwrap();
        make(
            d.path(),
            &[
                ("start", vec![], file("r.md", item("draft", "old"))),
                ("text", vec![0], file("r.md", item("draft", "new"))),
                ("status", vec![1], file("r.md", item("agreed", "new"))),
                ("move", vec![2], file("s.md", item("agreed", "new"))),
                ("text again", vec![3], file("s.md", item("agreed", "newer"))),
                ("done", vec![4], file("s.md", item("done", "newer"))),
            ],
        );
        let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
        let of_status = LogArgs {
            fields: vec!["status".into()],
            ..Default::default()
        };
        let r = item_log(&ws, of_status);
        assert_eq!(summaries(&r), ["done", "move", "status", "start"]);
        let moved = &r.commits[1].diffs[0];
        assert_eq!(moved.moved.as_ref().unwrap().from, "r.md");
    }

    /// <tyr-item id="ab7dcf8a-4119-425a-bf09-4e7946512e0c" type="unittest">
    /// An item is told by its id in the ways a file may hold it: an id in capitals, an id
    /// given twice (its log tells only the first, the project's log the copy too), other line
    /// ends (which change the item's lines), a tag over several lines, and tags in code, which
    /// are none: an item that a fence put around it hides is gone until the fence is taken
    /// away. All in a project below the repository's top.
    /// <tyr-link type="verifies" target="913dddf3-1468-464f-b49e-7a8fe91f86e2"></tyr-link>
    /// </tyr-item>
    #[test]
    fn an_item_is_told_by_its_id_alone() {
        if !has_git() {
            return;
        }
        let item = |id: &str, text: &str| {
            format!("<tyr-item id=\"{id}\" type=\"req\">\n\n{text}\n\n</tyr-item>\n\n")
        };
        let (a, upper) = (id('a'), id('a').to_uppercase());
        let words = "Some words.\n\n";
        let example = format!("Write `<tyr-item id=\"{a}\">` and `</tyr-item>`.");
        let texts: Vec<(&str, String)> = vec![
            ("start", item(&upper, "One.")),
            ("words", format!("{words}{}", item(&upper, "One."))),
            ("lower", item(&a, "One.")),
            ("lines", item(&a, "One.").replace('\n', "\r\n")),
            ("back", item(&a, "One.")),
            (
                "fence",
                format!("````text\n{words}{}````\n", item(&a, "One.")),
            ),
            ("no fence", format!("{words}{}", item(&a, "One."))),
            (
                "twice",
                format!("{words}{}{}", item(&a, "One."), item(&a, "Copy.")),
            ),
            (
                "the copy",
                format!("{words}{}{}", item(&a, "One."), item(&a, "Copied.")),
            ),
            ("once", format!("{words}{}", item(&a, "One."))),
            ("example", item(&a, &format!("{example}\n\nMore."))),
            ("after it", item(&a, &format!("{example}\n\nLess."))),
            (
                "long tag",
                format!(
                    "<tyr-item\n  id=\"{a}\"\n  type=\"req\">\n\n{example}\n\nLess.\n\n</tyr-item>\n"
                ),
            ),
        ];
        let d = tempfile::tempdir().unwrap();
        let steps: Vec<Step> = (texts.into_iter().enumerate())
            .map(|(n, (summary, text))| {
                let files = vec![
                    ("sub/tyr-model.yaml".to_string(), MODEL.to_string()),
                    ("sub/r.md".to_string(), text),
                    ("r.md".to_string(), format!("Outside, {n}.\n")),
                ];
                (summary, n.checked_sub(1).into_iter().collect(), files)
            })
            .collect();
        make(d.path(), &steps);
        let ws = Workspace::open(&d.path().join("sub"), Access::ReadOnly).unwrap();
        let want = [
            "long tag", "after it", "example", "no fence", "fence", "back", "lines", "lower",
            "start",
        ];
        assert_eq!(summaries(&item_log(&ws, LogArgs::default())), want);
        // The project's log tells the copy too, as an item of its own.
        let project = of_the_project(&ws);
        let (copy, own): (Vec<&str>, Vec<&str>) = (project.iter().map(String::as_str))
            .partition(|c| ["once", "the copy", "twice"].contains(c));
        assert_eq!(
            (own, copy),
            (want.to_vec(), vec!["once", "the copy", "twice"])
        );
    }

    /// <tyr-item id="ab2226e0-8b16-419c-a98e-a864e90c580d" type="unittest">
    /// An item in source comments that a fence or a string put around it hides is gone until
    /// that is taken away, and a change after tags in a fenced example in its text counts.
    /// <tyr-link type="verifies" target="913dddf3-1468-464f-b49e-7a8fe91f86e2"></tyr-link>
    /// </tyr-item>
    #[test]
    fn tags_in_code_are_none_in_source_comments() {
        if !has_git() {
            return;
        }
        let item = |c: char, text: &str| {
            format!(
                "# <tyr-item id=\"{}\" type=\"test\">\n# {text}\n# </tyr-item>\n",
                id(c)
            )
        };
        let three = format!("{}{}{}", item('b', "B."), item('a', "A."), item('c', "C."));
        let example = |last: &str| {
            let tags = format!("{}{}", item('b', "B."), item('c', "C."));
            item('a', &format!("A.\n# ```text\n{tags}# ```\n# {last}"))
        };
        for (hidden, shown) in [
            (format!("# ````text\n{three}# ````\n"), three.clone()),
            (format!("S = \"\"\"\n{three}\"\"\"\n"), three.clone()),
            (example("One."), example("Two.")),
        ] {
            let steps: Vec<Step> = [("start", &shown), ("hide", &hidden), ("show", &shown)]
                .into_iter()
                .enumerate()
                .map(|(n, (summary, text))| {
                    let files = vec![
                        ("tyr-model.yaml".to_string(), MODEL.to_string()),
                        ("r.py".to_string(), text.clone()),
                    ];
                    (summary, n.checked_sub(1).into_iter().collect(), files)
                })
                .collect();
            let d = tempfile::tempdir().unwrap();
            make(d.path(), &steps);
            let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
            let want = ["show", "hide", "start"];
            assert_eq!(of_the_project(&ws), want, "{hidden}");
            assert_eq!(
                summaries(&item_log(&ws, LogArgs::default())),
                want,
                "{hidden}"
            );
        }
    }

    /// <tyr-item id="7118349b-b3ff-4e1c-b9ce-8180f5f23cf3" type="unittest">
    /// An item's log runs `git log` once, and once more for each file the item came from
    /// (with one run for all that the commit which moved it changed); it parses a file only
    /// in the commits that changed the item, not in those that changed the rest of it.
    /// <tyr-link type="verifies" target="913dddf3-1468-464f-b49e-7a8fe91f86e2"></tyr-link>
    /// </tyr-item>
    #[test]
    fn an_items_log_reads_no_more_than_it_needs() {
        if !has_git() {
            return;
        }
        let file = |f: &str, a: &str, n: usize| {
            let b = format!("text {n}");
            let model = ("tyr-model.yaml".to_string(), MODEL.to_string());
            vec![
                model,
                (f.to_string(), markdown(&[('b', &b), ('a', a), ('c', &b)])),
            ]
        };
        let mut steps: Vec<Step> = Vec::new();
        for n in 0..40usize {
            let a = if n < 20 { "old" } else { "new" };
            steps.push((
                "r",
                n.checked_sub(1).into_iter().collect(),
                file("r.md", a, n),
            ));
        }
        let d = tempfile::tempdir().unwrap();
        make(d.path(), &steps);
        let work = || {
            let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
            let _ = (crate::vcs::take_runs(), super::super::take_parsed());
            let found = summaries(&item_log(&ws, LogArgs::default())).len();
            let runs = crate::vcs::take_runs();
            let logs = runs.iter().filter(|r| r[0] == "log").count();
            (found, logs, super::super::take_parsed().len())
        };
        // Two commits changed it; the first made it: all it changed is read.
        assert_eq!(work(), (2, 2, 3));
        steps.push(("s", vec![39], file("s.md", "new", 40)));
        for n in 41..60 {
            steps.push(("s", vec![n - 1], file("s.md", "new", n)));
        }
        let d = tempfile::tempdir().unwrap();
        make(d.path(), &steps);
        let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
        let _ = (crate::vcs::take_runs(), super::super::take_parsed());
        assert_eq!(summaries(&item_log(&ws, LogArgs::default())).len(), 3);
        let runs = crate::vcs::take_runs();
        let logs: Vec<&Vec<String>> = runs.iter().filter(|r| r[0] == "log").collect();
        let of = |f: &str| logs.iter().filter(|r| r.last().unwrap() == f).count();
        // s.md, then with r.md; all of the move and of the first commit.
        assert_eq!((of("./s.md"), of("."), logs.len()), (2, 2, 4), "{logs:?}");
        assert_eq!(super::super::take_parsed().len(), 5);
    }

    /// <tyr-item id="0dbd949a-dc2c-412c-a0ed-86a0cdcb5522" type="unittest">
    /// An item has uncommitted changes when it differs from the last commit: not when a
    /// chapter moved around it, but when it was edited, is new or is now in another file,
    /// whose log goes on in the file it came from.
    /// <tyr-link type="verifies" target="913dddf3-1468-464f-b49e-7a8fe91f86e2"></tyr-link>
    /// </tyr-item>
    #[test]
    fn uncommitted_changes_are_the_items_own() {
        if !has_git() {
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let b = [('#', "One"), ('b', "one"), ('c', "text c"), ('d', "text d")];
        let a = |text| [('#', "Two"), ('a', text)];
        let write = |f: &str, parts: &[&[Part]]| {
            std::fs::write(d.path().join(f), markdown(&parts.concat())).unwrap();
        };
        let model = ("tyr-model.yaml".to_string(), MODEL.to_string());
        let first = |text| markdown(&[&b[..], &a(text)].concat());
        make(
            d.path(),
            &[
                (
                    "start",
                    vec![],
                    vec![model.clone(), ("r.md".to_string(), first("old"))],
                ),
                (
                    "edit a",
                    vec![0],
                    vec![model, ("r.md".to_string(), first("new"))],
                ),
            ],
        );
        let state = |item: char| {
            let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
            let args = LogArgs {
                item: Some(id(item)),
                ..Default::default()
            };
            let r = log(&ws, &args).unwrap();
            (r.uncommitted == Some(true), summaries(&r))
        };
        let both = || vec!["edit a".to_string(), "start".to_string()];
        let start = || vec!["start".to_string()];
        assert_eq!(state('a'), (false, both()));
        write("r.md", &[&a("new"), &b]);
        for (item, commits) in [('a', both()), ('b', start()), ('d', start())] {
            assert_eq!(state(item), (false, commits), "{item} after the move");
        }
        write("r.md", &[&a("newer"), &b, &[('e', "added")]]);
        assert_eq!(state('a'), (true, both()));
        assert_eq!(state('b'), (false, start()));
        assert_eq!(state('e'), (true, vec![]));
        write("r.md", &[&b]);
        write("s.md", &[&a("new")]);
        assert_eq!(state('a'), (true, both()));
    }

    /// <tyr-item id="98745391-ab5f-493a-b6f2-eb9f69404519" type="unittest">
    /// The look that saves the parse takes an item's lines rather too long than too short:
    /// a change anywhere in the item shows, also after its text names the tags; a change
    /// after it, or before the comment it is in, does not.
    /// <tyr-link type="verifies" target="913dddf3-1468-464f-b49e-7a8fe91f86e2"></tyr-link>
    /// </tyr-item>
    #[test]
    fn slices_hold_the_whole_item() {
        let of = |text: &str, c: char| -> Vec<u64> {
            (slices(text, text, None).iter())
                .filter(|(k, _)| *k == hash(id(c)))
                .map(|(_, lines)| *lines)
                .collect()
        };
        let text = concat!(
            "fn before() {}\n\n",
            "/// About the test.\n",
            "/// <tyr-item\n///   id=\"A\" type=\"test\">\n",
            "/// Names `</tyr-item>` and `<tyr-item id=\"C\">`, then goes on.\n",
            "/// </tyr-item>\n",
            "fn a() {}\n\n",
            "/// <tyr-item title=\"x > y\" id='B'>\n/// Last.\n/// </tyr-item>\n",
            "fn b() {}\n// The end.\n",
        );
        let text = (text.replace("\"A\"", &format!("\"{}\"", id('a').to_uppercase())))
            .replace("\"C\"", &format!("\"{}\"", id('c')))
            .replace("'B'", &format!("'{}'", id('b')));
        let changed = |from: &str, c: char| {
            let other = text.replacen(from, "something else", 1);
            assert_ne!(other, text, "{from}");
            assert_eq!((of(&text, c).len(), of(&other, c).len()), (1, 1), "{from}");
            of(&text, c) != of(&other, c)
        };
        for (from, a, b) in [
            ("fn before", false, false),
            ("About", true, false),
            ("goes on", true, false),
            ("Last", false, true),
            ("The end", false, false),
        ] {
            assert_eq!((changed(from, 'a'), changed(from, 'b')), (a, b), "{from}");
        }
    }
}
