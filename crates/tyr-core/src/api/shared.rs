//! One copy of each linked project in a server (ADR 0056). A server keeps a workspace per
//! project it serves, and each holds every project it can reach: with a product that lists
//! the projects using it, that is every project in every workspace. [`Shared`] holds the
//! copies the workspaces share, a [`Round`] what was read since one look at the disk began.
//!
//! A stale copy would be a wrong verdict, so a copy is used in the place of a read in two
//! cases only:
//! - **within a round**, when it was read in this round with the same model (its text, and
//!   that of every model it takes definitions from) and the caller found the project's files
//!   with the times they had when it was read ([`Round::copy`]). An opening has not looked
//!   yet and takes what the round read; the server then walks, and reads again what the walk
//!   found otherwise;
//! - **after a read**, when what was read is the same as the copy ([`Shared::settle`]).
//!
//! Only a project's files as they are now are shared: one read at another version, or while
//! an operation writes in memory, never comes here.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant, SystemTime};

use super::Snapshot;
use crate::diagnostic::Diagnostic;
use crate::disk::{DiskState, Entry, Kind, Stamp, known_in, racy, walk_project};
use crate::graph::Graph;
use crate::model::Model;
use crate::model::shared::Texts;
use crate::resolver::{self, Locations};
use crate::scan::{Keep, Parses, Project, SETTLED};
use crate::{Result, model::index};

/// A loaded project with its graph, as the workspaces hold it.
pub(super) type Held = (Arc<Project>, Arc<Graph>);

/// A copy for as long as a workspace or a read holds it.
type Lent = (Weak<Project>, Weak<Graph>);

/// The copies of a server's workspaces, by model file: not by id, or two copies of one
/// project would become one. A copy no workspace and no read holds any more is freed.
#[derive(Default)]
pub struct Shared {
    copies: Mutex<HashMap<PathBuf, Lent>>,
}

impl Shared {
    fn get(&self, model_path: &Path) -> Option<Held> {
        let copies = self.copies.lock().unwrap_or_else(|e| e.into_inner());
        let (project, graph) = copies.get(model_path)?;
        Some((project.upgrade()?, graph.upgrade()?))
    }

    /// The parses of the shared copy, when they were made with `model`: for a rescan to
    /// reuse those of the files that did not change since.
    pub(super) fn parses(&self, model: &Model) -> Option<Arc<Parses>> {
        let (p, _) = self.get(&model.model_path)?;
        p.model.reads_as(model).then(|| p.parses.clone())
    }

    /// `project`, just read, as the server holds it: the shared copy when that was read with
    /// the same model from files of the same times that held the same, else `project` with
    /// the graph `graph` makes, shared from now on. With `anew` it is the shared one in any
    /// case.
    pub(super) fn settle(
        &self,
        project: Project,
        anew: bool,
        graph: impl FnOnce(&Project) -> Arc<Graph>,
    ) -> Held {
        // Opened through an index it says so in its model: that copy is its workspace's own.
        if project.model.index.is_some() {
            let graph = graph(&project);
            return (Arc::new(project), graph);
        }
        if !anew
            && let Some(held) = self.get(&project.model.model_path)
            && held.0.model.reads_as(&project.model)
            && project.reads_as(&held.0)
            && project.same_times(&held.0)
        {
            return held;
        }
        let graph = graph(&project);
        let project = Arc::new(project);
        let mut copies = self.copies.lock().unwrap_or_else(|e| e.into_inner());
        copies.retain(|_, (p, _)| p.strong_count() > 0);
        copies.insert(
            project.model.model_path.clone(),
            (Arc::downgrade(&project), Arc::downgrade(&graph)),
        );
        (project, graph)
    }
}

/// What a round read, for a test that it grows with the number of projects and not with
/// its square.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    /// Projects read whole.
    pub loads: usize,
    /// Projects read again from the files that may hold tags or changed.
    pub rescans: usize,
    /// Projects walked: every directory listed, every file's time read.
    pub walks: usize,
    /// Paths whose time was read by a look, outside a walk.
    pub stats: usize,
}

/// One opening of a server, or one look at its projects, made while nothing else publishes:
/// what it read once stands for every workspace it brings up to date.
pub struct Round {
    pub shared: Arc<Shared>,
    /// Before anything was read in this round.
    pub start: SystemTime,
    copies: RefCell<HashMap<PathBuf, Copy>>,
    /// The models read, by file and whether through locations of the opened project's own,
    /// with the files read for each and their times before they were read.
    models: RefCell<HashMap<(PathBuf, bool), (Model, Stamped)>>,
    /// What this round found of each project's tree, by model file.
    walks: RefCell<HashMap<PathBuf, Rc<Walk>>>,
    /// The times this round's looks read, by path, and whether each was racy then.
    stats: RefCell<HashMap<OsString, (Stamp, bool)>>,
    counts: Cell<Counts>,
}

/// A project's walk, its files marked as its scan knows them.
struct Walk {
    project: Arc<Project>,
    entries: Vec<Entry>,
    unreadable: Vec<Diagnostic>,
}

/// Files with their times.
type Stamped = Vec<(PathBuf, Stamp)>;

struct Copy {
    held: Held,
    /// The project's files as a walk or look found them before the copy was read; `None`
    /// when it was read without one (an opening).
    files: Option<Files>,
}

/// A project's paths with their times, sorted by path, and what its walk could not read.
#[derive(PartialEq)]
struct Files {
    paths: Stamped,
    unreadable: Vec<Diagnostic>,
}

/// The files a workspace's look at the disk found, by project.
pub(super) struct Seen<'a> {
    now: &'a DiskState,
    /// By model file: which entries are the project's.
    projects: HashMap<PathBuf, (usize, Vec<usize>)>,
}

impl<'a> Seen<'a> {
    /// `now`, found for the projects of `snap`.
    pub(super) fn new(now: &'a DiskState, snap: &Snapshot) -> Seen<'a> {
        let w = snap.world();
        let mut entries = vec![Vec::new(); w.members.len()];
        for (i, e) in now.entries().iter().enumerate() {
            if let Some(of) = entries.get_mut(e.member) {
                of.push(i);
            }
        }
        let projects = (w.members.iter().zip(entries).enumerate())
            .filter_map(|(m, (p, of))| {
                Some((p.as_ref()?.project.model.model_path.clone(), (m, of)))
            })
            .collect();
        Seen { now, projects }
    }

    fn files(&self, model_path: &Path) -> Option<Files> {
        let (member, of) = self.projects.get(model_path)?;
        let entries = self.now.entries();
        Some(Files {
            paths: (of.iter())
                .map(|i| (entries[*i].path.clone(), entries[*i].stamp))
                .collect(),
            unreadable: self.now.unreadable(*member),
        })
    }

    /// Whether it found the files of the project of `model_path` as `was`; also when it did
    /// not look at that project, whose files the next walk then finds new.
    fn found(&self, model_path: &Path, was: Option<&Files>) -> bool {
        let Some((member, of)) = self.projects.get(model_path) else {
            return true;
        };
        let entries = self.now.entries();
        was.is_some_and(|was| {
            was.paths.len() == of.len()
                && (was.paths.iter().zip(of))
                    .all(|((p, s), i)| *s == entries[*i].stamp && *p == entries[*i].path)
                && was.unreadable == self.now.unreadable(*member)
        })
    }
}

impl Round {
    pub fn new(shared: &Arc<Shared>) -> Round {
        let now = SystemTime::now();
        Round {
            shared: shared.clone(),
            // A file's time can lag the clock by the file system's granularity.
            start: now.checked_sub(SETTLED).unwrap_or(now),
            copies: Default::default(),
            models: Default::default(),
            walks: Default::default(),
            stats: Default::default(),
            counts: Default::default(),
        }
    }

    pub fn counts(&self) -> Counts {
        self.counts.get()
    }

    fn count(&self, f: impl FnOnce(&mut Counts)) {
        let mut c = self.counts.get();
        f(&mut c);
        self.counts.set(c);
    }

    /// [`DiskState::walk`], each project walked once in this round. What a round reads it
    /// reads after its walk, so an older walk only makes the next look read again.
    pub fn walk(&self, snap: &Snapshot) -> DiskState {
        DiskState::walk_by(snap, &|member, p| self.walk_project(member, p))
    }

    /// [`DiskState::follow`], a project that joined walked once in this round. Its model
    /// was read before the walk, so its time is the one from before that read.
    pub(super) fn follow(
        &self,
        now: &DiskState,
        before: &Snapshot,
        after: &Snapshot,
    ) -> (DiskState, Vec<usize>) {
        now.follow(before, after, &|member, p| {
            let (mut entries, unreadable) = self.walk_project(member, p);
            let model = &p.model.model_path;
            for e in entries.iter_mut().filter(|e| e.path == *model) {
                e.stamp = (self.models.borrow().get(&(model.clone(), false)))
                    .and_then(|(_, files)| files.iter().find(|(f, _)| f == model)?.1)
                    // Not known: any time but its own.
                    .or(Some((SystemTime::UNIX_EPOCH, 0)));
            }
            (entries, unreadable)
        })
    }

    fn walk_project(&self, member: usize, p: &Arc<Project>) -> (Vec<Entry>, Vec<Diagnostic>) {
        let found = (self.walks.borrow().get(&p.model.model_path))
            .filter(|w| w.project.model.reads_as(&p.model))
            .cloned();
        let walk = found.unwrap_or_else(|| {
            self.count(|c| c.walks += 1);
            let (entries, unreadable) = walk_project(&p.model, 0, &known_in(&p.known_files));
            let walk = Rc::new(Walk {
                project: p.clone(),
                entries,
                unreadable,
            });
            (self.walks.borrow_mut()).insert(p.model.model_path.clone(), walk.clone());
            walk
        });
        // Marked for another copy of the project: its files with tags may be others.
        let other = !Arc::ptr_eq(&walk.project, p) && walk.project.known_files != p.known_files;
        let known = known_in(&p.known_files);
        let entries = (walk.entries.iter())
            .map(|e| Entry {
                member,
                kind: match e.is_file() && other {
                    true if known(&p.model.rel_path(&e.path)) => Kind::Known,
                    true => Kind::Other,
                    false => e.kind,
                },
                ..e.clone()
            })
            .collect();
        (entries, walk.unreadable.clone())
    }

    /// [`DiskState::look`] at `disk`, each path's time read once in this round.
    pub fn look(&self, disk: &DiskState, also: &dyn Fn(&Path) -> bool) -> Option<DiskState> {
        disk.look_by(also, &|f| {
            if let Some(s) = self.stats.borrow().get(f.as_os_str()) {
                return *s;
            }
            self.count(|c| c.stats += 1);
            let taken = SystemTime::now();
            let s = crate::disk::stamp(f);
            let s = (s, racy(&s, taken));
            (self.stats.borrow_mut()).insert(f.as_os_str().to_owned(), s);
            s
        })
    }

    /// The copy this round read of the project of `model`, when it stands for what the caller
    /// would read: made with the same model, of the files as the caller `seen` them. A
    /// caller that has not looked (an opening) takes what the round read.
    fn copy(&self, model: &Model, seen: Option<&Seen>) -> Option<Held> {
        if model.index.is_some() {
            return None;
        }
        let copies = self.copies.borrow();
        let c = copies.get(&model.model_path)?;
        (c.held.0.model.reads_as(model)
            && seen.is_none_or(|s| s.found(&model.model_path, c.files.as_ref())))
        .then(|| c.held.clone())
    }

    fn keep(&self, held: &Held, seen: Option<&Seen>) {
        let model = &held.0.model;
        if model.index.is_none() {
            let copy = Copy {
                held: held.clone(),
                files: seen.and_then(|s| s.files(&model.model_path)),
            };
            (self.copies.borrow_mut()).insert(model.model_path.clone(), copy);
        }
    }

    /// The model of `file` read in this round, unless one of the files it was read from
    /// changed since.
    fn model(&self, file: &Path, own: bool) -> Option<Model> {
        let models = self.models.borrow();
        let (model, files) = models.get(&(file.to_path_buf(), own))?;
        (files.iter())
            .all(|(f, s)| s.is_some() && crate::disk::stamp(f) == *s)
            .then(|| model.clone())
    }

    fn keep_model(&self, model: &Model, own: bool, texts: &Texts) {
        let files = (std::iter::once(&model.model_path))
            .chain(model.sources.iter().map(|(f, _)| f))
            .map(|f| (f.clone(), texts.stamp(f)))
            .collect();
        let model = Model {
            index: None,
            ..model.clone()
        };
        (self.models.borrow_mut()).insert((model.model_path.clone(), own), (model, files));
    }
}

/// How a load shares: not at all (the command line), with the copies of its server, and in
/// a round, with the files seen before it.
#[derive(Clone, Copy, Default)]
pub(super) struct Sharing<'a> {
    pub shared: Option<&'a Shared>,
    pub round: Option<&'a Round>,
    pub seen: Option<&'a Seen<'a>>,
    /// Projects that hold what their files do: taken as they are when their model is the same.
    pub held: Option<&'a Snapshot>,
}

impl Sharing<'_> {
    /// The model of the project tyr opens from `start`.
    pub(super) fn opened(
        &self,
        start: &Path,
        locations: &Locations,
        texts: &Texts,
    ) -> Result<Model> {
        let Some(round) = self.round else {
            return Model::discover_with(start, locations, texts);
        };
        let found = index::locate(start)?;
        // An external's model is read with the process's locations.
        let own = *locations != resolver::default_locations();
        if let Some(model) = round.model(&found.model_file, own) {
            return Ok(Model {
                index: found.via_index,
                ..model
            });
        }
        let model = Model::load_found_with(found, locations, texts)?;
        round.keep_model(&model, own, texts);
        Ok(model)
    }

    /// The model of the external project `id` in `dir`, or why it has none.
    pub(super) fn external(
        &self,
        dir: &Path,
        id: &str,
        texts: &Texts,
    ) -> std::result::Result<Model, String> {
        if let Some(round) = self.round
            && let Ok(file) = resolver::model_file_at(dir)
            && let Some(model) = round.model(&file, false)
            && model.id.as_deref() == Some(id)
        {
            return Ok(model);
        }
        let model = resolver::model_at_with(dir, id, texts)?;
        if let Some(round) = self.round {
            round.keep_model(&model, false, texts);
        }
        Ok(model)
    }

    /// The project of `model`, just read, with its graph, and how long making the graph
    /// took.
    pub(super) fn load(&self, model: Model, keep: Keep) -> (Held, Duration) {
        let held = self.held.and_then(|s| {
            let mut all = s.world().members.into_iter().zip(s.projects());
            all.find_map(|(m, p)| {
                let p = p.filter(|p| p.model.reads_as(&model))?;
                Some((p.clone(), m?.graph.clone()))
            })
        });
        if let Some(held) = held.or_else(|| self.round?.copy(&model, self.seen)) {
            return (held, Duration::ZERO);
        }
        let project = Project::scan_with(model, keep);
        let t = Instant::now();
        let new = |p: &Project| Arc::new(Graph::new(p));
        let held = match self.shared {
            Some(s) => s.settle(project, false, new),
            None => {
                let graph = new(&project);
                (Arc::new(project), graph)
            }
        };
        if let Some(round) = self.round {
            round.count(|c| c.loads += 1);
            round.keep(&held, self.seen);
        }
        (held, t.elapsed())
    }

    /// The copy this round read of a project whose files changed, when it stands for reading
    /// them ([`Round::copy`]).
    pub(super) fn reread(&self, model: &Model) -> Option<Held> {
        self.round?.copy(model, self.seen)
    }

    /// A project read again, for the workspaces after this one.
    pub(super) fn keep(&self, held: &Held) {
        if let Some(round) = self.round {
            round.count(|c| c.rescans += 1);
            round.keep(held, self.seen);
        }
    }
}
