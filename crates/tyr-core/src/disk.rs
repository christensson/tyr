//! What a long-running front end watches on disk (ADR 0030): every path a scan of the
//! project reads, with a stamp of each, sorted by path. The files the last scan found a
//! tag in (or could not read) are kept apart from the others, so that a **look** stats
//! only the model, the ignore files, the directories and those known files, while a
//! **walk** goes through the whole tree as the scan does. A file added, removed or renamed
//! changes its directory's time, which a look sees; only a file without tags that is
//! rewritten in place needs a walk to be seen.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::api::Snapshot;
use crate::diagnostic::Diagnostic;
use crate::model::Model;
use crate::scan::{Project, SETTLED, is_scanned, scanned_extensions, walker};

/// When a path last changed and its length; `None` when it cannot be looked at (gone).
/// The length catches a rewrite within one tick of a coarse clock.
pub type Stamp = Option<(SystemTime, u64)>;

/// What a path is to the scan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A project's model file.
    Model,
    /// A `.gitignore` or `.tyrignore` in a walked directory.
    Ignore,
    /// A directory the walk entered.
    Dir,
    /// A file of a scanned type that the last scan found `<tyr-` in, or could not read.
    Known,
    /// Any other file of a scanned type.
    Other,
}

/// One path of a [`DiskState`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub path: PathBuf,
    pub stamp: Stamp,
    pub kind: Kind,
    /// The project it belongs to, as [`crate::graph::World::members`] counts them: 0 the
    /// opened one, then the externals in order.
    pub member: usize,
    /// Its time lay within [`SETTLED`] of the moment it was stat'ed, or after: a rewrite
    /// then may keep its time and length (a clock counting in 2 s), so the stamp is not
    /// trusted, and the next state compared with this one counts the file as changed
    /// ([`DiskState::changes`]).
    pub racy: bool,
}

impl Entry {
    /// A file of a scanned type.
    pub fn is_file(&self) -> bool {
        matches!(self.kind, Kind::Known | Kind::Other)
    }
}

/// Every path a scan of a project and its externals reads, sorted by path, each once,
/// and what the walk could not read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DiskState {
    entries: Vec<Entry>,
    /// What the walk could not read, by project (as [`Entry::member`]): the `unreadable`
    /// diagnostics the scan reports ([`crate::scan::walk_diagnostics`]), in path order.
    unreadable: Vec<(usize, Diagnostic)>,
}

/// How a project is walked: its entries, with the number given as their project's, and what
/// could not be read.
pub(crate) type WalkOne<'a> =
    dyn Fn(usize, &std::sync::Arc<Project>) -> (Vec<Entry>, Vec<Diagnostic>) + 'a;

/// What differs between two [`DiskState`]s.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Changes {
    /// The files of a scanned type added, changed or removed, with their project (as
    /// [`Entry::member`]), sorted by path.
    pub files: Vec<(usize, PathBuf)>,
    /// A directory or an ignore file changed, or one came or went: a walk may find files
    /// a look does not.
    pub walk: bool,
    /// A model file changed: what is scanned, and how, may have changed.
    pub model: bool,
    /// The projects (as [`Entry::member`]) whose walk could not read other paths than
    /// before: a directory turned unreadable or readable again.
    pub unreadable: Vec<usize>,
}

impl Changes {
    pub fn is_empty(&self) -> bool {
        self.files.is_empty() && !self.walk && !self.model && self.unreadable.is_empty()
    }
}

pub use crate::store::stamp;

/// Whether a stamp taken at `taken` cannot be trusted: its time lay within [`SETTLED`]
/// of then, or after (git's "racy" files).
pub fn racy(stamp: &Stamp, taken: SystemTime) -> bool {
    stamp.is_some_and(|(t, _)| t.checked_add(SETTLED).is_none_or(|t| t > taken))
}

/// The walk of one project: its model file, and what [`crate::scan::Project::scan`]
/// walks: every directory with its ignore files, and every file of a scanned type,
/// `Known` when `known` says so of its project-relative path. The tree is walked on
/// several threads, as the scan walks it; the walked entries are sorted after. With them,
/// what the walk could not read, as the scan reports it.
pub fn walk_project(
    model: &Model,
    member: usize,
    known: &(dyn Fn(&str) -> bool + Sync),
) -> (Vec<Entry>, Vec<Diagnostic>) {
    let exts = scanned_extensions(model);
    // Before any stat: a time after it is racy.
    let taken = SystemTime::now();
    let entry = |path: PathBuf, stamp: Stamp, kind| Entry {
        racy: racy(&stamp, taken),
        path,
        stamp,
        kind,
        member,
    };
    let all = std::sync::Mutex::new(Vec::new());
    let unreadable = std::sync::Mutex::new(Vec::new());
    /// One thread's entries with their [`order_key`]s, handed over when the walk drops the
    /// thread's visitor.
    struct Batch<'a> {
        out: Vec<(Vec<u8>, Entry)>,
        all: &'a std::sync::Mutex<Vec<(Vec<u8>, Entry)>>,
    }
    impl Batch<'_> {
        fn push(&mut self, e: Entry) {
            self.out.push((order_key(&e.path), e));
        }
    }
    impl Drop for Batch<'_> {
        fn drop(&mut self) {
            let mut all = self.all.lock().unwrap_or_else(|e| e.into_inner());
            all.append(&mut self.out);
        }
    }
    walker(model).build_parallel().run(|| {
        let mut batch = Batch {
            out: Vec::new(),
            all: &all,
        };
        let (exts, entry, unreadable) = (&exts, &entry, &unreadable);
        Box::new(move |e| {
            let e = match e {
                Ok(e) => e,
                Err(err) => {
                    let found = crate::scan::walk_diagnostics(model, &err, false);
                    unreadable.lock().unwrap().extend(found);
                    return ignore::WalkState::Continue;
                }
            };
            if let Some(err) = e.error() {
                let found = crate::scan::walk_diagnostics(model, err, true);
                unreadable.lock().unwrap().extend(found);
            }
            let path = e.path();
            let kind = match e.file_type() {
                Some(t) if t.is_dir() => {
                    // Hidden, the walk does not list them; editing one changes what it finds.
                    for name in [".gitignore", ".tyrignore"] {
                        let f = path.join(name);
                        if let Some(s) = stamp(&f) {
                            batch.push(entry(f, Some(s), Kind::Ignore));
                        }
                    }
                    Kind::Dir
                }
                Some(t) if t.is_file() && is_scanned(exts, path) => {
                    if known(&model.rel_path(path)) {
                        Kind::Known
                    } else {
                        Kind::Other
                    }
                }
                _ => return ignore::WalkState::Continue,
            };
            // As `look` takes them: on Windows a directory listing's times can lag the file's.
            let s = crate::store::entry_stamp(&e);
            batch.push(entry(path.to_path_buf(), s, kind));
            ignore::WalkState::Continue
        })
    });
    let mut walked = all.into_inner().unwrap_or_else(|e| e.into_inner());
    // Comparing paths by their components is slow: most of the walk's time on a large
    // tree, found in no order. The keys, made on the walk's threads, give the same order
    // here, all paths sharing the root. The model entry, put first, and the projects'
    // walks, appended one after another, are put in place by `DiskState::from_entries`,
    // fast on entries almost in order.
    walked.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    let mut out = vec![entry(
        model.model_path.clone(),
        stamp(&model.model_path),
        Kind::Model,
    )];
    // The list of known gaps is read with the model. One that comes changes the time of the
    // root directory, and is found by the walk that follows.
    let list = crate::known_gaps::path(model);
    if let Some(s) = stamp(&list) {
        out.push(entry(list, Some(s), Kind::Model));
    }
    out.extend(walked.into_iter().map(|(_, e)| e));
    let mut unreadable = unreadable.into_inner().unwrap_or_else(|e| e.into_inner());
    crate::diagnostic::sort_diagnostics(&mut unreadable);
    (out, unreadable)
}

/// A path's bytes with each separator made the lowest byte: as bytes, keys are in the
/// order of their paths' components, for paths without `.` or `..` components or doubled
/// separators.
fn order_key(path: &Path) -> Vec<u8> {
    let sep = |c: &u8| *c == b'/' || (cfg!(windows) && *c == b'\\');
    let bytes = path.as_os_str().as_encoded_bytes();
    bytes.iter().map(|c| if sep(c) { 0 } else { *c }).collect()
}

/// Whether `rel` is one of a project's known files (sorted, as
/// [`crate::scan::Project::known_files`]).
pub(crate) fn known_in(known: &[String]) -> impl Fn(&str) -> bool + Sync + '_ {
    move |rel| known.binary_search_by(|k| k.as_str().cmp(rel)).is_ok()
}

impl DiskState {
    /// The walk of the snapshot's project and of each external loaded with it, the files
    /// each scan found tags in known.
    pub fn walk(snap: &Snapshot) -> DiskState {
        #[cfg(test)]
        tests::WALKS.with(|n| n.set(n.get() + 1));
        DiskState::walk_by(snap, &|member, p| {
            walk_project(&p.model, member, &known_in(&p.known_files))
        })
    }

    /// [`DiskState::walk`], each project's walk as `walk` gives it, its entries numbered as
    /// its first argument says.
    pub(crate) fn walk_by(snap: &Snapshot, walk: &WalkOne) -> DiskState {
        let mut entries = Vec::new();
        let mut unreadable = Vec::new();
        for (member, p) in snap.projects().enumerate() {
            if let Some(p) = p {
                let (found, problems) = walk(member, p);
                entries.extend(found);
                unreadable.extend(problems.into_iter().map(|d| (member, d)));
            }
        }
        DiskState {
            unreadable,
            ..DiskState::from_entries(entries)
        }
    }

    /// A state of these entries: sorted by path, each path once (the first given).
    pub fn from_entries(mut entries: Vec<Entry>) -> DiskState {
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        entries.dedup_by(|a, b| a.path == b.path);
        DiskState {
            entries,
            unreadable: Vec::new(),
        }
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// What the walk of project `member` could not read, as the scan reports it.
    pub fn unreadable(&self, member: usize) -> Vec<Diagnostic> {
        (self.unreadable.iter())
            .filter(|(m, _)| *m == member)
            .map(|(_, d)| d.clone())
            .collect()
    }

    /// The entry of `path`, if the state has it.
    pub fn get(&self, path: &Path) -> Option<&Entry> {
        (self
            .entries
            .binary_search_by(|e| e.path.as_path().cmp(path))
            .ok())
        .map(|i| &self.entries[i])
    }

    /// This state, found for the projects of `before`, for those of `after`: what it holds
    /// of a project both have, by the number `after` gives it, and `walk` of the others,
    /// whose numbers come with it.
    pub(crate) fn follow(
        &self,
        before: &Snapshot,
        after: &Snapshot,
        walk: &WalkOne,
    ) -> (DiskState, Vec<usize>) {
        let file = |p: Option<&std::sync::Arc<Project>>| p.map(|p| p.model.model_path.clone());
        let old: Vec<Option<PathBuf>> = before.projects().map(file).collect();
        let mut number = vec![None; old.len()];
        let mut new = Vec::new();
        for (member, p) in after.projects().enumerate() {
            let Some(p) = p else { continue };
            match old
                .iter()
                .position(|o| o.as_ref() == Some(&p.model.model_path))
            {
                Some(was) => number[was] = Some(member),
                None => new.push((member, p)),
            }
        }
        let numbered = |m: usize| number.get(m).copied().flatten();
        let mut entries: Vec<Entry> = (self.entries.iter())
            .filter_map(|e| {
                Some(Entry {
                    member: numbered(e.member)?,
                    ..e.clone()
                })
            })
            .collect();
        let mut unreadable: Vec<(usize, Diagnostic)> = (self.unreadable.iter())
            .filter_map(|(m, d)| Some((numbered(*m)?, d.clone())))
            .collect();
        for (member, p) in &new {
            let (found, problems) = walk(*member, p);
            entries.extend(found);
            unreadable.extend(problems.into_iter().map(|d| (*member, d)));
        }
        unreadable.sort_by_key(|(m, _)| *m);
        let state = DiskState {
            unreadable,
            ..DiskState::from_entries(entries)
        };
        (state, new.into_iter().map(|(m, _)| m).collect())
    }

    /// This state as if `path` had not been in it: the next walk finds it changed.
    pub fn without(&self, path: &Path) -> DiskState {
        let mut out = self.clone();
        out.entries.retain(|e| e.path != path);
        out
    }

    /// The directories the walk entered.
    pub fn dirs(&self) -> impl Iterator<Item = &Path> {
        (self.entries.iter())
            .filter(|e| e.kind == Kind::Dir)
            .map(|e| e.path.as_path())
    }

    /// A quick look: the model and ignore files, the directories, the known files and the
    /// files `also` names stat'ed again, every other file as it was. `None` when nothing
    /// differs; else the state with the new stamps (and whether each stat'ed one is racy
    /// now).
    pub fn look(&self, also: &dyn Fn(&Path) -> bool) -> Option<DiskState> {
        // Before any stat: a time after it is racy.
        let taken = SystemTime::now();
        self.look_by(also, &|f| {
            let s = stamp(f);
            (s, racy(&s, taken))
        })
    }

    /// [`DiskState::look`], each path's stamp, and whether it is racy, as `stat` gives them.
    pub(crate) fn look_by(
        &self,
        also: &dyn Fn(&Path) -> bool,
        stat: &dyn Fn(&Path) -> (Stamp, bool),
    ) -> Option<DiskState> {
        let mut seen: Vec<(usize, Stamp, bool)> = Vec::new();
        let mut changed = false;
        for (i, e) in self.entries.iter().enumerate() {
            if e.kind == Kind::Other && !also(&e.path) {
                continue;
            }
            let (s, racy) = stat(&e.path);
            changed |= s != e.stamp;
            seen.push((i, s, racy));
        }
        if !changed {
            return None;
        }
        let mut now = self.clone();
        for (i, s, racy) in seen {
            let e = &mut now.entries[i];
            e.racy = racy;
            e.stamp = s;
        }
        Some(now)
    }

    /// What differs from `self` in `now`: one pass over both, sorted by path. A rescan
    /// trusts the stamps; see [`DiskState::changes_for_write`].
    pub fn changes(&self, now: &DiskState) -> Changes {
        self.diff(now, false)
    }

    /// [`DiskState::changes`], also counting as changed a file, model or ignore file whose
    /// stamp was racy in `self`, whatever its stamp in `now`: it may have been rewritten
    /// since within the clock's grain. What a write compares before it runs, so that it
    /// sees every write made before (ADR 0022); a rescan does not, or a tree just checked
    /// out would be read again at every rescan until the next walk.
    pub fn changes_for_write(&self, now: &DiskState) -> Changes {
        self.diff(now, true)
    }

    fn diff(&self, now: &DiskState, untrusted: bool) -> Changes {
        use std::cmp::Ordering;
        let mut out = Changes::default();
        let mut differs = |e: &Entry| match e.kind {
            Kind::Model => out.model = true,
            Kind::Ignore | Kind::Dir => out.walk = true,
            Kind::Known | Kind::Other => out.files.push((e.member, e.path.clone())),
        };
        let (old, new) = (&self.entries, &now.entries);
        let (mut i, mut j) = (0, 0);
        while i < old.len() || j < new.len() {
            let order = match (old.get(i), new.get(j)) {
                (Some(a), Some(b)) => a.path.cmp(&b.path),
                (Some(_), None) => Ordering::Less,
                _ => Ordering::Greater,
            };
            match order {
                Ordering::Less => {
                    differs(&old[i]);
                    i += 1;
                }
                Ordering::Greater => {
                    differs(&new[j]);
                    j += 1;
                }
                Ordering::Equal => {
                    let (a, b) = (&old[i], &new[j]);
                    let racy = untrusted && a.racy && a.kind != Kind::Dir;
                    // A file once, and something else once.
                    let kind = a.is_file() != b.is_file();
                    // Another project's file now, or its project's number is another.
                    let file = matches!(b.kind, Kind::Known | Kind::Other);
                    let moved = file && a.member != b.member;
                    if racy || kind || moved || a.stamp != b.stamp {
                        differs(b);
                    }
                    if kind || moved {
                        differs(a);
                    }
                    i += 1;
                    j += 1;
                }
            }
        }
        let members = |s: &DiskState| s.unreadable.iter().map(|(m, _)| *m).collect::<Vec<_>>();
        let mut touched: Vec<usize> = members(self).into_iter().chain(members(now)).collect();
        touched.sort_unstable();
        touched.dedup();
        out.unreadable = (touched.into_iter())
            .filter(|m| self.unreadable(*m) != now.unreadable(*m))
            .collect();
        out
    }

    /// Whether both list the same paths of the same projects with the same stamps (what is
    /// known may differ).
    pub fn same(&self, other: &DiskState) -> bool {
        self.entries.len() == other.entries.len()
            && (self.entries.iter().zip(&other.entries))
                .all(|(a, b)| a.path == b.path && a.stamp == b.stamp && a.member == b.member)
            && self.unreadable == other.unreadable
    }

    /// Whether the opened project's own model and files stand as in `other`: what differs, if
    /// anything, is in another project.
    pub fn same_own(&self, other: &DiskState) -> bool {
        let own = |s: &'_ DiskState| {
            (s.entries.iter())
                .filter(|e| e.member == 0 && !matches!(e.kind, Kind::Dir | Kind::Ignore))
                .map(|e| (e.path.clone(), e.stamp))
                .collect::<Vec<_>>()
        };
        own(self) == own(other)
    }

    /// The state after a write that started from this one, the files `written` (written or
    /// removed, [`crate::edit::written_since`]) read again into `snap`: each written file
    /// is taken as read now (a removed one left out), and so is a directory it was written
    /// in where nothing else came or went (writing through a rename changed its time); any
    /// other path keeps its stamp, so that another program's change landing meanwhile is
    /// read at the next look. Stats the written files and lists their directories: no
    /// walk, unless a written file is new to this state (then as [`DiskState::as_written`]
    /// with a walk of `snap`). Called before the written files are read
    /// ([`crate::api::Workspace::refresh_after_write`]).
    pub fn after_write(&self, snap: &Snapshot, written: &[PathBuf]) -> DiskState {
        if written.iter().any(|w| self.get(w).is_none()) {
            return self.as_written(DiskState::walk(snap), written);
        }
        let taken = SystemTime::now();
        let w = snap.world();
        let mut dirs: Vec<&Path> = written.iter().filter_map(|p| p.parent()).collect();
        dirs.sort();
        dirs.dedup();
        // Before the files' entries change: what the state lists in each directory, the
        // directory stat'ed before it is listed (a file added meanwhile is then newer).
        let mut own = Vec::new();
        for d in dirs {
            let Some(e) = self.get(d) else {
                continue;
            };
            let Some(Some(m)) = w.members.get(e.member) else {
                continue;
            };
            let at = stamp(d);
            if self.lists_as_on_disk(d, written, &m.project.model) {
                own.push((d.to_path_buf(), at));
            }
        }
        let mut now = self.clone();
        for e in now.entries.iter_mut() {
            let s = match own.iter().find(|(d, _)| *d == e.path) {
                Some((_, at)) => *at,
                None if written.contains(&e.path) => stamp(&e.path),
                None => continue,
            };
            e.stamp = s;
            e.racy = racy(&e.stamp, taken);
        }
        now.entries
            .retain(|e| e.stamp.is_some() || !written.contains(&e.path));
        now
    }

    /// Whether the directory `dir` holds on disk what this state lists in it, the files
    /// `written` left out of both: the directories and the files of a scanned type of the
    /// project of `model`, hidden ones and its model file left out. Something the walk
    /// leaves out there (an ignored directory, a nested project) makes it differ: taken as
    /// changed, which costs a walk at the next look.
    fn lists_as_on_disk(&self, dir: &Path, written: &[PathBuf], model: &Model) -> bool {
        let exts = scanned_extensions(model);
        let list = crate::known_gaps::path(model);
        let skip = |p: &Path| written.iter().any(|w| w == p) || p == model.model_path || p == list;
        let from = self.entries.partition_point(|e| e.path.as_path() <= dir);
        let mut listed: Vec<&std::ffi::OsStr> = (self.entries[from..].iter())
            .take_while(|e| e.path.starts_with(dir))
            .filter(|e| e.path.parent() == Some(dir) && e.kind != Kind::Ignore)
            .filter(|e| !skip(&e.path))
            .filter_map(|e| e.path.file_name())
            .collect();
        let Ok(rd) = crate::store::list_dir(dir) else {
            return false;
        };
        let mut found = Vec::new();
        for e in rd {
            let Ok(e) = e else {
                return false;
            };
            let path = e.path();
            let hidden = e.file_name().to_string_lossy().starts_with('.');
            let kind = e.file_type().ok();
            let walked = kind.is_some_and(|t| t.is_dir())
                || kind.is_some_and(|t| t.is_file()) && is_scanned(&exts, &path);
            if !hidden && walked && !skip(&path) {
                found.push(e.file_name());
            }
        }
        listed.sort();
        found.sort();
        listed.len() == found.len() && listed.iter().zip(&found).all(|(a, b)| *a == b.as_os_str())
    }

    /// The state a write left, from the walk `now` after it: a file the write wrote is
    /// taken as read now, and so is a directory it wrote in where nothing else was added or
    /// removed (writing through a rename changed its time); any other path keeps its stamp
    /// from `self`, the state before (none when it is new), so that another program's
    /// change landing meanwhile is read again. Both states are sorted by path.
    pub fn as_written(&self, now: DiskState, written: &[PathBuf]) -> DiskState {
        let (old, new) = (self.entries(), now.entries());
        let find = |state: &[Entry], p: &Path| state.binary_search_by(|e| e.path.as_path().cmp(p));
        // The written files, by their paths; one written by another spelling of its path
        // (a link, `\\?\`) is found by resolving the paths with its name.
        let mut mine = vec![false; new.len()];
        let mut other: Vec<&PathBuf> = Vec::new();
        for w in written {
            match find(new, w) {
                Ok(i) => mine[i] = true,
                Err(_) => other.push(w),
            }
        }
        if !other.is_empty() {
            let canon: Vec<_> = other
                .iter()
                .filter_map(|w| crate::store::canonical(w).ok())
                .collect();
            for (m, e) in mine.iter_mut().zip(new) {
                *m = *m
                    || (other.iter().any(|w| w.file_name() == e.path.file_name())
                        && crate::store::canonical(&e.path).is_ok_and(|c| canon.contains(&c)));
            }
        }
        // Sorted, as `now` is.
        let mine_paths: Vec<&Path> = (new.iter().zip(&mine))
            .filter(|(_, m)| **m)
            .map(|(e, _)| e.path.as_path())
            .collect();
        let mut dirs: Vec<&Path> = mine_paths.iter().filter_map(|p| p.parent()).collect();
        dirs.sort();
        dirs.dedup();
        // The entries directly in `dir`, the written files left out: in a sorted state they
        // follow `dir` among the paths below it.
        let others = |state: &[Entry], dir: &Path| -> Vec<PathBuf> {
            let from = state.partition_point(|e| e.path.as_path() <= dir);
            (state[from..].iter())
                .take_while(|e| e.path.starts_with(dir))
                .filter(|e| {
                    e.path.parent() == Some(dir)
                        && mine_paths.binary_search(&e.path.as_path()).is_err()
                })
                .map(|e| e.path.clone())
                .collect()
        };
        let own: Vec<PathBuf> = (dirs.into_iter())
            .filter(|d| others(old, d) == others(new, d))
            .map(Path::to_path_buf)
            .collect();
        let entries = (new.iter().zip(mine))
            .map(|(e, mine)| {
                if mine || own.binary_search(&e.path).is_ok() {
                    e.clone()
                } else {
                    let was = find(old, &e.path).ok().map(|i| &old[i]);
                    Entry {
                        stamp: was.and_then(|o| o.stamp),
                        racy: was.is_some_and(|o| o.racy),
                        ..e.clone()
                    }
                }
            })
            .collect();
        DiskState {
            unreadable: now.unreadable.clone(),
            ..DiskState::from_entries(entries)
        }
    }

    /// Mark as known the files the snapshot's scans found tags in, the others not: after
    /// a rescan, the next look stats a file that gained its first tag.
    pub fn know(&mut self, snap: &Snapshot) {
        let w = snap.world();
        for e in self.entries.iter_mut().filter(|e| e.is_file()) {
            let Some(Some(m)) = w.members.get(e.member) else {
                continue;
            };
            let p = m.project;
            e.kind = if known_in(&p.known_files)(&p.model.rel_path(&e.path)) {
                Kind::Known
            } else {
                Kind::Other
            };
        }
    }

    /// [`DiskState::know`] for a state whose files are each marked as the scans of
    /// `before` or of `snap` found them: only the files whose mark differs between the two
    /// (those that gained their first tag or lost their last) are looked up, not every
    /// path, which a write would pay for on a large tree. Gives what `know` gives; does all
    /// of `know` when the two hold other projects, or a path cannot be looked up by its
    /// name (not UTF-8).
    pub fn know_since(&mut self, before: &Snapshot, snap: &Snapshot) {
        if std::ptr::eq(before, snap) {
            return;
        }
        let (was, now) = (before.world(), snap.world());
        let same = was.members.len() == now.members.len()
            && (was.members.iter().zip(&now.members)).all(|(a, b)| match (a, b) {
                (Some(a), Some(b)) => a.project.model.root == b.project.model.root,
                (a, b) => a.is_none() && b.is_none(),
            });
        if !same {
            return self.know(snap);
        }
        for (member, pair) in was.members.iter().zip(&now.members).enumerate() {
            let (Some(a), Some(b)) = pair else {
                continue;
            };
            let p = b.project;
            let (old, new) = (&a.project.known_files, &p.known_files);
            if old == new {
                continue;
            }
            // Both sorted: the names in one and not the other, in one pass.
            let (mut i, mut j) = (0, 0);
            let mut differ: Vec<&str> = Vec::new();
            loop {
                let order = match (old.get(i), new.get(j)) {
                    (Some(o), Some(n)) => o.cmp(n),
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    (None, None) => break,
                };
                match order {
                    std::cmp::Ordering::Less => {
                        differ.push(&old[i]);
                        i += 1;
                    }
                    std::cmp::Ordering::Greater => {
                        differ.push(&new[j]);
                        j += 1;
                    }
                    std::cmp::Ordering::Equal => {
                        i += 1;
                        j += 1;
                    }
                }
            }
            for rel in differ {
                // A name made of a path that is not UTF-8 does not lead back to it.
                if rel.contains(char::REPLACEMENT_CHARACTER) {
                    return self.know(snap);
                }
                // Joined name by name: a verbatim root (`\\?\`) takes no `/` as a separator.
                let path = (rel.split('/')).fold(p.model.root.clone(), |p, c| p.join(c));
                let Ok(at) = (self.entries).binary_search_by(|e| e.path.as_path().cmp(&path))
                else {
                    // Not on disk (removed): no entry to mark.
                    continue;
                };
                let e = &mut self.entries[at];
                // Another project's path is marked by that project's names.
                if e.member == member && e.is_file() && p.model.rel_path(&e.path) == rel {
                    e.kind = match new.binary_search_by(|k| k.as_str().cmp(rel)) {
                        Ok(_) => Kind::Known,
                        Err(_) => Kind::Other,
                    };
                }
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::time::Duration;

    thread_local! {
        /// How many walks ran on this thread.
        pub(crate) static WALKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    fn copy(src: &Path, dst: &Path) {
        std::fs::create_dir_all(dst).unwrap();
        for e in std::fs::read_dir(src).unwrap().flatten() {
            let to = dst.join(e.file_name());
            if e.file_type().unwrap().is_dir() {
                copy(&e.path(), &to);
            } else {
                std::fs::copy(e.path(), &to).unwrap();
            }
        }
    }

    /// A copy of examples/brake and the customer's project beside it; the root of brake.
    pub(crate) fn brake() -> (tempfile::TempDir, PathBuf) {
        examples(&["brake", "brake-customer-reqs"])
    }

    /// A copy of the examples `names` side by side; the root of the first.
    pub(crate) fn examples(names: &[&str]) -> (tempfile::TempDir, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        for p in names {
            copy(&examples.join(p), &d.path().join(p));
        }
        let root = d.path().join(names[0]);
        (d, root)
    }

    /// Open a file, or a directory, to set its time.
    pub(crate) fn open(path: &Path) -> std::fs::File {
        let mut o = std::fs::File::options();
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            // FILE_FLAG_BACKUP_SEMANTICS: needed to open a directory.
            o.write(true).custom_flags(0x0200_0000);
        }
        #[cfg(not(windows))]
        if !path.is_dir() {
            o.write(true);
        } else {
            o.read(true);
        }
        o.open(path).unwrap()
    }

    /// Every path of the snapshot's walk moved a minute back, so that any write after
    /// shows however coarse the clock is; then the walk.
    pub(crate) fn fresh(snap: &Snapshot) -> DiskState {
        let t = SystemTime::now() - Duration::from_secs(60);
        for e in DiskState::walk(snap).entries() {
            open(&e.path).set_modified(t).unwrap();
        }
        DiskState::walk(snap)
    }

    /// <tyr-item id="5b0f4c8e-6d0c-4f3e-9d39-2f7c3a1e8b41" type="unittest">
    /// The disk state keeps the files with tags apart: a look sees a known file edited or
    /// removed, a file added (its directory's time), an ignore file or the model edited,
    /// stats no other file, and misses a file without tags rewritten in place, which a walk
    /// or a watcher's event naming it finds.
    /// <tyr-link type="verifies" target="91b1bd8c-d1d7-4a7b-9868-e323e1a83479"></tyr-link>
    /// </tyr-item>
    #[test]
    fn looks_and_walks() {
        let (_d, root) = brake();
        let reqs = root.join("requirements");
        let notes = reqs.join("notes.md");
        std::fs::write(&notes, "# Notes\n\nNo tags.\n").unwrap();
        std::fs::write(root.join(".gitignore"), "target\n").unwrap();
        let snap = Snapshot::load(&root).unwrap();
        let state = fresh(&snap);
        assert_eq!(state.get(&notes).unwrap().kind, Kind::Other);
        let sys = reqs.join("system/brake.md");
        assert_eq!(state.get(&sys).unwrap().kind, Kind::Known);
        assert_eq!(
            state.get(&root.join(".gitignore")).unwrap().kind,
            Kind::Ignore
        );
        assert_eq!(state.get(&reqs).unwrap().kind, Kind::Dir);
        assert!(state.dirs().any(|d| d == reqs));
        // The external's files too, as its own.
        let customer = |e: &Entry| e.member == 1 && e.kind == Kind::Model;
        assert!(state.entries().iter().any(customer));
        assert_eq!(state.look(&|_| false), None);

        // A known file edited: seen, and nothing else.
        let text = std::fs::read_to_string(&sys).unwrap();
        std::fs::write(&sys, format!("{text}\nMore.\n")).unwrap();
        let now = state.look(&|_| false).unwrap();
        let c = state.changes(&now);
        assert_eq!(c.files, [(0, sys.clone())]);
        assert!(!c.walk && !c.model);

        // A file without tags rewritten in place: a look misses it, unless named (a
        // watcher's event); a walk finds it.
        let state = fresh(&snap);
        std::fs::write(&notes, "# Notes\n\nStill none, longer.\n").unwrap();
        assert_eq!(state.look(&|_| false), None);
        let named = state.look(&|p| p == notes).unwrap();
        assert_eq!(state.changes(&named).files, [(0, notes.clone())]);
        let c = state.changes(&DiskState::walk(&snap));
        assert_eq!(c.files, [(0, notes.clone())]);
        assert!(!c.walk);

        // A file added: its directory's time changed, so a walk is due.
        let state = fresh(&snap);
        std::fs::write(reqs.join("new.md"), "# New\n").unwrap();
        let c = state.changes(&state.look(&|_| false).unwrap());
        assert!(c.walk && c.files.is_empty(), "{c:?}");
        let c = state.changes(&DiskState::walk(&snap));
        assert_eq!(c.files, [(0, reqs.join("new.md"))]);

        // A known file removed: seen as gone.
        let state = fresh(&snap);
        std::fs::remove_file(&sys).unwrap();
        let now = state.look(&|_| false).unwrap();
        assert_eq!(now.get(&sys).unwrap().stamp, None);
        assert!(state.changes(&now).files.contains(&(0, sys.clone())));

        // An ignore file edited in place: a walk; the model: everything read again.
        let state = fresh(&snap);
        std::fs::write(root.join(".gitignore"), "target\nbuild\n").unwrap();
        let c = state.changes(&state.look(&|_| false).unwrap());
        assert!(c.walk && !c.model);
        let state = fresh(&snap);
        let model = root.join("tyr-model.yaml");
        let text = std::fs::read_to_string(&model).unwrap();
        std::fs::write(&model, format!("{text}\n")).unwrap();
        assert!(state.changes(&state.look(&|_| false).unwrap()).model);
    }

    /// <tyr-item id="0e7f6a52-91b4-4d8e-a0c3-6c5d2b9e7f14" type="unittest">
    /// After a scan finds a tag in a file, or cannot read it as text, the disk state counts
    /// it known, and a file that lost its last tag not; the stamps stay as they were.
    /// <tyr-link type="verifies" target="91b1bd8c-d1d7-4a7b-9868-e323e1a83479"></tyr-link>
    /// </tyr-item>
    #[test]
    fn known_after_a_scan() {
        let (_d, root) = brake();
        let notes = root.join("requirements/notes.md");
        let rel = "requirements/notes.md".to_string();
        std::fs::write(&notes, "# Notes\n").unwrap();
        let snap = Snapshot::load(&root).unwrap();
        let mut state = DiskState::walk(&snap);
        assert_eq!(state.get(&notes).unwrap().kind, Kind::Other);
        std::fs::write(&notes, "# Notes\n\n<tyr-doc></tyr-doc>\n").unwrap();
        let before = state.clone();
        let snap = Snapshot::load(&root).unwrap();
        assert!(snap.project.known_files.contains(&rel));
        state.know(&snap);
        assert_eq!(state.get(&notes).unwrap().kind, Kind::Known);
        assert!(state.same(&before));
        // Not UTF-8: known, so that fixing it is seen at the next look.
        std::fs::write(&notes, [0xff, 0xfe, 0x00]).unwrap();
        let snap = Snapshot::load(&root).unwrap();
        assert!(snap.project.known_files.contains(&rel));
        std::fs::write(&notes, "# Notes\n").unwrap();
        let snap = Snapshot::load(&root).unwrap();
        state.know(&snap);
        assert_eq!(state.get(&notes).unwrap().kind, Kind::Other);
    }

    /// <tyr-item id="25f8e1be-1beb-4398-8b6f-03d4b47d57e9" type="unittest">
    /// Marking again only the files whose mark changed between two scans gives the state
    /// a pass over every path gives: for a file that gained its first tag, one that lost
    /// its last, one removed and one added, from a state marked by either scan; and with a
    /// path that is not UTF-8 (Linux).
    /// <tyr-link type="verifies" target="91b1bd8c-d1d7-4a7b-9868-e323e1a83479"></tyr-link>
    /// <tyr-link type="verifies" target="12984bd1-3098-423d-aba2-551023104653"></tyr-link>
    /// </tyr-item>
    #[test]
    fn marking_only_what_changed_is_marking_everything() {
        let (_d, root) = brake();
        let reqs = root.join("requirements");
        let notes = reqs.join("notes.md");
        std::fs::write(&notes, "# Notes\n").unwrap();
        let tagged = "# Notes\n\n<tyr-doc></tyr-doc>\n";
        let before = Snapshot::load(&root).unwrap();
        let state = DiskState::walk(&before);
        let known: Vec<PathBuf> = (state.entries().iter())
            .filter(|e| e.member == 0 && e.kind == Kind::Known)
            .map(|e| e.path.clone())
            .collect();
        assert!(known.len() >= 2, "{known:?}");
        std::fs::write(&notes, tagged).unwrap();
        std::fs::write(&known[0], "# No tags left\n").unwrap();
        std::fs::remove_file(&known[1]).unwrap();
        std::fs::write(reqs.join("new.md"), tagged).unwrap();
        let snap = Snapshot::load(&root).unwrap();
        let check = |state: &DiskState, what: &str| {
            let mut all = state.clone();
            all.know(&snap);
            let mut some = state.clone();
            some.know_since(&before, &snap);
            assert_eq!(some, all, "{what}");
            all
        };
        let all = check(&state, "marked by the scan before");
        assert_eq!(all.get(&notes).unwrap().kind, Kind::Known);
        assert_eq!(all.get(&known[0]).unwrap().kind, Kind::Other);
        assert_ne!(all, state, "nothing marked again");
        let walked = DiskState::walk(&snap);
        assert_eq!(check(&walked, "marked by the scan after"), walked);
        // Some files marked by one scan, some by the other.
        let mut mixed = state.clone();
        if let Some(e) = mixed.entries.iter_mut().find(|e| e.path == notes) {
            e.kind = Kind::Known;
        }
        check(&mixed, "marked by both");
        // Nothing changed: nothing to mark.
        let mut same = walked.clone();
        same.know_since(&snap, &snap);
        assert_eq!(same, walked);
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::ffi::OsStrExt;
            let odd = reqs.join(std::ffi::OsStr::from_bytes(b"odd-\xff.md"));
            std::fs::write(&odd, tagged).unwrap();
            let state = DiskState::walk(&snap);
            assert_eq!(state.get(&odd).unwrap().kind, Kind::Other);
            let later = Snapshot::load(&root).unwrap();
            let mut all = state.clone();
            all.know(&later);
            assert_eq!(all.get(&odd).unwrap().kind, Kind::Known);
            let mut some = state.clone();
            some.know_since(&snap, &later);
            assert_eq!(some, all, "not UTF-8");
        }
    }

    /// What a project holds, written out to compare two scans: all but the bytes read and
    /// the time taken.
    pub(crate) fn contents(snap: &Snapshot) -> Vec<String> {
        let w = snap.world();
        let mut out = Vec::new();
        for m in w.members.iter().flatten() {
            let p = m.project;
            out.push(format!("{:?}", p.items));
            out.push(format!("{:?}", p.docs));
            out.push(format!("{:?}", p.refs));
            out.push(format!("{:?}", p.lists));
            out.push(format!("{:?}", p.queries));
            out.push(format!("{:?}", p.diagnostics));
            out.push(format!("{:?}", p.known_files));
            out.push(format!("{} files", p.files_scanned));
            out.push(format!("{:?}", p.derive_errors.len()));
        }
        out
    }

    /// <tyr-item id="8f3b6d1e-2a7c-4e95-b0d4-5c9e1f7a3b62" type="unittest">
    /// A rescan that reads only the changed files, reusing the others' parses, gives what a
    /// full scan gives, after each kind of edit: a tag added to a file without one, the
    /// last tag removed, a known file edited (found by a look, and only it read), removed,
    /// renamed and made not UTF-8, a new document, an edit and a new file with tags in an
    /// external project, and a known file edited as an ignore file comes to ignore it;
    /// derived values included.
    /// <tyr-link type="verifies" target="91b1bd8c-d1d7-4a7b-9868-e323e1a83479"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_rescan_of_files_is_a_full_scan() {
        use crate::api::{Access, Workspace};
        let (_d, root) = brake();
        let reqs = root.join("requirements");
        let notes = reqs.join("notes.md");
        std::fs::write(&notes, "# Notes\n").unwrap();
        // A query over the external that counts the links into it: its answer changes with
        // this project's files alone.
        std::fs::write(
            reqs.join("open.md"),
            concat!(
                "# Open\n\n<tyr-list>\n<tyr-query project=\"tyr/brake-customer-reqs\" ",
                "q='linked_from(\"satisfies\")'/>\n</tyr-list>\n"
            ),
        )
        .unwrap();
        // A derived field: computed when the project is assembled, also from reused parses.
        let model = root.join("tyr-model.yaml");
        let text = std::fs::read_to_string(&model).unwrap();
        let key = "      - {name: key, type: sys_key, required: true, unique: true, show: true}\n";
        let derived = format!("{key}      - {{name: label, derive: '{{key}}/{{asil}}'}}\n");
        std::fs::write(&model, text.replacen(key, &derived, 1)).unwrap();
        let mut ws = Workspace::open(&root, Access::ReadWrite).unwrap().watched();
        fn label(i: &crate::scan::Item) -> Option<&str> {
            i.fields.get("label").and_then(|v| v.as_str())
        }
        let items = &ws.project().items;
        assert!(items.iter().any(|i| label(i) == Some("SYS-BRK-1/D")));
        // Aged, then scanned once: every file's parse is kept, settled.
        fresh(ws.snapshot());
        ws.refresh().unwrap();
        let mut state = DiskState::walk(ws.snapshot());
        assert!(!ws.snapshot().project.parses.is_empty());
        let item = "```xml tyr\n<tyr-item id=\"3d2c1b0a-9f8e-4d7c-b6a5-0e1f2a3b4c5d\" \
                    type=\"sys_req\" asil=\"B\" status=\"draft\">\n```\n\n### Noted\n\n\
                    The controller shall note.\n\n```xml tyr\n\
                    <tyr-field name=\"key\">SYS-BRK-77</tyr-field>\n</tyr-item>\n```\n";
        let sys = reqs.join("system/brake.md");
        let customer = root.join("../brake-customer-reqs/requirements/customer.md");
        type Edit<'a> = (&'a str, Box<dyn Fn() + 'a>);
        let edits: Vec<Edit> = vec![
            (
                "a first tag",
                Box::new(|| std::fs::write(&notes, format!("# Notes\n\n{item}")).unwrap()),
            ),
            (
                "the last tag removed",
                Box::new(|| std::fs::write(&notes, "# Notes, none\n").unwrap()),
            ),
            (
                "a known file edited",
                Box::new(|| {
                    let t = std::fs::read_to_string(&sys).unwrap();
                    std::fs::write(&sys, t.replacen("### ", "### Now ", 1)).unwrap()
                }),
            ),
            (
                "a link into the external removed",
                Box::new(|| {
                    let t = std::fs::read_to_string(&sys).unwrap();
                    let link = "<tyr-link type=\"satisfies\" target=\"b87445d4";
                    let at = t.find(link).unwrap();
                    let end = at + t[at..].find('\n').unwrap() + 1;
                    std::fs::write(&sys, format!("{}{}", &t[..at], &t[end..])).unwrap()
                }),
            ),
            (
                "a known file renamed",
                Box::new(|| std::fs::rename(&sys, reqs.join("system/brake2.md")).unwrap()),
            ),
            (
                "not UTF-8",
                Box::new(|| std::fs::write(&notes, [b'#', 0xff, 0xfe, b'\n']).unwrap()),
            ),
            (
                "a new document",
                Box::new(|| {
                    std::fs::write(reqs.join("doc.md"), "# Doc\n\n<tyr-doc></tyr-doc>\n").unwrap()
                }),
            ),
            (
                "an external's file",
                Box::new(|| {
                    let t = std::fs::read_to_string(&customer).unwrap();
                    std::fs::write(&customer, t.replacen("### ", "### Then ", 1)).unwrap()
                }),
            ),
            (
                "an external's file gains its first tag",
                Box::new(|| {
                    let f = root.join("../brake-customer-reqs/requirements/later.md");
                    let ext = "```xml tyr\n<tyr-item id=\"7c6b5a49-3e2d-4f1c-8b0a-9d8e7f6a5b4c\" \
                           type=\"customer_req\">\n```\n\n### Later\n\nLater.\n\n\
                           ```xml tyr\n</tyr-item>\n```\n";
                    std::fs::write(f, format!("# Later\n\n{ext}")).unwrap()
                }),
            ),
            (
                "a known file removed",
                Box::new(|| std::fs::remove_file(reqs.join("system/brake2.md")).unwrap()),
            ),
            (
                "a known file ignored",
                Box::new(|| {
                    std::fs::write(root.join(".gitignore"), "software/\n").unwrap();
                    let sw = reqs.join("software/brake-sw.md");
                    let t = std::fs::read_to_string(&sw).unwrap();
                    std::fs::write(&sw, t.replacen("### ", "### Gone ", 1)).unwrap()
                }),
            ),
        ];
        let t0 = SystemTime::now() - Duration::from_secs(50);
        for (k, (what, edit)) in edits.into_iter().enumerate() {
            edit();
            // What the edit changed is given a past time of its own: a look sees it however
            // coarse the clock, and the next rounds may reuse its parse.
            let t = t0 + Duration::from_secs(k as u64);
            for e in DiskState::walk(ws.snapshot()).entries() {
                if state.get(&e.path).map(|o| o.stamp) != Some(e.stamp) {
                    open(&e.path).set_modified(t).unwrap();
                }
            }
            let now = match state.look(&|_| false) {
                Some(n) if what == "a known file edited" => n,
                _ => DiskState::walk(ws.snapshot()),
            };
            let changes = state.changes(&now);
            assert!(!changes.files.is_empty(), "{what}: {changes:?}");
            let before = ws.snapshot().clone();
            ws.refresh_files(&now, &changes).unwrap();
            let full = Snapshot::load(&root).unwrap();
            assert_eq!(contents(ws.snapshot()), contents(&full), "{what}");
            // Its check and what changed since the last round, as of a full scan.
            crate::api::check::tests::assert_as_fresh(&ws, what);
            assert_eq!(
                crate::api::delta::Delta::between(&before, ws.snapshot()),
                crate::api::delta::Delta::between(&before, &full),
                "{what}"
            );
            let p = &ws.snapshot().project;
            if what == "a known file edited" {
                // The others' parses were reused: only this file was read.
                assert_eq!(p.bytes_scanned, std::fs::metadata(&sys).unwrap().len());
            }
            // A parse of each tagged file, and of no other (one ignored now).
            let parsed = |p: &crate::scan::Project| {
                let mut k: Vec<String> = p.parses.keys().cloned().collect();
                k.sort();
                k
            };
            let readable = |p: &crate::scan::Project| -> Vec<String> {
                let bad = |f: &String| {
                    p.diagnostics.iter().any(|d| {
                        d.file == *f
                            && d.item.is_none()
                            && matches!(
                                d.code,
                                crate::scan::Code::NotUtf8 | crate::scan::Code::Unreadable
                            )
                    })
                };
                p.known_files.iter().filter(|f| !bad(f)).cloned().collect()
            };
            assert_eq!(parsed(p), readable(p), "{what}");
            state = now;
            state.know(ws.snapshot());
        }
    }

    /// <tyr-item id="6a1360d2-3090-4012-921d-64958ad421e5" type="unittest">
    /// A file's parse is reused only once its time lay 2 s before the scan that read it: a
    /// file rewritten with the same length and time just after being read is read again at
    /// the next rescan, and once settled it is not read while it does not change.
    /// <tyr-link type="verifies" target="91b1bd8c-d1d7-4a7b-9868-e323e1a83479"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_parse_is_reused_only_when_settled() {
        use crate::api::{Access, Workspace};
        let (_d, root) = brake();
        let sys = root.join("requirements/system/brake.md");
        let sw = root.join("requirements/software/brake-sw.md");
        let mut ws = Workspace::open(&root, Access::ReadWrite).unwrap().watched();
        fresh(ws.snapshot());
        // Written just before the scan: its parse is not settled.
        let text = std::fs::read_to_string(&sys).unwrap();
        std::fs::write(&sys, text.replacen("shall", "SHALL", 1)).unwrap();
        ws.refresh().unwrap();
        let mut state = DiskState::walk(ws.snapshot());
        let written = state.get(&sys).unwrap().stamp.unwrap();
        // Rewritten with the same length and, as a coarse clock could, the same time.
        std::fs::write(&sys, text.replacen("shall", "MUST!", 1)).unwrap();
        open(&sys).set_modified(written.0).unwrap();
        assert_eq!(stamp(&sys), Some(written));
        // Another file's edit, at a past time of its own: what the rescan reads.
        let mut rescan = |k: u64| {
            let t = std::fs::read_to_string(&sw).unwrap();
            std::fs::write(&sw, t.replacen("### ", "### X", 1)).unwrap();
            open(&sw)
                .set_modified(SystemTime::now() - Duration::from_secs(40 - k))
                .unwrap();
            let now = DiskState::walk(ws.snapshot());
            ws.refresh_files(&now, &state.changes(&now)).unwrap();
            let full = Snapshot::load(&root).unwrap();
            assert_eq!(contents(ws.snapshot()), contents(&full));
            state = now;
            state.know(ws.snapshot());
            let p = &ws.snapshot().project;
            let seen = p.items.iter().any(|i| i.data.contains("MUST!"));
            (p.bytes_scanned, seen)
        };
        let sw_len = || std::fs::metadata(&sw).unwrap().len();
        // The unsettled file is read again, and its new text seen.
        assert_eq!(rescan(0), (sw_len() + written.1, true));
        // Aged, it is read once more and is settled from then on: not read again.
        open(&sys)
            .set_modified(SystemTime::now() - Duration::from_secs(60))
            .unwrap();
        assert_eq!(rescan(1), (sw_len() + written.1, true));
        assert_eq!(rescan(2), (sw_len(), true));
    }

    /// <tyr-item id="8ec10a25-b531-4695-9c8a-de2192824fc9" type="unittest">
    /// Only a watched workspace keeps the files' parses, one per tagged file of the project
    /// and of each external; a changed model scans afresh, and the parses kept then are
    /// the new model's.
    /// <tyr-link type="verifies" target="91b1bd8c-d1d7-4a7b-9868-e323e1a83479"></tyr-link>
    /// </tyr-item>
    #[test]
    fn parses_are_kept_only_when_asked() {
        use crate::api::{Access, Workspace};
        let (_d, root) = brake();
        let parses = |snap: &Snapshot| -> Vec<(usize, usize)> {
            let w = snap.world();
            (w.members.iter().flatten())
                .map(|m| (m.project.parses.len(), m.project.known_files.len()))
                .collect()
        };
        let none = |snap: &Snapshot| parses(snap).iter().all(|p| p.0 == 0);
        assert!(none(&Snapshot::load(&root).unwrap()));
        let ws = Workspace::open(&root, Access::ReadWrite).unwrap();
        assert!(none(ws.snapshot()));
        let mut ws = ws.watched();
        fresh(ws.snapshot());
        ws.refresh().unwrap();
        let kept = parses(ws.snapshot());
        assert_eq!(kept.len(), 2);
        assert!(
            kept.iter().all(|&(n, known)| n > 0 && n == known),
            "{kept:?}"
        );

        // A model edit: the items of system/ take their title from their key now.
        let state = DiskState::walk(ws.snapshot());
        let model = root.join("tyr-model.yaml");
        let text = std::fs::read_to_string(&model).unwrap();
        let titled = text.replacen(
            "  - name: sys_req\n",
            "  - name: sys_req\n    title: {field: key}\n",
            1,
        );
        assert_ne!(titled, text);
        std::fs::write(&model, titled).unwrap();
        open(&model)
            .set_modified(SystemTime::now() - Duration::from_secs(30))
            .unwrap();
        let now = state.look(&|_| false).unwrap();
        let changes = state.changes(&now);
        assert!(changes.model);
        ws.refresh_files(&now, &changes).unwrap();
        let title = |ws: &Workspace| {
            let items = &ws.snapshot().project.items;
            let it = items.iter().find(|i| i.file.ends_with("brake.md")).unwrap();
            it.title.clone()
        };
        assert_eq!(title(&ws), "SYS-BRK-1");
        // The next rescan reuses the parse made with the new model.
        let mut state = now;
        state.know(ws.snapshot());
        let sw = root.join("requirements/software/brake-sw.md");
        std::fs::write(&sw, std::fs::read_to_string(&sw).unwrap() + "\nMore.\n").unwrap();
        open(&sw)
            .set_modified(SystemTime::now() - Duration::from_secs(20))
            .unwrap();
        let now = state.look(&|_| false).unwrap();
        ws.refresh_files(&now, &state.changes(&now)).unwrap();
        let p = &ws.snapshot().project;
        assert_eq!(p.bytes_scanned, std::fs::metadata(&sw).unwrap().len());
        assert_eq!(title(&ws), "SYS-BRK-1");
    }

    /// <tyr-item id="c9ea2ac7-a09b-457c-86eb-f7d80bc58cdf" type="unittest">
    /// A stamp whose time lay within 2 s of the moment it was taken, or after it, is not
    /// trusted before a write: the next state counts the file as changed though a rewrite
    /// kept its time and length, also after a look that did not stat it, while a rescan
    /// trusts it; a file stamped earlier is trusted, and a directory is never counted so.
    /// <tyr-link type="verifies" target="91b1bd8c-d1d7-4a7b-9868-e323e1a83479"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_racy_stamp_is_not_trusted() {
        let (_d, root) = brake();
        let reqs = root.join("requirements");
        let notes = reqs.join("notes.md");
        std::fs::write(&notes, "# Notes\n").unwrap();
        let snap = Snapshot::load(&root).unwrap();
        // Rewritten with the same length, keeping the time, as a coarse clock does.
        let rewrite = |text: &str| {
            let was = stamp(&notes).unwrap();
            std::fs::write(&notes, text).unwrap();
            open(&notes).set_modified(was.0).unwrap();
            assert_eq!(stamp(&notes), Some(was));
        };
        let files = |a: &DiskState, b: &DiskState| a.changes_for_write(b).files;

        // Stamped long before the walk: trusted, and the rewrite goes unseen.
        let old = fresh(&snap);
        assert!(old.entries().iter().all(|e| !e.racy));
        rewrite("# Nodes\n");
        assert_eq!(files(&old, &DiskState::walk(&snap)), []);

        // Written just before the walk: racy, and the rewrite is read. A file added beside
        // it is racy too; its directory, racy as well, does not call for a walk.
        std::fs::write(&notes, "# Notes\n").unwrap();
        let added = reqs.join("added.md");
        std::fs::write(&added, "# Added\n").unwrap();
        let state = DiskState::walk(&snap);
        assert!(state.get(&notes).unwrap().racy);
        assert!(state.get(&reqs).unwrap().racy);
        rewrite("# Nodes\n");
        let c = state.changes_for_write(&DiskState::walk(&snap));
        assert_eq!(c.files, [(0, added), (0, notes.clone())]);
        assert!(!c.walk && !c.model);
        // A rescan trusts it.
        assert!(state.changes(&DiskState::walk(&snap)).is_empty());
        // A look, finding a known file changed, does not stat it: it stays racy.
        let sys = reqs.join("system/brake.md");
        std::fs::write(&sys, std::fs::read_to_string(&sys).unwrap() + "\nMore.\n").unwrap();
        let looked = state.look(&|_| false).unwrap();
        assert!(looked.get(&notes).unwrap().racy);
        let c = files(&looked, &DiskState::walk(&snap));
        assert!(c.contains(&(0, notes.clone())), "{c:?}");
        // Once stamped long before a walk, it is trusted again.
        open(&notes)
            .set_modified(SystemTime::now() - Duration::from_secs(60))
            .unwrap();
        assert!(!DiskState::walk(&snap).get(&notes).unwrap().racy);
        // A time in the future is racy.
        open(&notes)
            .set_modified(SystemTime::now() + Duration::from_secs(60))
            .unwrap();
        assert!(DiskState::walk(&snap).get(&notes).unwrap().racy);
    }

    /// <tyr-item id="36adde89-0808-48ad-bcb2-24a99abbd4fa" type="unittest">
    /// A rescan that finds no file of a scanned type changed, only a directory's time (a
    /// file of another type added), keeps the snapshot as it is, not a copy of it.
    /// <tyr-link type="verifies" target="91b1bd8c-d1d7-4a7b-9868-e323e1a83479"></tyr-link>
    /// </tyr-item>
    #[test]
    fn refresh_files_keeps_a_snapshot_with_nothing_changed() {
        use crate::api::{Access, Workspace};
        let (_d, root) = brake();
        let mut ws = Workspace::open(&root, Access::ReadWrite).unwrap().watched();
        let state = fresh(ws.snapshot());
        std::fs::write(root.join("requirements/picture.png"), "not text").unwrap();
        let now = state.look(&|_| false).unwrap();
        let changes = state.changes(&now);
        assert!(changes.walk && changes.files.is_empty(), "{changes:?}");
        let before = ws.snapshot().clone();
        ws.refresh_files(&now, &changes).unwrap();
        assert!(std::sync::Arc::ptr_eq(&before, ws.snapshot()));
        // A file changed: a new snapshot.
        let now = DiskState::walk(ws.snapshot());
        let sys = root.join("requirements/system/brake.md");
        std::fs::write(&sys, std::fs::read_to_string(&sys).unwrap() + "\nMore.\n").unwrap();
        let later = DiskState::walk(ws.snapshot());
        ws.refresh_files(&later, &now.changes(&later)).unwrap();
        assert!(!std::sync::Arc::ptr_eq(&before, ws.snapshot()));
    }

    /// The walk as it was made on one thread, kept to compare the parallel one with.
    fn walk_serial(model: &Model, member: usize, known: &dyn Fn(&str) -> bool) -> Vec<Entry> {
        let exts = scanned_extensions(model);
        let taken = SystemTime::now();
        let entry = |path: PathBuf, stamp: Stamp, kind| Entry {
            racy: racy(&stamp, taken),
            path,
            stamp,
            kind,
            member,
        };
        let mut out = vec![entry(
            model.model_path.clone(),
            stamp(&model.model_path),
            Kind::Model,
        )];
        for e in walker(model).build().flatten() {
            let path = e.path();
            let kind = match e.file_type() {
                Some(t) if t.is_dir() => {
                    for name in [".gitignore", ".tyrignore"] {
                        let f = path.join(name);
                        if let Some(s) = stamp(&f) {
                            out.push(entry(f, Some(s), Kind::Ignore));
                        }
                    }
                    Kind::Dir
                }
                Some(t) if t.is_file() && is_scanned(&exts, path) => {
                    if known(&model.rel_path(path)) {
                        Kind::Known
                    } else {
                        Kind::Other
                    }
                }
                _ => continue,
            };
            let s = if cfg!(windows) {
                stamp(path)
            } else {
                (e.metadata().ok()).and_then(|m| Some((m.modified().ok()?, m.len())))
            };
            out.push(entry(path.to_path_buf(), s, kind));
        }
        out
    }

    /// <tyr-item id="6bcfbff7-327f-4fbd-9522-ac0d016ab06d" type="unittest">
    /// The walk on several threads gives the state the walk on one thread gave: the same
    /// paths, stamps and kinds, of the project and its external, ignored files left out.
    /// <tyr-link type="verifies" target="91b1bd8c-d1d7-4a7b-9868-e323e1a83479"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_parallel_walk_is_the_serial_walk() {
        let (_d, root) = brake();
        let reqs = root.join("requirements");
        std::fs::write(reqs.join("notes.md"), "# Notes\n").unwrap();
        std::fs::create_dir_all(root.join("build/deep")).unwrap();
        std::fs::write(root.join("build/deep/skipped.md"), "# Skipped\n").unwrap();
        std::fs::write(root.join(".gitignore"), "build\n").unwrap();
        std::fs::write(reqs.join(".tyrignore"), "draft.md\n").unwrap();
        std::fs::write(reqs.join("draft.md"), "# Draft\n").unwrap();
        // Names that sort before and after the directory's own as bytes.
        for d in ["requirements-a", "requirements.d", "requirements0"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
            std::fs::write(root.join(d).join("x.md"), "# X\n").unwrap();
        }
        let snap = Snapshot::load(&root).unwrap();
        let w = snap.world();
        let mut serial = Vec::new();
        for (member, m) in w.members.iter().enumerate() {
            let p = m.as_ref().unwrap().project;
            serial.extend(walk_serial(&p.model, member, &known_in(&p.known_files)));
        }
        let serial = DiskState::from_entries(serial);
        // The walk itself is in order, but for the model entry first.
        let p = &snap.project;
        let (walked, _) = walk_project(&p.model, 0, &known_in(&p.known_files));
        assert!(walked[1..].is_sorted_by(|a, b| a.path <= b.path));
        let parallel = DiskState::walk(&snap);
        assert_eq!(parallel, serial);
        let paths: Vec<&Path> = parallel
            .entries()
            .iter()
            .map(|e| e.path.as_path())
            .collect();
        assert!(paths.is_sorted());
        let mut bytes = paths.clone();
        bytes.sort_by_key(|p| order_key(p));
        assert_eq!(bytes, paths);
        assert!(parallel.entries().iter().any(|e| e.member == 1));
        assert!(parallel.get(&reqs.join(".tyrignore")).is_some());
        assert!(parallel.get(&reqs.join("draft.md")).is_none());
        assert!(parallel.get(&root.join("build/deep/skipped.md")).is_none());
        assert_eq!(
            parallel.get(&reqs.join("notes.md")).unwrap().kind,
            Kind::Other
        );
    }

    /// <tyr-item id="89c6ee84-ac51-44a2-9d68-e5d554a2e2b9" type="unittest">
    /// A known file written again with the same bytes and read again keeps the state of the
    /// files: the new snapshot shares the old one's check (not run again) and its graph,
    /// and differs in nothing; one byte changed gives a state and a check of its own, and
    /// prose changed outside items keeps the state unless the model has the check read
    /// prose for plain keys. A workspace that keeps no parses checks every snapshot. A
    /// template read again gives a state of its own.
    /// <tyr-link type="verifies" target="91b1bd8c-d1d7-4a7b-9868-e323e1a83479"></tyr-link>
    /// <tyr-link type="verifies" target="23bc0544-1b4c-4930-97d1-f3c7f1417abd"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_file_read_back_the_same_keeps_the_snapshot() {
        use crate::api::{Access, Workspace, check, delta::Delta, scope::Scope};
        let (_d, root) = brake();
        let sys = root.join("requirements/system/brake.md");
        let text = std::fs::read_to_string(&sys).unwrap();
        for (watched, plain) in [(true, false), (false, false), (true, true)] {
            if plain {
                let model = root.join("tyr-model.yaml");
                let m = std::fs::read_to_string(&model).unwrap();
                std::fs::write(&model, format!("{m}\nplain_keys: warn\n")).unwrap();
            }
            let mut ws = Workspace::open(&root, Access::ReadWrite).unwrap();
            if watched {
                ws = ws.watched();
            }
            let mut state = fresh(ws.snapshot());
            ws.refresh().unwrap();
            let top = ws.project().model.root.clone();
            let runs = || crate::check::runs(&top);
            let all = Scope::resolve(&ws, &[]).unwrap();
            let checked = check::diagnostics(&ws, &all, true, false);
            let mut round = |bytes: &str, k: u64| {
                std::fs::write(&sys, bytes).unwrap();
                let t = SystemTime::now() - Duration::from_secs(40 - k);
                open(&sys).set_modified(t).unwrap();
                let now = state.look(&|_| false).unwrap();
                let changes = state.changes(&now);
                let old = ws.snapshot().clone();
                let n = runs();
                ws.refresh_files(&now, &changes).unwrap();
                let after = check::diagnostics(&ws, &all, true, false);
                state = now;
                (old, ws.snapshot().clone(), after, runs() - n)
            };
            let (old, new, after, ran) = round(&text, 1);
            assert_eq!(std::sync::Arc::ptr_eq(&old.memo, &new.memo), watched);
            assert_eq!(std::sync::Arc::ptr_eq(&old.graph, &new.graph), watched);
            assert_eq!(ran, usize::from(!watched));
            assert_eq!(after, checked);
            assert!(Delta::between(&old, &new).is_empty());
            let changed = text.replacen("### Brake on", "### Brake  on", 1);
            let (old, new, after, ran) = round(&changed, 2);
            assert!(!std::sync::Arc::ptr_eq(&old.memo, &new.memo));
            assert_eq!(ran, 1);
            assert_ne!(after, checked);
            let prose = format!("{changed}\nSee SYS-BRK-2 in prose.\n");
            let (old, new, after, _) = round(&prose, 3);
            let kept = std::sync::Arc::ptr_eq(&old.memo, &new.memo);
            assert_eq!(kept, watched && !plain);
            let plain_key = |d: &crate::diagnostic::Diagnostic| {
                d.code == crate::diagnostic::Code::PlainKey && d.message.contains("SYS-BRK-2")
            };
            assert_eq!(after.iter().any(plain_key), plain);
            crate::api::check::tests::assert_as_fresh(&ws, "prose");
            std::fs::write(&sys, &text).unwrap();
        }
        // A template the walk reads again (a Markdown file without tags): the check reads
        // it, so the state is not kept, whatever the files with tags hold.
        let model = root.join("tyr-model.yaml");
        let m = std::fs::read_to_string(&model).unwrap();
        let m = m.replace("templates/sys_req.md.j2", "templates/sys_req.md");
        std::fs::write(&model, m.replace("\nplain_keys: warn\n", "")).unwrap();
        let template = root.join("templates/sys_req.md");
        std::fs::write(
            &template,
            "### {{ title }}\n\nThe brake controller shall ...\n",
        )
        .unwrap();
        let placeholder = "\n```xml tyr\n<tyr-item type=\"sys_req\" \
            id=\"66666666-6666-4666-8666-666666666666\" key=\"SYS-BRK-9\" asil=\"A\" \
            status=\"draft\">\n```\n\n### Left\n\nThe brake controller shall ...\n\n\
            ```xml tyr\n</tyr-item>\n```\n";
        std::fs::write(&sys, format!("{text}{placeholder}")).unwrap();
        let mut ws = Workspace::open(&root, Access::ReadWrite).unwrap().watched();
        let state = fresh(ws.snapshot());
        ws.refresh().unwrap();
        let all = Scope::resolve(&ws, &[]).unwrap();
        let held = |ws: &Workspace| {
            (check::diagnostics(ws, &all, true, false).iter())
                .any(|d| d.code == crate::diagnostic::Code::Placeholder)
        };
        assert!(held(&ws));
        std::fs::write(&template, "### {{ title }}\n\nThe controller shall ...\n").unwrap();
        let t = SystemTime::now() - Duration::from_secs(20);
        open(&template).set_modified(t).unwrap();
        let now = DiskState::walk(ws.snapshot());
        let changes = state.changes(&now);
        let old = ws.snapshot().clone();
        ws.refresh_files(&now, &changes).unwrap();
        assert!(!std::sync::Arc::ptr_eq(&old.memo, &ws.snapshot().memo));
        assert!(!held(&ws));
        crate::api::check::tests::assert_as_fresh(&ws, "template");
    }

    /// <tyr-item id="dd2caf17-b367-4504-a57d-30aa02c6d471" type="unittest" runs_on="linux, macos">
    /// A long-running workspace reports a directory its walk cannot read as a fresh check
    /// does, an `unreadable` error, and drops it once the directory is readable again.
    /// <tyr-link type="verifies" target="91e9c913-8c07-44fb-b99d-dbb07c6777b8"></tyr-link>
    /// </tyr-item>
    #[cfg(unix)]
    #[test]
    fn a_walk_error_is_kept_as_the_scan_reports_it() {
        use crate::api::{Access, Workspace};
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("p");
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(
            root.join("tyr-model.yaml"),
            "files:\n  - {name: markdown, tags: hidden}\nitems:\n  - name: req\n",
        )
        .unwrap();
        let item = "<tyr-item id=\"aaaaaaaa-0000-4000-8000-000000000001\" type=\"req\">\nA.\n</tyr-item>\n";
        std::fs::write(root.join("a.md"), item).unwrap();
        std::fs::write(root.join("src/b.md"), item.replace("01\"", "02\"")).unwrap();
        let mut ws = Workspace::open(&root, Access::ReadOnly).unwrap().watched();
        let mut state = DiskState::walk(ws.snapshot());
        let mode = |m: u32| {
            std::fs::set_permissions(root.join("src"), std::fs::Permissions::from_mode(m)).unwrap()
        };
        let unreadable = |ws: &Workspace| -> Vec<String> {
            (ws.project().diagnostics.iter())
                .filter(|d| d.code == crate::diagnostic::Code::Unreadable)
                .map(|d| format!("{} {:?}", d.file, d.severity))
                .collect()
        };
        mode(0o000);
        if std::fs::read_dir(root.join("src")).is_ok() {
            mode(0o755);
            eprintln!("a_walk_error_is_kept_as_the_scan_reports_it: skipped as root");
            return;
        }
        let now = DiskState::walk(ws.snapshot());
        let changes = state.changes(&now);
        let read = ws.refresh_files(&now, &changes);
        let (seen, items) = (unreadable(&ws), ws.project().items.len());
        crate::api::check::tests::assert_as_fresh(&ws, "unreadable");
        mode(0o755);
        read.unwrap();
        assert_eq!(changes.unreadable, [0]);
        assert_eq!((seen, items), (vec!["src Error".to_string()], 1));
        state = now;
        let now = DiskState::walk(ws.snapshot());
        ws.refresh_files(&now, &state.changes(&now)).unwrap();
        assert_eq!(unreadable(&ws), Vec::<String>::new());
        assert_eq!(ws.project().items.len(), 2);
        crate::api::check::tests::assert_as_fresh(&ws, "readable again");
    }
}
