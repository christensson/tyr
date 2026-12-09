//! The hub: one workspace per served project (the opened one and each external), their
//! revisions, and the change events (ADR 0020, 0022).
//!
//! A request runs on a clone of the project's workspace (it holds an `Arc` of the
//! snapshot), so reads run in parallel. A write runs under the hub's write gate, holds the
//! core's write lock while it runs, and publishes the snapshot it leaves behind; the
//! change against the last published snapshot becomes a `changed` event. A rescan (the
//! watcher, the 2 s poll, a write through MCP) compares the files' times first and does
//! nothing when they are as published, so tyr's own writes are not reported twice.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use tokio::sync::broadcast;
use tyr_core::api::delta::Delta;
use tyr_core::api::wire::{CheckCounts, Event, ServedProject, Source};
use tyr_core::api::{Access, Workspace};
use tyr_core::resolver::Locations;

pub(crate) type DiskState = Vec<(PathBuf, Option<SystemTime>)>;

/// The file times a workspace given to `Hub::publish` was read at.
enum Disk {
    /// Taken before the files were read.
    Read(DiskState),
    /// The workspace was written: the times from before the write, and the files it wrote.
    Wrote(Arc<DiskState>, Vec<std::path::PathBuf>),
}

/// A served project.
pub struct Project {
    /// The id used in paths: the model's id, `_` for an opened project without one.
    pub id: String,
    pub name: String,
    pub home: bool,
    pub dir: PathBuf,
    pub access: Access,
    state: Mutex<State>,
}

struct State {
    ws: Option<Workspace>,
    /// Why the project could not be loaded, when it could not.
    unavailable: Option<String>,
    revision: u64,
    /// The file times the published workspace was read at.
    disk: Arc<DiskState>,
    vcs_disk: DiskState,
}

impl Project {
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

    pub fn revision(&self) -> u64 {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .revision
    }

    pub fn served(&self) -> ServedProject {
        let s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let model = s.ws.as_ref().map(|w| w.project().model.clone());
        ServedProject {
            id: self.id.clone(),
            name: self.name.clone(),
            home: self.home,
            readonly: self.access == Access::ReadOnly,
            revision: s.revision,
            vcs: model.as_ref().is_some_and(|m| m.vcs.is_some()),
            review: model
                .as_ref()
                .is_some_and(|m| m.links.iter().any(|l| m.reviewed_type(&l.name))),
            unavailable: s.unavailable.clone(),
        }
    }
}

/// Every served project and the event bus.
pub struct Hub {
    pub instance: String,
    pub projects: Vec<Arc<Project>>,
    pub events: broadcast::Sender<Event>,
    locations: Locations,
    /// The requests from assistants to point the user at places (`tyr point`).
    pub points: crate::point::Points,
    /// Passes an answer given here on to the other UIs (`Options::relay`).
    pub relay: Option<crate::Relay>,
    /// The windows open on the events (and a terminal UI's link): who a request reaches.
    windows: std::sync::atomic::AtomicUsize,
    /// One write or rescan at a time, so snapshots are published in the order they were
    /// made.
    pub(crate) gate: Arc<tokio::sync::Mutex<()>>,
    /// Raised whenever a project's files or directories came or went: the watcher looks
    /// again at which directories to watch (`watched`) only then.
    listed: std::sync::atomic::AtomicU64,
    /// Runs in `publish` after its work, before the swap (a test waits there).
    #[cfg(test)]
    pub(crate) publishing: Mutex<Option<Box<dyn Fn() + Send + Sync>>>,
    /// How many rescans ran (a test counts what wakes the watcher).
    #[cfg(test)]
    pub(crate) rescans: std::sync::atomic::AtomicUsize,
}

/// The files a project's snapshot was read from, its externals' included, with their
/// modification times; sorted by path, each path once, so that two of them are compared
/// in one pass (`changed_files`) and a path is looked up by bisection (`as_written`).
fn disk_state(ws: &Workspace) -> DiskState {
    let snap = ws.snapshot();
    let w = snap.world();
    let mut d: DiskState = w
        .members
        .iter()
        .flatten()
        .flat_map(|m| tyr_core::scan::disk_state(&m.project.model))
        .collect();
    // Each member's list is sorted already: this joins sorted runs.
    d.sort();
    d.dedup_by(|a, b| a.0 == b.0);
    d
}

fn vcs_state(ws: &Workspace) -> DiskState {
    let paths = tyr_core::vcs::watch_paths_of(&ws.project().model);
    tyr_core::vcs::watch_state(&paths)
}

fn check_counts(ws: &Workspace) -> CheckCounts {
    let mut ws = ws.clone();
    match tyr_core::api::check::run(&mut ws, &Default::default()) {
        Ok(r) => CheckCounts {
            errors: r.errors,
            warnings: r.warnings,
        },
        Err(_) => CheckCounts::default(),
    }
}

impl Hub {
    /// Open the project at `dir` and its externals.
    pub fn open(
        dir: &Path,
        readonly: bool,
        write_externals: bool,
        locations: Locations,
    ) -> tyr_core::Result<Hub> {
        let access = if readonly {
            Access::ReadOnly
        } else {
            Access::ReadWrite
        };
        let home_ws = Workspace::open_with(dir, access, locations.clone())?.at_root();
        let mut projects = Vec::new();
        let model = home_ws.project().model.clone();
        let home_id = model.id.clone().unwrap_or_else(|| "_".into());
        let externals: Vec<(String, Option<PathBuf>, Option<String>)> = home_ws
            .snapshot()
            .externals
            .iter()
            .map(|e| {
                let why = match &e.state {
                    tyr_core::api::ExternalState::Loaded(_) => None,
                    tyr_core::api::ExternalState::Unavailable(w) => Some(w.clone()),
                };
                (
                    e.id.clone(),
                    e.location.as_ref().map(|l| l.path.clone()),
                    why,
                )
            })
            .collect();
        projects.push(Arc::new(Project::new(
            home_id.clone(),
            model.name.clone().unwrap_or(home_id),
            true,
            model.root.clone(),
            access,
            Some(home_ws),
            None,
        )));
        for (id, path, why) in externals {
            let access = if readonly || !write_externals {
                Access::ReadOnly
            } else {
                Access::ReadWrite
            };
            let (ws, unavailable) = match (&path, why) {
                (Some(p), None) => match Workspace::open_with(p, access, locations.clone()) {
                    Ok(ws) => (Some(ws.at_root()), None),
                    Err(e) => (None, Some(e.message)),
                },
                (_, Some(w)) => (None, Some(w)),
                (None, None) => (None, Some("no location".into())),
            };
            let name = ws
                .as_ref()
                .and_then(|w| w.project().model.name.clone())
                .unwrap_or_else(|| id.clone());
            projects.push(Arc::new(Project::new(
                id,
                name,
                false,
                path.unwrap_or_default(),
                access,
                ws,
                unavailable,
            )));
        }
        let (events, _) = broadcast::channel(256);
        Ok(Hub {
            instance: uuid::Uuid::new_v4().simple().to_string()[..12].to_string(),
            projects,
            events,
            locations,
            points: Default::default(),
            relay: None,
            windows: Default::default(),
            gate: Default::default(),
            listed: Default::default(),
            #[cfg(test)]
            publishing: Mutex::new(None),
            #[cfg(test)]
            rescans: Default::default(),
        })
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
        if let Some(p) = self.projects.iter().find(|p| p.id == id) {
            return Ok(p.clone());
        }
        match self
            .projects
            .iter()
            .filter(|p| last(p))
            .collect::<Vec<_>>()
            .as_slice()
        {
            [p] => Ok((*p).clone()),
            _ => Err(tyr_core::err!(
                NotFound,
                "no project '{id}' here (served: {})",
                self.projects
                    .iter()
                    .map(|p| p.id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
        }
    }

    pub fn home(&self) -> Arc<Project> {
        self.projects[0].clone()
    }

    /// Run a registry operation in a project: a read on a clone of its workspace; a write
    /// under the gate, publishing what it wrote as a change from `source`.
    pub async fn run(
        self: &Arc<Self>,
        project: &str,
        name: &str,
        args: serde_json::Value,
        source: Source,
        actor: &str,
    ) -> (tyr_core::Result<serde_json::Value>, u64) {
        let p = match self.project(project) {
            Ok(p) => p,
            Err(e) => return (Err(e), 0),
        };
        let op = match tyr_core::api::ops::find(name) {
            Ok(op) => op,
            Err(e) => return (Err(e), p.revision()),
        };
        // `review --list` reads: beside other reads, not behind the write gate.
        let write = op.writes(&args);
        let gate = if write {
            Some(self.gate.clone().lock_owned().await)
        } else {
            None
        };
        let (mut ws, revision) = match p.workspace() {
            Ok(w) => w,
            Err(e) => return (Err(e), p.revision()),
        };
        // A write into an external: its findings also name the served project's links to
        // what it changed, read from the files before and after it (`home_findings`; the
        // served project's snapshot still holds the external as it was).
        if write && !p.home {
            let home = self.home();
            let vcs = (home.workspace().ok()).and_then(|(h, _)| h.project().model.vcs);
            ws = ws.with_home(Some(tyr_core::api::Home {
                dir: home.dir.clone(),
                vcs,
            }));
        }
        // The files' times as last published (the gate keeps them so until this write is
        // published): a file the write did not change keeps its time, so that another
        // program's write landing since is read on the next tick.
        let before = write.then(|| {
            let s = p.state.lock().unwrap_or_else(|e| e.into_inner());
            s.disk.clone()
        });
        let hub = self.clone();
        let actor = actor.to_string();
        let done = tokio::task::spawn_blocking(move || {
            // The gate is held until the write is published, also when the request that
            // made it is dropped meanwhile.
            let _gate = gate;
            let (out, written) = tyr_core::edit::recording_writes(|| op.run(&mut ws, args));
            let out = out.map(|o| o.to_json());
            let Some(before) = before else {
                return (out, revision);
            };
            let rev = hub.publish(&p, ws, Disk::Wrote(before, written), source, &actor);
            (out, rev)
        })
        .await;
        done.unwrap_or_else(|e| {
            (
                Err(tyr_core::err!(Internal, "the operation failed: {e}")),
                revision,
            )
        })
    }

    /// Make `ws` the project's current workspace; when it differs from the last one, raise
    /// the revision and send `changed`. Returns the revision.
    ///
    /// `disk` says which file times `ws` was read at, which the next rescan compares with
    /// (`Disk`). A time taken after the files were read would hide a write landing between
    /// the two for good.
    fn publish(&self, p: &Project, ws: Workspace, disk: Disk, source: Source, actor: &str) -> u64 {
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
        let disk = match disk {
            Disk::Read(d) => d,
            Disk::Wrote(before, written) => as_written(&before, disk_state(&ws), &written),
        };
        let mut files: Vec<String> = changed_files(&old_disk, &disk, &ws.project().model.root);
        files.extend(delta.files.iter().cloned());
        files.sort();
        files.dedup();
        let changed = !(delta.is_empty() && files.is_empty() && old.is_some());
        let check = changed.then(|| check_counts(&ws));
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
            return s.revision;
        };
        s.revision += 1;
        let revision = s.revision;
        drop(s);
        let _ = self.events.send(Event::Changed {
            project: p.id.clone(),
            revision,
            source,
            actor: actor.to_string(),
            files,
            items: delta,
            check,
        });
        revision
    }

    /// Look at the files of every project: rescan and publish those whose files changed,
    /// and send `vcs` for those whose version control state changed. `source` says who is
    /// thought to have changed them (a write through MCP, or the disk).
    pub async fn rescan(self: &Arc<Self>, source: Source) {
        #[cfg(test)]
        self.rescans
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let gate = self.gate.clone().lock_owned().await;
        let hub = self.clone();
        let _ = tokio::task::spawn_blocking(move || {
            let _gate = gate;
            for p in &hub.projects {
                hub.rescan_one(p, source, &|| {});
            }
        })
        .await;
    }

    /// Rescan one project; `read` runs after its files were read (a test writes there).
    pub(crate) fn rescan_one(&self, p: &Project, source: Source, read: &dyn Fn()) {
        let (ws, disk, vcs_disk, unavailable) = {
            let s = p.state.lock().unwrap_or_else(|e| e.into_inner());
            (
                s.ws.clone(),
                s.disk.clone(),
                s.vcs_disk.clone(),
                s.unavailable.is_some(),
            )
        };
        let Some(mut ws) = ws else {
            // An external that was unavailable at start: try again on every tick.
            if !unavailable || p.dir.as_os_str().is_empty() {
                return;
            }
            // Taken before the files are read: a file written while they are read has a
            // later time, which is forgotten (`None`) so that the next tick reads it again.
            // A time can lag the clock by the file system's granularity: 2 s of margin.
            let start = SystemTime::now() - std::time::Duration::from_secs(2);
            if let Ok(ws) = Workspace::open_with(&p.dir, p.access, self.locations.clone()) {
                let ws = ws.at_root();
                read();
                let disk = (disk_state(&ws).into_iter())
                    .map(|(path, t)| (path, t.filter(|t| *t < start)))
                    .collect();
                self.publish(p, ws, Disk::Read(disk), Source::Disk, "");
            }
            return;
        };
        let vcs_now = vcs_state(&ws);
        if vcs_now != vcs_disk {
            let listed = !same_paths(&vcs_now, &vcs_disk);
            p.state.lock().unwrap_or_else(|e| e.into_inner()).vcs_disk = vcs_now;
            if listed {
                self.relist();
            }
            if !vcs_disk.is_empty() {
                let _ = self.events.send(Event::Vcs {
                    project: p.id.clone(),
                });
            }
        }
        // Taken before the files are read: a write landing while they are read then
        // differs on the next tick and is read then.
        let now = disk_state(&ws);
        if now == *disk {
            return;
        }
        if ws.refresh().is_err() {
            // A model being edited may be invalid for a moment: keep the last snapshot.
            return;
        }
        read();
        let actor = match source {
            Source::Mcp => "the agent (MCP)",
            _ => "",
        };
        self.publish(p, ws, Disk::Read(now), source, actor);
    }

    /// Record the files and version-control state of every project as they are now, so
    /// that the first rescan reports only what changes after the start.
    pub fn settle(&self) {
        for p in &self.projects {
            let mut s = p.state.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(ws) = &s.ws {
                let (d, v) = (disk_state(ws), vcs_state(ws));
                s.disk = Arc::new(d);
                s.vcs_disk = v;
            }
        }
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

    /// The directories to watch: those of the files the projects are read from, and the
    /// version control's. Looks at every path (`is_dir`): asked again only when `listed`
    /// changed.
    pub fn watched(&self) -> Vec<PathBuf> {
        let mut dirs: Vec<PathBuf> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for p in &self.projects {
            // Taken under the lock, looked at outside it: reads do not wait for the stats.
            let (disk, vcs_disk) = {
                let s = p.state.lock().unwrap_or_else(|e| e.into_inner());
                (s.disk.clone(), s.vcs_disk.clone())
            };
            let parents = disk.iter().chain(&vcs_disk).map(|(f, _)| {
                if f.is_dir() {
                    f.as_path()
                } else {
                    f.parent().unwrap_or(Path::new(""))
                }
            });
            for d in parents.chain([p.dir.as_path()]) {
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
        name: String,
        home: bool,
        dir: PathBuf,
        access: Access,
        ws: Option<Workspace>,
        unavailable: Option<String>,
    ) -> Project {
        Project {
            id,
            name,
            home,
            dir,
            access,
            state: Mutex::new(State {
                ws,
                unavailable,
                revision: 1,
                disk: Default::default(),
                vcs_disk: Vec::new(),
            }),
        }
    }
}

/// Whether two states list the same paths, whatever their times.
fn same_paths(a: &DiskState, b: &DiskState) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.0 == y.0)
}

/// The times a written workspace was read at, from the files' times `now` after the write:
/// a file the write wrote is taken as read now, and so is a directory it wrote in where
/// nothing else was added or removed (writing through a rename changed its time); any
/// other path keeps its time from `before` (none when it is new), so that another
/// program's change landing meanwhile is read again. Both states are sorted by path
/// (`disk_state`).
pub(crate) fn as_written(before: &DiskState, now: DiskState, written: &[PathBuf]) -> DiskState {
    // The written files, by their paths; one written by another spelling of its path
    // (a link, `\\?\`) is found by resolving the paths with its name.
    let mut mine = vec![false; now.len()];
    let mut other: Vec<&PathBuf> = Vec::new();
    for w in written {
        match now.binary_search_by(|(p, _)| p.as_path().cmp(w)) {
            Ok(i) => mine[i] = true,
            Err(_) => other.push(w),
        }
    }
    if !other.is_empty() {
        let canon: Vec<_> = other.iter().filter_map(|w| w.canonicalize().ok()).collect();
        for (m, (path, _)) in mine.iter_mut().zip(&now) {
            *m = *m
                || (other.iter().any(|w| w.file_name() == path.file_name())
                    && path.canonicalize().is_ok_and(|c| canon.contains(&c)));
        }
    }
    // Sorted, as `now` is.
    let mine_paths: Vec<&Path> = (now.iter().zip(&mine))
        .filter(|(_, m)| **m)
        .map(|((p, _), _)| p.as_path())
        .collect();
    let mut dirs: Vec<&Path> = mine_paths.iter().filter_map(|p| p.parent()).collect();
    dirs.sort();
    dirs.dedup();
    // The entries directly in `dir`, the written files left out: in a sorted state they
    // follow `dir` among the paths below it.
    let others = |state: &'_ DiskState, dir: &Path| -> Vec<PathBuf> {
        let from = state.partition_point(|(p, _)| p.as_path() <= dir);
        (state[from..].iter())
            .take_while(|(p, _)| p.starts_with(dir))
            .filter(|(p, _)| {
                p.parent() == Some(dir) && mine_paths.binary_search(&p.as_path()).is_err()
            })
            .map(|(p, _)| p.clone())
            .collect()
    };
    let own: Vec<PathBuf> = (dirs.into_iter())
        .filter(|d| others(before, d) == others(&now, d))
        .map(Path::to_path_buf)
        .collect();
    (now.into_iter().zip(mine))
        .map(|((path, t), mine)| {
            if mine || own.binary_search(&path).is_ok() {
                (path, t)
            } else {
                let old = before.binary_search_by(|(q, _)| q.as_path().cmp(&path));
                (path, old.ok().and_then(|i| before[i].1))
            }
        })
        .collect()
}

/// The files whose time differs between two states (added and removed ones included),
/// relative to `root` with `/`: those of `new` in its order, then the removed ones. Both
/// states are sorted by path (`disk_state`), so one pass over them compares them.
pub(crate) fn changed_files(old: &DiskState, new: &DiskState, root: &Path) -> Vec<String> {
    use std::cmp::Ordering;
    let rel = |p: &Path| {
        p.strip_prefix(root)
            .map(|r| r.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| p.to_string_lossy().into_owned())
    };
    // Directories are in the states for their times only (a file added or removed): only
    // the paths that differ are asked whether they are one.
    let (mut out, mut removed) = (Vec::new(), Vec::new());
    let (mut i, mut j) = (0, 0);
    while i < old.len() || j < new.len() {
        let order = match (old.get(i), new.get(j)) {
            (Some((p, _)), Some((q, _))) => p.as_path().cmp(q.as_path()),
            (Some(_), None) => Ordering::Less,
            _ => Ordering::Greater,
        };
        match order {
            Ordering::Less => {
                if !old[i].0.is_dir() {
                    removed.push(rel(&old[i].0));
                }
                i += 1;
            }
            Ordering::Greater => {
                if !new[j].0.is_dir() {
                    out.push(rel(&new[j].0));
                }
                j += 1;
            }
            Ordering::Equal => {
                if old[i].1 != new[j].1 && !new[j].0.is_dir() {
                    out.push(rel(&new[j].0));
                }
                i += 1;
                j += 1;
            }
        }
    }
    out.extend(removed);
    out
}
