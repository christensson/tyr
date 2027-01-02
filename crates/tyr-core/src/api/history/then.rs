//! What an item was called in the two versions compared: the other end of a link that changed,
//! and an item that `diff` is asked of. What the working tree calls them may be another key since, or
//! the key of another item.

use std::cell::{OnceCell, RefCell};

use super::*;
use crate::api::Snapshot;
use crate::api::diff::{Home, LinkChange};
use crate::scan::{Link, canonical_id};

/// The two versions compared, read whole, where the caller has them.
#[derive(Clone, Copy, Default)]
pub(in crate::api) struct Given<'a> {
    pub before: Option<&'a Snapshot>,
    pub now: Option<&'a Snapshot>,
}

/// The items of one version of a file, by id.
type Ids = HashMap<String, ItemSummary>;

/// The first 8 hexadecimal digits of every word of a text that starts with as many; `None`: the
/// text has no item.
type Starts = Option<HashSet<u32>>;

fn starts(text: &str) -> Starts {
    let words = || text.split(|c: char| !c.is_ascii_alphanumeric());
    (text.contains("tyr-item")).then(|| words().filter_map(start).collect())
}

/// An id may be written with or without its hyphens, in capitals too: what all start with.
fn start(id: &str) -> Option<u32> {
    (id.get(..8)).and_then(|s| u32::from_str_radix(s, 16).ok())
}

/// What is kept between the versions a command looks at: a log looks at many.
pub(in crate::api) struct Names<'a> {
    pub(in crate::api) ws: &'a Workspace,
    /// The project as it is now, where `ws` has it as a version does ([`Names::at_head`]).
    now: Option<&'a Workspace>,
    /// This project's history, which says which version of another project stands for one here.
    home: Option<Home<'a>>,
    /// By project: its history, where it has one.
    opened: RefCell<HashMap<usize, Option<Rc<dyn Vcs>>>>,
    /// By project, content handle and path: a version of a file is parsed once.
    parsed: RefCell<HashMap<(usize, String, String), Rc<Ids>>>,
    /// By content handle, for the files looked through for an item that stands elsewhere now.
    starts: RefCell<HashMap<String, Rc<Starts>>>,
    /// Why a version could not be read.
    failed: RefCell<Option<crate::Error>>,
    /// By project: its items now, by file.
    by_file: RefCell<HashMap<usize, HashMap<String, Vec<usize>>>>,
    /// By project: the files where items were found that stand elsewhere now.
    places: RefCell<HashMap<usize, Vec<String>>>,
}

/// One of the two versions.
enum Side<'a> {
    /// The working tree, as the project has it.
    Tree,
    Whole(&'a Snapshot),
    /// Read file by file, only where an item asked for may be; the revision of the one before a
    /// commit is looked for once it is needed ([`Ends::before`]).
    Rev(OnceCell<String>, RefCell<HashMap<usize, Option<Rc<There>>>>),
}

/// A project at a revision of its own history.
struct There {
    vcs: Rc<dyn Vcs>,
    rev: String,
    files: RefCell<HashMap<String, Option<Rc<Ids>>>>,
    /// The files with items that differ from the working tree, with what ids in them may start
    /// with.
    others: OnceCell<Vec<(String, Rc<Starts>)>>,
}

/// How many of the versions a merge joined are looked at, to find one of them.
const MERGED: usize = 32;

/// What a version says of an id.
enum Said {
    Is(Box<ItemSummary>),
    NotThere,
    /// The version cannot be read.
    Unknown,
}

/// The items of the two versions `v` is of, by what they were called there.
pub(in crate::api) struct Ends<'a> {
    names: &'a Names<'a>,
    /// The project whose files `v` compares.
    k: usize,
    v: &'a Versions,
    vcs: &'a dyn Vcs,
    head: At<'a>,
    /// The project that the revisions of `sides` are of.
    of: usize,
    sides: [Side<'a>; 2],
}

/// The history of the external project `k` of `there`, the project of `ws` at a version, or `ws`
/// itself: where it is the models say as they are now, as for what was read of it, unless it was
/// read where the version has it ([`crate::model::Model::held_in`]).
pub(in crate::api) fn history_of(
    ws: &Workspace,
    there: &Workspace,
    k: usize,
) -> Result<Option<Box<dyn Vcs>>> {
    let (w, here) = (there.snapshot().world(), ws.snapshot().world());
    let now = |pid| here.member(here.index_of(pid)?);
    let read = w.member(k);
    let held = read.filter(|m| m.project.model.held_in.is_some());
    let Some(m) = held.or_else(|| w.ids[k].and_then(now)).or(read) else {
        return Ok(None);
    };
    vcs::open_external(&ws.project().model, &m.project.model)
}

impl<'a> Names<'a> {
    /// `own`: the history of the opened project, where it has one.
    pub(in crate::api) fn new(ws: &'a Workspace, own: Option<&'a dyn Vcs>) -> Names<'a> {
        Names {
            ws,
            now: None,
            home: own.map(|vcs| Home::new(vcs, &ws.project().model)),
            opened: RefCell::default(),
            parsed: RefCell::default(),
            by_file: RefCell::default(),
            starts: RefCell::default(),
            failed: RefCell::default(),
            places: RefCell::default(),
        }
    }

    /// The names of two versions of which `there` has the newer one whole: nothing is taken from
    /// the files as they are `now`.
    pub(in crate::api) fn at_head(
        now: &'a Workspace,
        there: &'a Workspace,
        own: &'a dyn Vcs,
    ) -> Names<'a> {
        Names {
            now: Some(now),
            ..Names::new(there, Some(own))
        }
    }

    /// The history of project `k`, as [`history_of`] finds it.
    pub(in crate::api) fn history(&self, k: usize) -> Result<Option<Box<dyn Vcs>>> {
        history_of(self.now.unwrap_or(self.ws), self.ws, k)
    }

    /// Fails where a version could not be read, so that no name of today stands in for it.
    pub(in crate::api) fn checked(&self) -> Result<()> {
        self.failed.take().map_or(Ok(()), Err)
    }

    fn vcs(&self, k: usize) -> Option<Rc<dyn Vcs>> {
        let mut opened = self.opened.borrow_mut();
        let found = opened.entry(k).or_insert_with(|| {
            let found = match k {
                0 => self.now.unwrap_or(self.ws).vcs().ok(),
                _ => self.history(k).ok().flatten(),
            };
            found.map(Rc::from)
        });
        found.clone()
    }

    /// Project `k` at what stands there for `rev`, a revision of project `of`; `None` where
    /// that is not known.
    fn there(&self, k: usize, of: usize, rev: &str) -> Option<There> {
        let vcs = self.vcs(k)?;
        let w = self.ws.snapshot().world();
        let root = &w.member(k)?.project.model.root;
        let rev = if k == of {
            rev.to_string()
        } else if of == 0 {
            let pid = w.ids[k].unwrap_or_default();
            (self
                .home
                .as_ref()?
                .there(vcs.as_ref(), root, ("diff", pid), rev))
            .ok()?
        } else {
            let (here, there) = (self.vcs(of)?.repository(), vcs.repository());
            (here.is_some() && here == there).then(|| rev.to_string())?
        };
        Some(There {
            vcs,
            rev,
            files: RefCell::default(),
            others: OnceCell::new(),
        })
    }

    /// The items that the file `path` of project `k` had `there`; `None`: no such file.
    fn file(&self, k: usize, there: &There, path: &str) -> Result<Option<Rc<Ids>>> {
        if let Some(found) = there.files.borrow().get(path) {
            return Ok(found.clone());
        }
        let found = match there.vcs.read_at_with_handle(&there.rev, path)? {
            None => None,
            Some((handle, text)) => {
                let key = handle.map(|h| (k, h, path.to_string()));
                let known = (key.as_ref()).and_then(|key| self.parsed.borrow().get(key).cloned());
                // `ws` has the items of the files as they are now.
                let now = || there.vcs.read_at(None, path).ok().flatten();
                Some(known.unwrap_or_else(|| {
                    let ids = Rc::new(match self.now.is_none() && now().as_ref() == Some(&text) {
                        true => self.ids_now(k, path),
                        false => self.ids(k, path, text),
                    });
                    if let Some(key) = key {
                        self.parsed.borrow_mut().insert(key, ids.clone());
                    }
                    ids
                }))
            }
        };
        (there.files.borrow_mut()).insert(path.to_string(), found.clone());
        Ok(found)
    }

    /// The items of a file that is now as it was: nothing to parse.
    fn ids_now(&self, k: usize, path: &str) -> Ids {
        let w = self.ws.snapshot().world();
        let mut by_file = self.by_file.borrow_mut();
        let files = by_file.entry(k).or_insert_with(|| {
            let mut files: HashMap<String, Vec<usize>> = HashMap::new();
            let items = w.member(k).map_or(&[][..], |m| &m.project.items);
            for (item, it) in items.iter().enumerate() {
                files.entry(it.file.clone()).or_default().push(item);
            }
            files
        });
        let mut ids = Ids::new();
        for &item in files.get(path).into_iter().flatten() {
            let s = self.ws.summary_ref(ItemRef { project: k, item });
            ids.entry(s.id.clone()).or_insert(s);
        }
        ids
    }

    fn ids(&self, k: usize, path: &str, text: String) -> Ids {
        let w = self.ws.snapshot().world();
        let Some(m) = w.member(k) else {
            return Ids::new();
        };
        let v = scan_version(&m.project.model, path, text);
        let mut ids = Ids::new();
        for it in &v.items {
            (ids.entry(it.id.clone()))
                .or_insert_with(|| self.summary(k, m.project, it, v.doc.as_ref()));
        }
        ids
    }

    /// `it`, an item of a version of project `k`, with the key that its `doc` there gives it.
    fn summary(
        &self,
        k: usize,
        project: &crate::scan::Project,
        it: &Item,
        doc: Option<&Document>,
    ) -> ItemSummary {
        let w = self.ws.snapshot().world();
        let pid = (k > 0).then(|| w.ids[k].map(str::to_string));
        let derived = crate::derive::of_version(&project.model, it, doc);
        let mut s = ItemSummary {
            project: pid.flatten(),
            ..ItemSummary::new(project, derived.as_ref().unwrap_or(it))
        };
        // A file alone does not tell how much of an id names one item.
        let now = w.member(k).and_then(|m| m.graph.by_id.get(&it.id));
        if let Some(&item) = now {
            s.short_id = (w.item(ItemRef { project: k, item }).short_id()).to_string();
        }
        s
    }

    /// The item `id` of project `k` `there`: in the file it is in now, in one where others were
    /// found, else in any that differs from the working tree.
    fn find(&self, k: usize, there: &There, id: &str) -> Result<Option<ItemSummary>> {
        let w = self.ws.snapshot().world();
        let Some(m) = w.member(k) else {
            return Ok(None);
        };
        let now = (m.graph.by_id.get(id)).map(|&i| m.project.items[i].file.clone());
        let places = self.places.borrow().get(&k).cloned().unwrap_or_default();
        for path in now.iter().chain(&places) {
            if let Some(s) = (self.file(k, there, path)?).and_then(|ids| ids.get(id).cloned()) {
                return Ok(Some(s));
            }
        }
        if there.others.get().is_none() {
            let model = &m.project.model;
            let asked = vcs::Reads::new(model, &m.project.known_files);
            let mut all = Vec::new();
            let files = match self.now {
                None => there.vcs.changed(&there.rev, None, &asked)?,
                // A file may be now as it was there, and another in `ws`.
                Some(_) => (there.vcs.files_at(&there.rev)?.unwrap_or_default())
                    .into_iter()
                    .map(|path| FileChange {
                        path,
                        status: FileStatus::Modified,
                        hunks: Vec::new(),
                        old: None,
                        new: None,
                        mode: vcs::Mode::Same,
                        beside: false,
                    })
                    .collect(),
            };
            for c in files {
                let gone = matches!(c.status, FileStatus::Added | FileStatus::LeftOut);
                let ours = match self.now {
                    None => in_project(model, &c.path),
                    Some(_) => may_be_in_project(model, &c.path),
                };
                if gone || !ours {
                    continue;
                }
                crate::stop::here();
                let known = (c.old.as_ref()).and_then(|h| self.starts.borrow().get(h).cloned());
                let starts = match (known, &c.old) {
                    (Some(known), _) => known,
                    (None, Some(h)) => {
                        let text = there.vcs.read_content(h)?;
                        let found = Rc::new(text.as_deref().and_then(starts));
                        (self.starts.borrow_mut()).insert(h.clone(), found.clone());
                        found
                    }
                    (None, None) => {
                        let text = there.vcs.read_at(Some(&there.rev), &c.path)?;
                        Rc::new(text.as_deref().and_then(starts))
                    }
                };
                if starts.is_some() {
                    all.push((c.path, starts));
                }
            }
            let _ = there.others.set(all);
        }
        let start = start(id);
        for (path, starts) in there.others.get().into_iter().flatten() {
            let may = |all: &HashSet<u32>| start.is_none_or(|s| all.contains(&s));
            if starts.as_ref().as_ref().is_some_and(may)
                && let Some(s) = (self.file(k, there, path)?).and_then(|ids| ids.get(id).cloned())
            {
                let mut places = self.places.borrow_mut();
                let places = places.entry(k).or_default();
                if !places.contains(path) {
                    places.push(path.clone());
                }
                return Ok(Some(s));
            }
        }
        Ok(None)
    }
}

impl<'a> Ends<'a> {
    /// Of `v`, which compares the files of project `k` in its history `vcs` between `at`.
    pub(in crate::api) fn new(
        names: &'a Names<'a>,
        (k, vcs): (usize, &'a dyn Vcs),
        v: &'a Versions,
        at: (At<'a>, At<'a>),
        given: Given<'a>,
    ) -> Ends<'a> {
        let rev = |rev: Option<String>| {
            Side::Rev(
                rev.map_or_else(OnceCell::new, OnceCell::from),
                RefCell::default(),
            )
        };
        let sides = match at.1 {
            // Up to the working tree the project as it is names all.
            At::WorkingTree | At::Nowhere => [Side::Tree, Side::Tree],
            At::Rev(head) | At::Made(head) => {
                let base = match at.0 {
                    At::Rev(base) | At::Made(base) => Some(base.to_string()),
                    _ => None,
                };
                [
                    given.before.map_or_else(|| rev(base), Side::Whole),
                    (given.now).map_or_else(|| rev(Some(head.to_string())), Side::Whole),
                ]
            }
        };
        Ends {
            names,
            k,
            v,
            vcs,
            head: at.1,
            of: k,
            sides,
        }
    }

    /// The same, where `base` and `head` are what the two versions are called in the history of
    /// the opened project, which tells what stands for them in the others.
    pub(in crate::api) fn at_home(mut self, base: String, head: Option<&str>) -> Ends<'a> {
        if let (Some(head), Side::Rev(..)) = (head, &self.sides[1]) {
            self.of = 0;
            self.sides[1] = Side::Rev(head.to_string().into(), RefCell::default());
            if let Side::Rev(..) = &self.sides[0] {
                self.sides[0] = Side::Rev(base.into(), RefCell::default());
            }
        }
        self
    }

    /// Where the newer version is read.
    pub(in crate::api) fn head(&self) -> (&'a dyn Vcs, At<'a>) {
        (self.vcs, self.head)
    }

    /// The item `id` of project `k` on side `s`.
    fn on(&self, s: usize, k: usize, id: &str) -> Said {
        let is = |s: ItemSummary| Said::Is(Box::new(s));
        let w = self.names.ws.snapshot().world();
        let pid = w.ids.get(k).copied().flatten();
        let found = match &self.sides[s] {
            Side::Tree => return Said::Unknown,
            Side::Whole(snap) => {
                let there = snap.world();
                let at = match k {
                    0 => Some(0),
                    _ => pid.and_then(|pid| there.index_of(pid)),
                };
                let Some(m) = at.and_then(|at| there.member(at)) else {
                    return Said::Unknown;
                };
                (m.graph.by_id.get(id)).map(|&i| ItemSummary {
                    project: pid.filter(|_| k > 0).map(str::to_string),
                    ..ItemSummary::new(m.project, &m.project.items[i])
                })
            }
            Side::Rev(rev, read) => {
                if k == self.k {
                    let of = [&self.v.before, &self.v.now];
                    if let Some((it, scanned)) = of[s].get(id) {
                        let project = w.member(k).map(|m| m.project);
                        return project.map_or(Said::Unknown, |p| {
                            is(self.names.summary(k, p, it, scanned.doc.as_ref()))
                        });
                    }
                    // The files that differ had it in the other version only.
                    if of[1 - s].contains_key(id) {
                        return Said::NotThere;
                    }
                }
                let there = (read.borrow_mut().entry(k))
                    .or_insert_with(|| {
                        let rev = rev.get_or_init(|| self.before());
                        self.names.there(k, self.of, rev).map(Rc::new)
                    })
                    .clone();
                match there.map(|t| self.names.find(k, &t, id)) {
                    Some(Ok(found)) => found,
                    Some(Err(e)) => {
                        // Nothing there, such as before the first commit, is no failure.
                        if e.kind != crate::ErrorKind::NotFound {
                            self.names.failed.borrow_mut().get_or_insert(e);
                        }
                        return Said::Unknown;
                    }
                    None => return Said::Unknown,
                }
            }
        };
        found.map_or(Said::NotThere, is)
    }

    /// The item at the other end of `l`, a link of an item that the two versions compare: of a
    /// link that is gone as the older version had it, else as the newer one; where that had
    /// none, as the other. `None`: neither had it. Where a version cannot be read, and up to the
    /// working tree, as the project has it now.
    pub(in crate::api) fn end(&self, l: &Link, change: LinkChange) -> Option<ItemSummary> {
        let ws = self.names.ws;
        let reference = match &l.project {
            Some(p) => format!("{p}:{}", l.target),
            None => l.target.clone(),
        };
        let now = ws.resolve_any(&reference).ok();
        let here = || now.map(|r| ws.summary_ref(r));
        if matches!(self.sides[1], Side::Tree) {
            return here();
        }
        let written = match &l.project {
            Some(p) => ws.project_index(p).ok().flatten(),
            None => Some(self.k),
        };
        // A link that names no project may lead into another one.
        let other = now.map(|r| r.project).filter(|k| Some(*k) != written);
        let id = canonical_id(&l.target);
        for k in written.into_iter().chain(other) {
            match self.either(k, &id, change == LinkChange::Removed) {
                Said::Is(s) => return Some(*s),
                Said::NotThere => {}
                Said::Unknown => return here(),
            }
        }
        written.map_or_else(here, |_| None)
    }

    /// The item `r` of the project as it is now, as the newer version had it, else as the older
    /// one; as it is now where neither did.
    pub(in crate::api) fn item(&self, r: ItemRef) -> ItemSummary {
        let ws = self.names.ws;
        if !matches!(self.sides[1], Side::Tree)
            && let Said::Is(s) = self.either(r.project, &ws.item_ref(r).id, false)
        {
            return *s;
        }
        ws.summary_ref(r)
    }

    fn either(&self, k: usize, id: &str, gone: bool) -> Said {
        let first = usize::from(!gone);
        match self.on(first, k, id) {
            Said::NotThere => {
                // Its file is the same in both, or `v` has it: what the one has not, the other
                // has not either.
                let of = [&self.v.before, &self.v.now][1 - first];
                let read = matches!(self.sides[1 - first], Side::Rev(..));
                if k == self.k && read && !of.contains_key(id) {
                    return Said::NotThere;
                }
                self.on(1 - first, k, id)
            }
            said => said,
        }
    }

    /// The version before the commit that made the newer one: of a merge, the one of those it
    /// was made on that `v` compares it with.
    fn before(&self) -> String {
        let (At::Made(head) | At::Rev(head)) = self.head else {
            return self.vcs.head().to_string();
        };
        let is = |rev: &String| {
            (self.v.files.iter()).all(|(path, f)| {
                let there = self.vcs.read_at(Some(rev), path).ok().flatten();
                there.as_ref() == f.old.as_ref().map(|o| &o.text)
            })
        };
        (0..MERGED)
            .map(|side| self.vcs.joined(head, side))
            .find(is)
            .unwrap_or_else(|| self.vcs.before(head))
    }
}

#[cfg(test)]
mod tests;
