//! The hub: one workspace per served project (the opened one and each external), their
//! revisions, and the change events (ADR 0020, 0022).
//!
//! A request runs on a clone of the project's workspace (it holds an `Arc` of the
//! snapshot), so reads run in parallel. A write runs under the hub's write gate, holds the
//! core's write lock while it runs (`Operation::run_from`: a walk before, reading only what
//! changed, and only what it wrote after), and publishes the snapshot it leaves behind
//! with the disk state it returns, without walking again; the change against the last
//! published snapshot becomes a `changed` event. A rescan (the
//! watcher, the 2 s look, the walk, a write through MCP) compares the files' times first
//! and does nothing when they are as published, so tyr's own writes are not reported
//! twice (ADR 0030).
//!
//! The workspaces share one copy of each project, however many of them reach it (ADR
//! 0056): every opening, look and walk is a [`Round`], in which each project is read once,
//! and a write's result becomes the shared copy.
//!
//! The web UI writes every served project, the externals too (`tyr webui`), unless
//! `--readonly` or the opened project's model marks an external `readonly: true`; MCP
//! keeps its own `--write-externals` (ADR 0013).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};
use std::task::Poll;
use std::time::SystemTime;

use tokio::sync::broadcast;
use tyr_core::api::delta::{Delta, externals_changed};
use tyr_core::api::kept::Held;
use tyr_core::api::ops::Output;
use tyr_core::api::projects::{Entry as Listed, Opener};
use tyr_core::api::shared::{Round, Shared};
use tyr_core::api::wire::{
    Broken, CheckCounts, Event, LetGo, Saw, ServedProject, Source, THERE_BY_NOW,
};
use tyr_core::api::{Access, At, Workspace};
use tyr_core::diagnostic::Severity;
use tyr_core::disk::{DiskState, Entry, Kind};
use tyr_core::model::Model;
use tyr_core::resolver::Locations;
use tyr_core::vcs::Watched;

mod entries;
mod look;

use entries::{Serving, external};

/// The version control's files with their times ([`tyr_core::vcs::watch_state`]).
pub(crate) use tyr_core::vcs::State as VcsState;

/// How a rescan finds what changed (ADR 0030).
pub(crate) enum Scan {
    /// Look at the model, the directories and the known files, and at these paths: those
    /// a watcher's events named. A changed directory makes it a walk.
    Look(BTreeSet<PathBuf>),
    /// Walk the whole tree.
    Walk,
}

/// A served project.
pub struct Project {
    /// The id used in paths: the model's id, `_` for an opened project without one.
    pub id: String,
    pub home: bool,
    pub dir: PathBuf,
    /// What the server's flags allow in it; [`Project::access`] is what the model leaves.
    granted: Access,
    /// What the opened project's model says of it now ([`Hub::follow_externals`]). Never held
    /// while `state` is taken.
    entry: Mutex<Listed>,
    state: Mutex<State>,
    /// What the server knows of the user's pins file (ADR 0032), looked at with the
    /// files: the opened project's, whose list every served project shows; `None` for an
    /// external, and until the project is loaded.
    pins: Mutex<Option<tyr_core::pins::Watch>>,
    /// What the last write left when it was cut off, as last looked at with the files.
    cut_off: Mutex<Option<String>>,
    /// The items of its folder that went ([`tyr_core::api::kept`]). Never taken while `state` is
    /// held: comparing many items takes a while.
    held: Mutex<Held>,
    /// How far it is, for the first page of a project it uses.
    pub(crate) counted: crate::using::Counted,
    /// Where its history is, found once.
    pub(crate) history: Mutex<Watched>,
}

struct State {
    ws: Option<Workspace>,
    /// Why the project could not be loaded, when it could not.
    unavailable: Option<String>,
    /// Why its files can't be read since the workspace was published, when they can't.
    broken: Option<Broken>,
    revision: u64,
    /// The last revision at which its own numbers may have changed: a change of a project
    /// that only one of its externals lists raises `revision` alone, unless it asks a query.
    counted_at: u64,
    /// The file times the published workspace was read at.
    disk: Arc<DiskState>,
    vcs_disk: VcsState,
}

/// The capabilities of `model` that [`ServedProject`] tells windows: VCS, Review, Results.
fn served_flags(model: Option<&Model>) -> (bool, bool, bool) {
    (
        model.is_some_and(|m| m.vcs.is_some()),
        model.is_some_and(|m| m.links.iter().any(|l| m.reviewed_type(&l.name))),
        model.is_some_and(|m| !m.events.is_empty()),
    )
}

impl Project {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The times of the files that the project's version control changes with the history;
    /// `walk`: also where it is asked again when it could not say so far. Else a program runs
    /// only when the repository may be another.
    fn vcs_state(&self, ws: &Workspace, walk: bool) -> VcsState {
        let mut w = self.history.lock().unwrap_or_else(|e| e.into_inner());
        w.look([&ws.project().model], walk)
    }

    /// A clone of the workspace as last published, and its revision.
    pub fn workspace(&self) -> tyr_core::Result<(Workspace, u64)> {
        let s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        match &s.ws {
            Some(ws) => Ok((ws.clone(), s.revision)),
            None => Err(tyr_core::err!(
                NotFound,
                "project '{}' is not available: {}",
                self.id,
                s.unavailable.as_deref().unwrap_or("not loaded")
            )),
        }
    }

    /// The workspace as last published, and the times of the files it was read from.
    pub(crate) fn as_read(&self) -> Option<(Workspace, Arc<DiskState>)> {
        let s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        Some((s.ws.clone()?, s.disk.clone()))
    }

    /// The workspace as last published, and which numbers it has: the same as long as nothing
    /// changed that they come from.
    pub(crate) fn to_count(&self) -> tyr_core::Result<(Workspace, u64)> {
        let s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        match &s.ws {
            Some(ws) => Ok((ws.clone(), s.counted_at)),
            None => Err(tyr_core::err!(
                NotFound,
                "{}",
                s.unavailable.as_deref().unwrap_or("not loaded")
            )),
        }
    }

    /// What the last write to the project left when it was cut off, as it is now; while
    /// another write is under way, as last looked at.
    pub(crate) fn cut_off(&self) -> Option<String> {
        let kept = self.cut_off.lock().unwrap_or_else(|e| e.into_inner());
        self.look_at_cut_off().unwrap_or_else(|| kept.clone())
    }

    /// [`tyr_core::lock::cut_off::look`]; `None` while a write is under way.
    fn look_at_cut_off(&self) -> Option<Option<String>> {
        let (ws, _) = self.workspace().ok()?;
        tyr_core::lock::cut_off::look(&ws.project().model.root).ok()
    }

    pub fn revision(&self) -> u64 {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .revision
    }

    /// Its name by its model as last read, else its id.
    pub fn name(&self) -> String {
        self.name_in(&self.state.lock().unwrap_or_else(|e| e.into_inner()))
    }

    fn name_in(&self, s: &State) -> String {
        (s.ws.as_ref())
            .and_then(|w| w.project().model.name.clone())
            .unwrap_or_else(|| self.id.clone())
    }

    pub fn served(&self) -> ServedProject {
        let kept = self.held().says().cloned();
        let readonly = self.access() == Access::ReadOnly;
        let maintained_in = (self.readonly_here()).then(|| self.dir.display().to_string());
        let s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let (vcs, review, events) = served_flags(s.ws.as_ref().map(|w| &w.project().model));
        ServedProject {
            id: self.id.clone(),
            name: self.name_in(&s),
            home: self.home,
            readonly,
            maintained_in,
            revision: s.revision,
            vcs,
            review,
            events,
            unavailable: s.unavailable.clone(),
            broken: s.broken.clone(),
            kept,
        }
    }

    fn held(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The items kept of its folder that went, as a Markdown file.
    pub(crate) fn kept_file(&self) -> tyr_core::Result<String> {
        let (ws, _) = self.workspace()?;
        // Made outside the lock: it may be long, and the next look waits for it.
        let held = self.held().clone();
        let file = held.file(&ws.project().model, &self.name());
        file.ok_or_else(|| tyr_core::err!(NotFound, "tyr keeps no items of '{}'", self.id))
    }
}

/// Who runs an operation through the hub ([`Hub::run_then`]).
pub struct By<'a> {
    /// Where the change comes from, in its `changed` event.
    pub source: Source,
    /// Who asks: the principal the request authenticated as. Its name is the change's
    /// actor (`you`, `the agent (MCP)`).
    pub who: &'a crate::Principal,
    /// A read looks at the files first ([`Hub::run_then`]), and is refused while they can't
    /// be read.
    pub look: bool,
    /// The call comes from a browser's session, a form
    /// ([`tyr_core::api::Workspace::from_a_form`]): known by its cookie, not by what it sends.
    pub form: bool,
    /// What `who` may do in the project, as its authenticator says
    /// ([`crate::Authenticator::access`]): a write is refused when it is read-only though
    /// the project is served for writing. `None`: as the project is served.
    /// Asked when the write's turn has come.
    pub access: Option<AccessOf>,
    /// What the form saw of the file a write goes into: refused when that is otherwise by then.
    pub saw: Saw,
}

/// Why a write by a form that `saw` a file as it is no longer is refused, asked with the write
/// lock held; `done` is what it does, in a word.
fn as_seen(
    ws: &Workspace,
    saw: &Saw,
    done: &'static str,
) -> impl Fn() -> tyr_core::Result<()> + use<> {
    // A path that is none of the project's the operation refuses itself.
    let file = |f: &Option<String>| tyr_core::api::document::rel_file(ws, f.as_deref()?).ok();
    let (there, new) = (file(&saw.there), file(&saw.new));
    move || match (&there, &new) {
        (Some((path, rel)), _) if !path.exists() => {
            Err(tyr_core::err!(NotFound, "{rel} is gone: nothing {done}"))
        }
        (_, Some((path, rel))) if path.exists() => {
            Err(tyr_core::err!(Conflict, "{rel}{THERE_BY_NOW}"))
        }
        _ => Ok(()),
    }
}

/// What someone may do in a served project ([`By::access`]).
pub type AccessOf = Arc<dyn Fn(&Project) -> Access + Send + Sync>;

/// The front end a write from `source` is traced as (`TYR_LOCK_TRACE`).
fn traced_as(source: Source) -> &'static str {
    match source {
        Source::Web => "web",
        Source::Mcp => "http",
        Source::Disk => "server",
    }
}

/// A write counted as waiting for the gate while it lives, its count with it.
struct Queued<'a>(usize, &'a std::sync::atomic::AtomicUsize);

impl<'a> Queued<'a> {
    fn new(n: &'a std::sync::atomic::AtomicUsize) -> Queued<'a> {
        Queued(n.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1, n)
    }
}

impl Drop for Queued<'_> {
    fn drop(&mut self) {
        self.1.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

/// An assistant's call that writes, counted as under way while a clone of it lives
/// ([`Hub::write_under_way`]).
#[derive(Clone)]
pub struct UnderWay(#[allow(dead_code)] Arc<()>);

/// The hub's gate held ([`Hub::enter`]); letting it go tells the reads waiting for it
/// ([`Hub::look_before_read`]).
pub(crate) struct Gate {
    held: Option<tokio::sync::OwnedMutexGuard<()>>,
    released: Arc<tokio::sync::Notify>,
}

impl Drop for Gate {
    fn drop(&mut self) {
        // Let go first: a read woken here may take it at once.
        drop(self.held.take());
        self.released.notify_waiters();
    }
}

/// Whether the paths a watcher's events `named` hold a file `disk` lacks that a walk would
/// find: one not hidden (as tyr's own temporary files, `.NAME.tyr-PID.tmp`, are) of an
/// extension the project's files have. Such a file is new, maybe by another spelling of
/// its path (FSEvents gives canonical ones).
fn unknown(named: &BTreeSet<PathBuf>, disk: &DiskState) -> bool {
    named.iter().any(|f| {
        disk.get(f).is_none()
            && !(f.file_name()).is_some_and(|n| n.to_string_lossy().starts_with('.'))
            && f.extension().is_some_and(|x| {
                (disk.entries().iter()).any(|e| e.is_file() && e.path.extension() == Some(x))
            })
    })
}

/// Whether the files a project was read from, with the times of `disk`, are others by now, one of
/// those `named` by the watcher among them, or a project it uses can be read now or is at
/// another version.
fn differs(ws: &Workspace, disk: &DiskState, named: &BTreeSet<PathBuf>) -> bool {
    unknown(named, disk)
        || disk.look(&|f| named.contains(f)).is_some()
        || ws.missing_moved(None)
        || ws.versions_moved()
}

#[cfg(test)]
type Looked = Box<dyn Fn(usize) + Send + Sync>;

/// Every served project and the event bus.
pub struct Hub {
    pub instance: String,
    /// The opened project first, then its externals; one its model gains while the server
    /// runs is added ([`Hub::follow_externals`]).
    projects: RwLock<Vec<Arc<Project>>>,
    serving: Serving,
    /// The copies the projects' workspaces share.
    pub(crate) shared: Arc<Shared>,
    /// Sent to through [`Hub::emit`], received through [`Hub::subscribe`]: the one place
    /// a filter by project or principal goes.
    pub(crate) events: broadcast::Sender<Event>,
    locations: Locations,
    /// The requests from assistants to point the user at places (`tyr point`).
    pub points: crate::point::Points,
    /// Passes an answer given here on to the other UIs (`Options::relay`).
    pub relay: Option<crate::Relay>,
    /// The project that opened this one as its external (`--project`), asked before each write
    /// (`Options::opened_by`).
    pub opened_by: Option<Opener>,
    /// What the last merge of each repository did not keep, for Check.
    merges: Mutex<tyr_core::api::merge::Watching>,
    /// The result files named for the opened project, and what they were judged as.
    pub(crate) runs: crate::results::Runs,
    /// The options the server was started with that say where the project is.
    pub(crate) started: crate::report::Started,
    /// The windows open on the events (and a terminal UI's link): who a request reaches.
    windows: std::sync::atomic::AtomicUsize,
    /// One write or rescan at a time, so snapshots are published in the order they were
    /// made.
    pub(crate) gate: Arc<tokio::sync::Mutex<()>>,
    /// Told whenever the gate is let go ([`Gate`]).
    released: Arc<tokio::sync::Notify>,
    /// The writes waiting for the gate: a look lets them go first ([`Hub::rescan_by`]), and
    /// `TYR_LOCK_TRACE`'s `queue` says how many there are.
    pub(crate) queued: std::sync::atomic::AtomicUsize,
    /// Held by every write counted as under way ([`Hub::write_under_way`]), and here.
    under_way: Arc<()>,
    /// The paths the watcher's events named that no rescan has looked at yet: a read that
    /// looks first looks at them too (a file that gained its first tag).
    pub(crate) pending: Mutex<BTreeSet<PathBuf>>,
    /// Raised whenever a project's files or directories came or went: the watcher looks
    /// again at which directories to watch (`watched`) only then.
    listed: std::sync::atomic::AtomicU64,
    /// Set once the server stops and its reads had their time ([`Hub::stop_reads`]).
    stopping: tokio::sync::watch::Sender<bool>,
    /// Runs in `publish` after its work, before the swap (a test waits there).
    #[cfg(test)]
    pub(crate) publishing: Mutex<Option<Box<dyn Fn() + Send + Sync>>>,
    /// Runs after each project a look came to, with its number, before the writes that wait are
    /// let go first (a test queues one there).
    #[cfg(test)]
    pub(crate) looked: Mutex<Option<Looked>>,
    /// How many rescans ran (a test counts what wakes the watcher).
    #[cfg(test)]
    pub(crate) rescans: std::sync::atomic::AtomicUsize,
    /// What each opening and each turn of a rescan of all projects read (a test counts it).
    #[cfg(test)]
    pub(crate) rounds: Mutex<Vec<tyr_core::api::shared::Counts>>,
    /// Runs in a read that may stop, before it reads (a test makes it a slow one), with how
    /// many of them were stopped.
    #[cfg(test)]
    pub(crate) reading: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
    /// Runs once a report is made, before its files are looked at again.
    #[cfg(test)]
    pub(crate) made: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
    #[cfg(test)]
    pub(crate) stopped: Arc<std::sync::atomic::AtomicUsize>,
    /// The projects counted for the first page of one they use, each time.
    #[cfg(test)]
    pub(crate) counts: Mutex<Vec<String>>,
}

pub(crate) fn check_counts(ws: &Workspace) -> CheckCounts {
    let mut ws = ws.clone();
    match tyr_core::api::check::run(&mut ws, &Default::default()) {
        Ok(r) => CheckCounts::of(
            r.diagnostics
                .iter()
                .flatten()
                .map(|d| (d.code.as_str(), d.severity == Severity::Error)),
        ),
        Err(_) => CheckCounts::default(),
    }
}

/// `ws`, just opened in `round`, read again as a walk after the opening finds its files, with
/// that walk: a change after the walk differs from it at the next look, also one that gives a
/// file an older time or removes it. What the round read stands for the read only where the
/// walk found the same files ([`Workspace::refresh_in`]).
fn read_as_walked(ws: &mut Workspace, round: &Round) -> tyr_core::Result<DiskState> {
    let mut disk = round.walk(ws.snapshot());
    ws.refresh_in(round, &disk)?;
    disk.know(ws.snapshot());
    Ok(disk)
}

/// `message` with the files of `dir` by their paths in it, but not in a command
/// (`` `tyr …` ``), which may be run anywhere.
pub(crate) fn within(dir: &Path, message: &str) -> String {
    let dir = format!("{}{}", dir.display(), std::path::MAIN_SEPARATOR);
    let parts = message.split('`').enumerate().map(|(n, part)| {
        match n % 2 == 1 && part.starts_with("tyr ") {
            true => part.to_string(),
            false => part.replace(&dir, ""),
        }
    });
    parts.collect::<Vec<_>>().join("`")
}

impl Hub {
    /// Open the project at `dir` and its externals: those for writing when
    /// `externals_writable`, unless `readonly` or the opened project's model marks one
    /// `readonly: true`.
    pub fn open(
        dir: &Path,
        readonly: bool,
        externals_writable: bool,
        locations: Locations,
    ) -> tyr_core::Result<Hub> {
        let access = if readonly {
            Access::ReadOnly
        } else {
            Access::ReadWrite
        };
        let shared = Arc::new(Shared::default());
        let round = Round::new(&shared);
        let home_ws =
            Workspace::open_shared(At::From(dir), access, locations.clone(), &round)?.at_root();
        let mut projects = Vec::new();
        let model = home_ws.project().model.clone();
        let home_id = model.id.clone().unwrap_or_else(|| "_".into());
        let serving = Serving {
            readonly,
            externals_writable,
        };
        let externals: Vec<Arc<Project>> = (home_ws.snapshot().externals.iter())
            .map(|e| Arc::new(external(&model, e, serving, &locations, &round)))
            .collect();
        projects.push(Arc::new(Project::new(
            home_id,
            true,
            model.root.clone(),
            access,
            Some(home_ws),
            None,
        )));
        projects.extend(externals);
        let (events, _) = broadcast::channel(256);
        Ok(Hub {
            instance: uuid::Uuid::new_v4().simple().to_string()[..12].to_string(),
            projects: RwLock::new(projects),
            serving,
            shared,
            events,
            locations,
            points: Default::default(),
            relay: None,
            opened_by: None,
            merges: Default::default(),
            runs: Default::default(),
            started: Default::default(),
            windows: Default::default(),
            gate: Default::default(),
            released: Default::default(),
            queued: Default::default(),
            under_way: Default::default(),
            pending: Default::default(),
            listed: Default::default(),
            stopping: Default::default(),
            #[cfg(test)]
            publishing: Mutex::new(None),
            #[cfg(test)]
            looked: Default::default(),
            #[cfg(test)]
            rescans: Default::default(),
            #[cfg(test)]
            rounds: Mutex::new(vec![round.counts()]),
            #[cfg(test)]
            reading: Mutex::new(None),
            #[cfg(test)]
            made: Mutex::new(None),
            #[cfg(test)]
            stopped: Default::default(),
            #[cfg(test)]
            counts: Default::default(),
        })
    }

    /// Send an event to every window and link subscribed: every event goes through here.
    pub fn emit(&self, ev: Event) {
        let _ = self.events.send(ev);
    }

    /// The events from now on, for `who`. Every subscriber gets every event today (the
    /// server has one user); a filter by project or principal goes here, and in what a new
    /// window is shown ([`crate::point::Points::for_new_window`]).
    pub fn subscribe(&self, _who: &crate::Principal) -> broadcast::Receiver<Event> {
        self.events.subscribe()
    }

    /// How many windows a request reaches now.
    pub fn windows(&self) -> usize {
        self.windows.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// A window opened (`true`) or closed.
    pub fn window(&self, open: bool) {
        use std::sync::atomic::Ordering::Relaxed;
        if open {
            self.windows.fetch_add(1, Relaxed);
        } else {
            self.windows.fetch_sub(1, Relaxed);
        }
    }

    pub fn project(&self, id: &str) -> tyr_core::Result<Arc<Project>> {
        let last = |p: &Project| p.id.rsplit('/').next() == Some(id);
        // `_` always names the opened project.
        if id == "_" {
            return Ok(self.home());
        }
        let projects = self.projects();
        if let Some(p) = projects.iter().find(|p| p.id == id) {
            return Ok(p.clone());
        }
        match projects
            .iter()
            .filter(|p| last(p))
            .collect::<Vec<_>>()
            .as_slice()
        {
            [p] => Ok((*p).clone()),
            _ => Err(tyr_core::err!(
                NotFound,
                "no project '{id}' here (served: {})",
                projects
                    .iter()
                    .map(|p| p.id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
        }
    }

    pub fn home(&self) -> Arc<Project> {
        self.projects()[0].clone()
    }

    /// The projects served now, the opened one first.
    pub fn projects(&self) -> Vec<Arc<Project>> {
        (self.projects.read().unwrap_or_else(|e| e.into_inner())).clone()
    }

    /// Run a registry operation in a project for `who`: a read on a clone of its workspace;
    /// a write under the gate, publishing what it wrote as a change from `source` by `who`.
    pub async fn run(
        self: &Arc<Self>,
        project: &str,
        name: &str,
        args: serde_json::Value,
        source: Source,
        who: &crate::Principal,
    ) -> (tyr_core::Result<serde_json::Value>, u64) {
        let by = By {
            source,
            who,
            look: false,
            form: false,
            access: None,
            saw: Saw::default(),
        };
        self.run_then(project, name, args, &by, |o| o.to_json())
            .await
    }

    /// [`Hub::run`] for `by`, giving the operation's result to `then` off the async
    /// workers, once the gate is released: what a front end makes of it (JSON, text) holds
    /// up no other write. With `by.look`, a read first looks at the project's known files
    /// and publishes what changed, as the 2 s look would, so that it sees a change made
    /// outside a moment before (MCP over HTTP, whose agent may have just edited a file).
    pub async fn run_then<T: Send + 'static>(
        self: &Arc<Self>,
        project: &str,
        name: &str,
        args: serde_json::Value,
        by: &By<'_>,
        then: impl FnOnce(Output) -> T + Send + 'static,
    ) -> (tyr_core::Result<T>, u64) {
        let p = match self.project(project) {
            Ok(p) => p,
            Err(e) => return (Err(e), 0),
        };
        // What only the UIs offer is no assistant's to call.
        let of_uis = (by.source == Source::Web).then(|| tyr_core::api::ops::of_uis(name));
        let op = match of_uis
            .flatten()
            .map_or_else(|| tyr_core::api::ops::find(name), Ok)
        {
            Ok(op) => op,
            Err(e) => return (Err(e), p.revision()),
        };
        let tag = traced_as(by.source);
        // `review --list` reads: beside other reads, not behind the write gate.
        let write = op.writes(&args);
        if !write && by.look {
            self.look_before_read(&p).await;
        }
        let hub = self.clone();
        let (source, actor, look) = (by.source, by.who.name.clone(), by.look);
        let (access, form, saw) = (by.access.clone(), by.form, by.saw.clone());
        let stoppable = op.stoppable(&args);
        let work = move |gate: Option<Gate>| {
            let _as = tyr_core::lock::trace_as(tag);
            let p = match &gate {
                Some(_) => hub.as_listed_now(p),
                None => p,
            };
            let (ws, revision) = match p.workspace() {
                Ok(w) => w,
                Err(e) => return (Err(e), p.revision()),
            };
            let mut ws = hub.seen_from_home(&p, ws);
            ws.from_a_form(form);
            // The files' times as last published (the gate keeps them so until this write
            // is published): the write walks and reads what changed since, and a file it
            // did not write keeps its time, so that another program's write landing
            // meanwhile is read on the next tick.
            let Some(gate) = gate else {
                // Who asks to see the files as they are (an assistant) is told that they
                // can't be read, as on stdio, not given what they held before.
                if look
                    && op.needs_project()
                    && let Some(b) = p.served().broken
                {
                    return (Err(tyr_core::err!(Model, "{}", b.message)), revision);
                }
                let out = op.run(&mut ws, args);
                if op.personal() && matches!(out, Ok(Output::Pin(_) | Output::Unpin(_))) {
                    hub.pins_written();
                }
                return (out.map(then), revision);
            };
            let reads = |p: &Project| access.as_ref().map(|a| a(p)) == Some(Access::ReadOnly);
            let may = hub.may_write(&p, source, op.name).and_then(|()| {
                match reads(&p) && p.access() == Access::ReadWrite {
                    true => Err(tyr_core::err!(
                        ReadOnly,
                        "'{}' changes files, but {actor} may only read this project",
                        op.name
                    )),
                    false => Ok(()),
                }
            });
            if let Err(e) = may {
                return (Err(e), revision);
            }
            let before = {
                let s = p.state.lock().unwrap_or_else(|e| e.into_inner());
                s.disk.clone()
            };
            // A write still waiting for the lock says so to the windows.
            let waiting = |h: &tyr_core::lock::Holder| {
                hub.emit(Event::Waiting {
                    project: p.id.clone(),
                    message: h.waiting(),
                });
            };
            // The lock may have been waited for: asked once more, with it held.
            let moves = op.name == "move" || args.get("move").is_some();
            let as_seen = as_seen(&ws, &saw, if moves { "moved" } else { "written" });
            let still = || {
                hub.still_listed(&p)
                    .and_then(|()| hub.may_write(&p, source, op.name))
                    .and_then(|()| as_seen())
            };
            let (out, disk) = op.run_from_waiting(&mut ws, args, &before, &waiting, &still);
            let rev = {
                let _span = tyr_core::lock::span("publish");
                hub.publish(&p, ws, disk, source, &actor, None)
            };
            // Written, so read: the model saved is a valid one.
            if out.is_ok() {
                hub.tell_broken(&p, None);
            }
            drop(gate);
            (out.map(then), rev)
        };
        if stoppable {
            return match self.reading(move || work(None)).await {
                Ok(done) => done,
                Err(e) => (Err(e), 0),
            };
        }
        // A task of its own: a write waits for its turn, is made and published, and holds the
        // gate until then, also when the request that made it is dropped meanwhile.
        let hub = self.clone();
        let done = tokio::spawn(async move {
            let gate = match write {
                false => None,
                true => {
                    // Its place in the queue first, then counted: a look that lets the writes
                    // counted go first takes the gate again behind them.
                    let mut gate = std::pin::pin!(hub.enter());
                    let had = std::future::poll_fn(|cx| Poll::Ready(gate.as_mut().poll(cx))).await;
                    let queued = Queued::new(&hub.queued);
                    if tyr_core::lock::tracing() {
                        let _as = tyr_core::lock::trace_as(tag);
                        tyr_core::lock::trace("queue", &queued.0.to_string());
                    }
                    match had {
                        Poll::Ready(gate) => Some(gate),
                        Poll::Pending => Some(gate.await),
                    }
                }
            };
            tokio::task::spawn_blocking(move || work(gate)).await
        })
        .await
        .flatten();
        done.unwrap_or_else(|e| {
            (
                Err(tyr_core::err!(Internal, "the operation failed: {e}")),
                0,
            )
        })
    }

    /// What `f` reads in the published workspace of `project`, off the runtime's threads,
    /// and the revision it was read at: a read no registry operation is (`places`).
    pub async fn read<T: Send + 'static>(
        &self,
        project: &str,
        f: impl FnOnce(&Workspace) -> tyr_core::Result<T> + Send + 'static,
    ) -> (tyr_core::Result<T>, u64) {
        let p = match self.project(project) {
            Ok(p) => p,
            Err(e) => return (Err(e), 0),
        };
        let done = self.reading(move || match p.workspace() {
            Ok((ws, revision)) => (f(&ws), revision),
            Err(e) => (Err(e), p.revision()),
        });
        done.await.unwrap_or_else(|e| (Err(e), 0))
    }

    /// Run `f`, which only reads, off the runtime's threads, for as long as someone waits
    /// for it: it stops ([`tyr_core::stop`]) when this future is dropped, as the server
    /// drops a request's when its client left, and is refused as busy when the server stops.
    pub async fn reading<T: Send + 'static>(
        &self,
        f: impl FnOnce() -> T + Send + 'static,
    ) -> tyr_core::Result<T> {
        let waiting = tyr_core::stop::Waiting::default();
        let flag = waiting.flag();
        #[cfg(test)]
        let (hook, stopped) = (self.reading.lock().unwrap().clone(), self.stopped.clone());
        let mut done = tokio::task::spawn_blocking(move || {
            let out = tyr_core::stop::with(&flag, || {
                #[cfg(test)]
                if let Some(hook) = hook {
                    hook();
                }
                f()
            });
            #[cfg(test)]
            if out.is_none() {
                stopped.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
            out
        });
        let mut stopping = self.stopping.subscribe();
        let done = tokio::select! {
            done = &mut done => done,
            _ = async { drop(stopping.wait_for(|s| *s).await) } => {
                drop(waiting);
                done.await
            }
        };
        match done {
            Ok(Some(out)) => Ok(out),
            Ok(None) => Err(tyr_core::err!(Busy, "tyr is stopping")),
            Err(e) => Err(tyr_core::err!(Internal, "the read failed: {e}")),
        }
    }

    /// The server stops: end the reads that still run, and those that come.
    pub(crate) fn stop_reads(&self) {
        self.stopping.send_replace(true);
    }

    /// Count a call that writes as under way until the last clone of what this gives is
    /// dropped: held by the call until it is answered, and by its work, which goes on when the
    /// client went away.
    pub fn write_under_way(&self) -> UnderWay {
        UnderWay(self.under_way.clone())
    }

    /// Whether a counted write is under way ([`Hub::write_under_way`]).
    pub fn writing(&self) -> bool {
        Arc::strong_count(&self.under_way) > 1
    }

    /// Wait until no counted write is under way; whether one was.
    pub async fn writes_end(&self) -> bool {
        let was = self.writing();
        while self.writing() {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        was
    }

    /// `ws` of the project `p`, which for an external is seen from the served project: a
    /// write's findings also name the served project's links to what it changed, as its
    /// files hold them before and after it (`home_findings`; its snapshot may be older), its history is read through the served
    /// project's version control when its own model names none, and its pins are the
    /// served project's list, described with its published workspace (ADR 0032).
    pub(crate) fn seen_from_home(&self, p: &Project, ws: Workspace) -> Workspace {
        if p.home {
            return ws;
        }
        let home = self.home();
        let opened = home.workspace().ok().map(|(h, _)| Arc::new(h));
        let vcs = (opened.as_ref()).and_then(|h| h.project().model.vcs);
        ws.with_home(Some(tyr_core::api::Home {
            dir: home.dir.clone(),
            vcs,
            id: p.id.clone(),
            // A write's refusal names the web UI started in its own directory.
            read_only: p.readonly_here().then(|| "webui".into()),
        }))
        .with_home_workspace(opened)
    }

    /// Wait for the gate: the turn of a write or a rescan, in the order they came.
    pub(crate) async fn enter(&self) -> Gate {
        Gate {
            held: Some(self.gate.clone().lock_owned().await),
            released: self.released.clone(),
        }
    }

    /// Before a read that must see the files as they are: look at the project's model,
    /// directories and known files, and at the files the watcher named since its last
    /// rescan ([`Hub::named`]), and for the projects it uses that could not be loaded; when
    /// one changed or came back, rescan and publish it under the gate
    /// (from the disk). Nothing is read when nothing changed. The stats run off the async
    /// workers; the gate is waited for on them, as a write waits for it.
    ///
    /// A read does not wait for the writes: the server's own temporary files are not
    /// looked at, and a change found while a write or rescan holds the gate (the files a
    /// write wrote and has not yet published) makes it wait only for that one to let the
    /// gate go, then look again; only a change still there then waits for the gate.
    pub(crate) async fn look_before_read(self: &Arc<Self>, p: &Arc<Project>) {
        for first in [true, false] {
            // Before the look: a release while it looks is not missed.
            let released = self.released.notified();
            tokio::pin!(released);
            released.as_mut().enable();
            let (hub, project) = (self.clone(), p.clone());
            let named = self.named();
            let changed = tokio::task::spawn_blocking(move || {
                let (ws, disk) = project.as_read()?;
                differs(&ws, &disk, &named).then_some(named)
            })
            .await;
            let Ok(Some(named)) = changed else { return };
            if first && hub.gate.try_lock().is_err() {
                released.await;
                continue;
            }
            let _span = tyr_core::lock::span("look");
            let gate = self.enter().await;
            let p = p.clone();
            let _ = tokio::task::spawn_blocking(move || {
                let _gate = gate;
                // Served from another folder since.
                let p = hub.project(&p.id).unwrap_or(p);
                let round = Round::new(&hub.shared);
                hub.rescan_one_by(&p, Source::Disk, "", &Scan::Look(named), &round, &|| {});
            })
            .await;
            return;
        }
    }

    /// Whether the files of a project are others by now than those `ws` was read from, which had
    /// the times of `disk`: the look of [`Hub::look_before_read`], and nothing is read. `before`:
    /// what the watcher had named then. Such a file that the project lacks can be another
    /// project's, and stays named until the next rescan.
    pub(crate) fn differs(
        &self,
        ws: &Workspace,
        disk: &DiskState,
        before: &BTreeSet<PathBuf>,
    ) -> bool {
        let named = self.named();
        let known = |f: &&PathBuf| !before.contains(*f) || disk.get(f).is_some();
        differs(ws, disk, &named.iter().filter(known).cloned().collect())
    }

    /// The paths the watcher's events named that its rescans have not looked at yet.
    pub(crate) fn named(&self) -> BTreeSet<PathBuf> {
        self.pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Make `ws` the project's current workspace; when it differs from the last one, raise
    /// the revision and send `changed`. Returns the revision.
    ///
    /// `disk` holds the file times `ws` was read at, which the next rescan compares with. A
    /// time taken after the files were read would hide a write landing between the two for
    /// good. `round` is the one `ws` was read in, if it was in one.
    fn publish(
        &self,
        p: &Project,
        ws: Workspace,
        mut disk: DiskState,
        source: Source,
        actor: &str,
        round: Option<&Round>,
    ) -> u64 {
        // Callers hold the gate: nothing else publishes meanwhile, so the work runs outside
        // the project's lock and reads go on with the last snapshot until the swap.
        let (old, old_disk) = {
            let s = p.state.lock().unwrap_or_else(|e| e.into_inner());
            (s.ws.clone(), s.disk.clone())
        };
        let delta = match &old {
            Some(old) => Delta::between(old.snapshot(), ws.snapshot()),
            None => Delta::default(),
        };
        // A file that gained its first tag is looked at from now on. `disk` is marked as the
        // last snapshot's scans found its files (a rescan's look or walk) or as this one's
        // (a write's): only the files whose mark changed are marked again.
        match &old {
            Some(old) => disk.know_since(old.snapshot(), ws.snapshot()),
            None => disk.know(ws.snapshot()),
        }
        let (mut files, elsewhere) = changed_files(&old_disk, &disk, &ws.project().model.root);
        files.extend(delta.files.iter().cloned());
        files.sort();
        files.dedup();
        // Why a project is missing is said in the check, and what a copy is against the version
        // named of it, which may change without a file.
        let as_was = |old: &Workspace| {
            let (old, new) = (old.snapshot(), ws.snapshot());
            old.lacks_the_same(new) && old.same_versions(new)
        };
        // Another project's files too: this one's links and check may differ by them.
        let same =
            delta.is_empty() && files.is_empty() && !elsewhere && old.as_ref().is_some_and(as_was);
        let changed = !same;
        let check = changed.then(|| check_counts(&ws));
        let (externals, model) = match &old {
            Some(old) if changed => (
                externals_changed(old.snapshot(), ws.snapshot()),
                !old.project().model.reads_as(&ws.project().model),
            ),
            _ => (Vec::new(), changed),
        };
        let flags_changed = old.as_ref().is_some_and(|old| {
            let (old, new) = (&old.project().model, &ws.project().model);
            served_flags(Some(old)) != served_flags(Some(new)) || old.name != new.name
        });
        let others_only = old.as_ref().is_some_and(|old| {
            let same = ws.snapshot().counts_as(old.snapshot());
            delta.is_empty() && files.is_empty() && !model && as_was(old) && same
        });
        let outside = source == Source::Disk;
        let new = &ws.snapshot().project;
        let kept_changed = match &old {
            Some(old) => p
                .held()
                .read(&old.snapshot().project, new, outside, moment()),
            None => {
                *p.held() = Held::new(&new.model.root);
                false
            }
        };
        #[cfg(test)]
        if let Some(hook) = &*self.publishing.lock().unwrap() {
            hook();
        }
        let listed = !same_paths(&old_disk, &disk);
        let mut s = p.state.lock().unwrap_or_else(|e| e.into_inner());
        s.disk = Arc::new(disk);
        s.unavailable = None;
        s.ws = Some(ws);
        if listed {
            self.relist();
        }
        let Some(check) = check else {
            let revision = s.revision;
            drop(s);
            if kept_changed {
                self.tell_projects();
            }
            return revision;
        };
        s.revision += 1;
        let revision = s.revision;
        if !others_only {
            s.counted_at = revision;
        }
        drop(s);
        self.emit(Event::Changed {
            project: p.id.clone(),
            revision,
            source,
            actor: actor.to_string(),
            files,
            items: delta,
            externals,
            model,
            check,
        });
        let told = p.home && self.follow_externals(round);
        if (flags_changed || kept_changed) && !told {
            self.tell_projects();
        }
        revision
    }

    /// Send what is served as it is now.
    fn tell_projects(&self) {
        self.emit(Event::Projects {
            projects: self.served(),
        });
    }

    /// What is served, as a window is told it.
    pub fn served(&self) -> Vec<ServedProject> {
        self.projects().iter().map(|p| p.served()).collect()
    }

    /// Tell every window what a project that is back lacks, once nothing more comes.
    pub(crate) fn look_at_kept(&self, now: std::time::Instant) {
        let projects = self.projects();
        if projects.iter().filter(|p| p.held().look(now)).count() > 0 {
            self.tell_projects();
        }
    }

    /// The user lets go of the items kept of project `p`, as `seen`, for every window.
    pub(crate) fn let_go(&self, p: &Project, seen: &LetGo) -> tyr_core::Result<()> {
        p.held().let_go(seen)?;
        self.tell_projects();
        Ok(())
    }

    /// Send `pins` when the user's pins file of the opened project changed since the last
    /// look: another front end pinned (a stat, and a read only while its time is recent).
    pub(crate) fn look_at_pins(&self) {
        let home = self.home();
        let mut w = home.pins.lock().unwrap_or_else(|e| e.into_inner());
        // Always there: `Hub::open` loads the opened project.
        let Some(watch) = w.as_mut() else { return };
        if watch.changed() {
            self.send_pins(&w, &|| {});
        }
    }

    /// What the last merge did not keep of the opened project's items.
    pub fn not_kept(&self) -> Vec<String> {
        let home = self.home();
        let ws = home.workspace();
        ws.map_or(Vec::new(), |(ws, _)| self.lost(&home, &ws))
    }

    /// What Check shows of project `p` above the problems: what a write cut off left, and what
    /// the last merge did not keep of the items of `ws`.
    pub(crate) fn beside_check(&self, p: &Project, ws: &Workspace) -> Vec<String> {
        p.cut_off().into_iter().chain(self.lost(p, ws)).collect()
    }

    fn lost(&self, p: &Project, ws: &Workspace) -> Vec<String> {
        // Noted before it is asked: a commit made meanwhile is another state.
        let state = p.vcs_state(ws, false);
        let mut merges = self.merges.lock().unwrap_or_else(|e| e.into_inner());
        merges.warnings(ws, &state)
    }

    /// Send `check` for each project where what a write cut off left is another than at the
    /// last look: a process was killed since its last file was read, or the files are whole
    /// again. For each, whether one small file is there.
    fn look_at_cut_offs(&self) {
        for p in &self.projects() {
            let Some(now) = p.look_at_cut_off() else {
                continue;
            };
            let mut kept = p.cut_off.lock().unwrap_or_else(|e| e.into_inner());
            if *kept != now {
                *kept = now;
                drop(kept);
                self.emit(Event::Check {
                    project: p.id.clone(),
                });
            }
        }
    }

    /// After a pin or unpin through the hub, in any served project: the file as it is now
    /// is seen, and every window is told at once. The list is read after the look, so a
    /// pin another front end made meanwhile is in it, or found by the next look.
    pub(crate) fn pins_written(&self) {
        self.pins_written_by(&|| {});
    }

    /// [`Hub::pins_written`]; `read` runs between reading a list and sending it (a test pins
    /// there).
    pub(crate) fn pins_written_by(&self, read: &dyn Fn()) {
        let home = self.home();
        let mut w = home.pins.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(watch) = w.as_mut() {
            watch.seen();
        }
        self.send_pins(&w, read);
    }

    /// Send `pins` for every served project that is loaded: the one list, as each names
    /// it. An external loaded later reads it when a window switches to it. Read and sent
    /// with the watch held: of two pins at once, the list sent last has both.
    fn send_pins(&self, _held: &MutexGuard<'_, Option<tyr_core::pins::Watch>>, read: &dyn Fn()) {
        let args = tyr_core::api::pins::PinsArgs {};
        for p in &self.projects() {
            let Ok((ws, _)) = p.workspace() else { continue };
            let ws = self.seen_from_home(p, ws);
            if let Ok(list) = tyr_core::api::pins::pins(&ws, &args) {
                read();
                self.emit(Event::Pins {
                    project: p.id.clone(),
                    list,
                });
            }
        }
    }

    /// Walk and rescan one project; `read` runs after its files were read (a test writes
    /// there).
    #[cfg(test)]
    pub(crate) fn rescan_one(&self, p: &Project, source: Source, read: &dyn Fn()) {
        let round = Round::new(&self.shared);
        self.rescan_one_by(p, source, "", &Scan::Walk, &round, read)
    }

    /// Rescan one project, finding what changed as `scan` says, and publish what changed as
    /// made by `actor`. What `round` read already is not read again.
    pub(crate) fn rescan_one_by(
        &self,
        p: &Project,
        source: Source,
        actor: &str,
        scan: &Scan,
        round: &Round,
        read: &dyn Fn(),
    ) {
        let (ws, disk, vcs_disk, unavailable, broken) = {
            let s = p.state.lock().unwrap_or_else(|e| e.into_inner());
            (
                s.ws.clone(),
                s.disk.clone(),
                s.vcs_disk.clone(),
                s.unavailable.is_some(),
                s.broken.is_some(),
            )
        };
        // Before any file is looked at.
        let folder = Held::folder(&p.dir);
        let Some(mut ws) = ws else {
            // An external that was unavailable at start: try again on every tick.
            if !unavailable || p.dir.as_os_str().is_empty() {
                return;
            }
            // In its own folder, and by its own id: another project may be above it, or there.
            let at = At::In(&p.dir);
            let opened = Workspace::open_shared(at, p.granted, self.locations.clone(), round);
            let itself = |ws: &Workspace| ws.project().model.id.as_ref() == Some(&p.id);
            if let Some(ws) = opened.ok().filter(itself) {
                let mut ws = ws.at_root();
                // Tried again on the next tick.
                let Ok(disk) = read_as_walked(&mut ws, round) else {
                    return;
                };
                read();
                self.publish(p, ws, disk, Source::Disk, "", Some(round));
                self.tell_projects();
            }
            return;
        };
        let vcs_now = p.vcs_state(&ws, matches!(scan, Scan::Walk));
        if vcs_now != vcs_disk {
            let listed = !same_vcs_paths(&vcs_now, &vcs_disk);
            p.state.lock().unwrap_or_else(|e| e.into_inner()).vcs_disk = vcs_now;
            if listed {
                self.relist();
            }
            if !vcs_disk.is_empty() {
                self.emit(Event::Vcs {
                    project: p.id.clone(),
                });
            }
        }
        let tell = |e: tyr_core::Error| {
            // A model left invalid: the last snapshot stays, and the windows say so. Its
            // file by its name alone: people read this, and the cause comes sooner.
            self.tell_broken(p, Some((within(&p.dir, &e.message), e.gone)));
        };
        // Still: nothing to look at until it can be read.
        if broken && let Err(e) = ws.opens_in(round) {
            return tell(e);
        }
        // No file it looks at: a project it uses that could not be loaded, and a tag or commit
        // that came or moved in one whose version its model names.
        let back = !broken && (ws.missing_moved(Some(round)) || ws.versions_moved());
        // Taken before the files are read: a write landing while they are read then
        // differs on the next tick and is read then. A look that finds a directory or an
        // ignore file changed walks: files may have come or gone.
        let now = match scan {
            Scan::Walk => round.walk(ws.snapshot()),
            Scan::Look(named) => {
                // A file named that the state lacks: the walk finds it.
                if broken || unknown(named, &disk) {
                    round.walk(ws.snapshot())
                } else {
                    match round.look(&disk, &|f| named.contains(f)) {
                        None if !back => return p.held().stands(folder),
                        None => (*disk).clone(),
                        Some(now) => {
                            let c = disk.changes(&now);
                            match c.walk || c.model {
                                true => round.walk(ws.snapshot()),
                                false => now,
                            }
                        }
                    }
                }
            }
        };
        if now.same(&disk) && !broken && !back {
            return p.held().stands(folder);
        }
        // Only the files that changed are read, the others' parses reused (ADR 0030). Of a
        // project that could not be read, its model too: files put back as they were are no
        // change, and it can be read again.
        let before = ws.snapshot().clone();
        let done = match broken {
            true => ws.refresh_again_in(&now, &disk.changes(&now), round),
            false => ws.refresh_files_in(&now, &disk.changes(&now), round),
        };
        if let Err(e) = done {
            return tell(e);
        }
        let now = ws.follow(now, &before, Some(round));
        read();
        self.publish(p, ws, now, source, actor, Some(round));
        self.tell_broken(p, None);
    }

    /// Record why the files of `p` can't be read (`None`: they can), and tell every window
    /// when that is news. Called with the gate held, after what was read is published.
    fn tell_broken(&self, p: &Project, why: Option<(String, Option<tyr_core::Gone>)>) {
        let kept_changed = p.workspace().is_ok_and(|(ws, _)| {
            let last = &ws.snapshot().project;
            match why.as_ref().map(|(_, gone)| *gone) {
                Some(Some(gone)) => p.held().went(last, Some(gone), moment()),
                Some(None) => false,
                None => p.held().back(last, moment().0),
            }
        });
        {
            let mut s = p.state.lock().unwrap_or_else(|e| e.into_inner());
            if s.broken.as_ref().map(|b| &b.message) == why.as_ref().map(|(m, _)| m) {
                drop(s);
                if kept_changed {
                    self.tell_projects();
                }
                return;
            }
            let since = s.broken.as_ref().map(|b| b.since);
            s.broken = why.map(|(message, gone)| Broken {
                message,
                gone,
                since: since.unwrap_or_else(|| now_ms() / 1000),
            });
        }
        self.tell_projects();
    }

    /// Record the files and version-control state of every project as they are now, so
    /// that the first rescan reports only what changes after the start. A project whose files
    /// are not as the opening read them is read again.
    pub fn settle(&self) {
        let round = Round::new(&self.shared);
        for p in &self.projects() {
            let mut s = p.state.lock().unwrap_or_else(|e| e.into_inner());
            let s = &mut *s;
            if let Some(ws) = &mut s.ws {
                let mut disk = round.walk(ws.snapshot());
                if !ws.read_from(&disk) {
                    disk = match ws.refresh_in(&round, &disk) {
                        Ok(()) => {
                            disk.know(ws.snapshot());
                            disk
                        }
                        // The next walk finds every file new, and says what is wrong.
                        Err(_) => DiskState::default(),
                    };
                }
                s.disk = Arc::new(disk);
                s.vcs_disk = p.vcs_state(ws, true);
            }
        }
        // Its model may have been read again just now.
        self.follow_externals(Some(&round));
        self.relist();
    }

    /// Tell the watcher that the files or directories of a project came or went; called
    /// after the project's state took them in.
    fn relist(&self) {
        self.listed
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }

    /// A number that changes whenever the files or directories of a project came or went,
    /// so that `watched` may answer otherwise; taken before calling it.
    pub fn listed(&self) -> u64 {
        self.listed.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// The directories to watch: those the projects' walks entered, and the version
    /// control's. Asked again only when `listed` changed.
    pub fn watched(&self) -> Vec<PathBuf> {
        let mut dirs: Vec<PathBuf> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for p in &self.projects() {
            // Taken under the lock, looked at outside it: reads do not wait for the stats.
            let (disk, vcs_disk) = {
                let s = p.state.lock().unwrap_or_else(|e| e.into_inner());
                (s.disk.clone(), s.vcs_disk.clone())
            };
            let vcs = vcs_disk.iter().map(|(f, _)| {
                if f.is_dir() {
                    f.as_path()
                } else {
                    f.parent().unwrap_or(Path::new(""))
                }
            });
            for d in disk.dirs().chain(vcs).chain([p.dir.as_path()]) {
                if !d.as_os_str().is_empty() && seen.insert(d.to_path_buf()) {
                    dirs.push(d.to_path_buf());
                }
            }
        }
        dirs
    }
}

impl Project {
    fn new(
        id: String,
        home: bool,
        dir: PathBuf,
        granted: Access,
        ws: Option<Workspace>,
        unavailable: Option<String>,
    ) -> Project {
        // The opened project's file only: its list is every served project's.
        let pins = (ws.as_ref())
            .filter(|_| home)
            .map(|w| tyr_core::pins::Watch::new(&w.project().model.root));
        Project {
            id,
            home,
            held: Mutex::new(Held::new(&dir)),
            dir,
            granted,
            entry: Mutex::new(Listed::Writable),
            pins: Mutex::new(pins),
            cut_off: Mutex::default(),
            counted: Default::default(),
            history: Mutex::default(),
            state: Mutex::new(State {
                ws,
                unavailable,
                broken: None,
                revision: first_revision(),
                counted_at: 0,
                disk: Default::default(),
                vcs_disk: Vec::new(),
            }),
        }
    }
}

/// The revision a served project starts at: the milliseconds since 1970. A window left open
/// over a restart of the server, which drops what is older than what it shows, then takes
/// everything the new one says as newer, and nothing it kept by revision stands for another
/// state of the project.
fn first_revision() -> u64 {
    now_ms().max(1)
}

/// Now, for what is measured and what is shown.
fn moment() -> (std::time::Instant, u64) {
    (std::time::Instant::now(), now_ms() / 1000)
}

/// Milliseconds since 1970.
fn now_ms() -> u64 {
    (SystemTime::now().duration_since(std::time::UNIX_EPOCH)).map_or(0, |d| d.as_millis() as u64)
}

/// Whether two states list the same paths, whatever their times.
fn same_paths(a: &DiskState, b: &DiskState) -> bool {
    let (a, b) = (a.entries(), b.entries());
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.path == y.path)
}

/// Whether two lists of the version control's files list the same paths.
fn same_vcs_paths(a: &VcsState, b: &VcsState) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.0 == y.0)
}

/// The opened project's own files whose stamp differs between two states (added and removed
/// ones included), relative to its `root` with `/`: those of `new` in its order, then the
/// removed ones; and whether a file of another project differs, one it uses. Both
/// states are sorted by path, so one pass over them compares them. Directories and ignore
/// files are in the states for their times only.
pub(crate) fn changed_files(old: &DiskState, new: &DiskState, root: &Path) -> (Vec<String>, bool) {
    use std::cmp::Ordering;
    let rel = |p: &Path| {
        p.strip_prefix(root)
            .map(|r| r.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| p.to_string_lossy().into_owned())
    };
    let file = |e: &Entry| !matches!(e.kind, Kind::Dir | Kind::Ignore);
    let own = |e: &Entry| e.member == 0;
    let mut elsewhere = false;
    let (old, new) = (old.entries(), new.entries());
    let (mut out, mut removed) = (Vec::new(), Vec::new());
    let (mut i, mut j) = (0, 0);
    while i < old.len() || j < new.len() {
        let order = match (old.get(i), new.get(j)) {
            (Some(a), Some(b)) => a.path.cmp(&b.path),
            (Some(_), None) => Ordering::Less,
            _ => Ordering::Greater,
        };
        match order {
            Ordering::Less => {
                if file(&old[i]) {
                    match own(&old[i]) {
                        true => removed.push(rel(&old[i].path)),
                        false => elsewhere = true,
                    }
                }
                i += 1;
            }
            Ordering::Greater => {
                if file(&new[j]) {
                    match own(&new[j]) {
                        true => out.push(rel(&new[j].path)),
                        false => elsewhere = true,
                    }
                }
                j += 1;
            }
            Ordering::Equal => {
                if old[i].stamp != new[j].stamp && file(&new[j]) {
                    match own(&old[i]) || own(&new[j]) {
                        true => out.push(rel(&new[j].path)),
                        false => elsewhere = true,
                    }
                }
                i += 1;
                j += 1;
            }
        }
    }
    out.extend(removed);
    (out, elsewhere)
}
