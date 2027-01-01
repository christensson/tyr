//! What the opened project's model says of each project served beside it, followed while the
//! server runs: which are served, from which folder, and whether they may be written (ADR 0013,
//! "Read-only externals").
//!
//! The entries are taken after each publish of the opened project ([`Hub::follow_externals`]),
//! and before a write in another project its model file is looked at ([`Hub::as_listed_now`],
//! and once more when the write lock is held, [`Hub::still_listed`]): an entry changed in an
//! editor a moment ago counts for that write already.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

use tyr_core::api::projects::{Entry, Opener, not_listed, read_only_here};
use tyr_core::api::shared::Round;
use tyr_core::api::wire::Source;
use tyr_core::api::{Access, At, External, ExternalState, Home, Workspace};
use tyr_core::model::Model;
use tyr_core::resolver::Locations;

use super::{Hub, Project, Scan, read_as_walked};

/// How the server was started: what decides the access an external is served with, beside its
/// entry in the opened project's model.
#[derive(Clone, Copy)]
pub(super) struct Serving {
    pub readonly: bool,
    pub externals_writable: bool,
}

fn folder(e: &External) -> PathBuf {
    (e.location.as_ref()).map_or_else(PathBuf::new, |l| l.path.clone())
}

/// The external `e` of the opened project, whose model is `model`, as it is served: opened
/// when it can be.
pub(super) fn external(
    model: &Model,
    e: &External,
    serving: Serving,
    locations: &Locations,
    round: &Round,
) -> Project {
    let granted = match serving.readonly || !serving.externals_writable {
        true => Access::ReadOnly,
        false => Access::ReadWrite,
    };
    let path = folder(e);
    let (ws, unavailable) = match (&e.location, &e.state) {
        (_, ExternalState::Unavailable(why)) => (None, Some(why.clone())),
        (None, _) => (None, Some("no location".into())),
        _ => match Workspace::open_shared(At::In(&path), granted, locations.clone(), round) {
            Ok(ws) => (Some(ws.at_root()), None),
            Err(e) => (None, Some(e.message)),
        },
    };
    let project = Project::new(e.id.clone(), false, path, granted, ws, unavailable);
    if model.readonly_external(&e.id) {
        project.enter(Entry::Readonly);
    }
    project
}

/// What the opened project `home` says of the project `id`: listed by its own model, or by that
/// of one it uses, whose entries mark nothing here.
fn listed(home: &Workspace, id: &str) -> Entry {
    if home.project().model.readonly_external(id) {
        return Entry::Readonly;
    }
    match home.snapshot().external(id) {
        Some(_) => Entry::Writable,
        None => Entry::Gone,
    }
}

impl Project {
    fn entry(&self) -> Entry {
        self.entry.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Take what the opened project's model says of it; whether that is news.
    fn enter(&self, entry: Entry) -> bool {
        let mut was = self.entry.lock().unwrap_or_else(|e| e.into_inner());
        let news = *was != entry;
        *was = entry;
        news
    }

    /// Whether it may be written now: by the server's flags and by the opened project's model.
    pub fn access(&self) -> Access {
        match self.entry() {
            Entry::Writable => self.granted,
            _ => Access::ReadOnly,
        }
    }

    /// Whether the opened project's model marks it `readonly: true` now: it is changed only in
    /// its own directory.
    pub fn readonly_here(&self) -> bool {
        self.entry() == Entry::Readonly
    }
}

impl Hub {
    /// Whether the server was started with `--readonly`: nothing it serves changes a project.
    pub fn readonly(&self) -> bool {
        self.serving.readonly
    }

    /// The project `p` as it is served now that a write in it has its turn: the opened
    /// project's model file is looked at first, which may put another folder in its place.
    /// Called with the gate held.
    pub(super) fn as_listed_now(&self, p: Arc<Project>) -> Arc<Project> {
        if p.home {
            return p;
        }
        self.look_at_home_model();
        self.project(&p.id).unwrap_or(p)
    }

    /// Refused when `p` is not served from its folder any more since the write in it began.
    pub(super) fn still_listed(&self, p: &Arc<Project>) -> tyr_core::Result<()> {
        match Arc::ptr_eq(p, &self.as_listed_now(p.clone())) {
            true => Ok(()),
            false => Err(tyr_core::err!(
                Conflict,
                "nothing written: project '{}' is in another folder now by this project's model; \
                 look at it there and try again",
                p.id
            )),
        }
    }

    /// Refused when the project that opened this one, or this one's model for another project
    /// `p`, does not let it be written now. `op`: the operation, which the refusal names in the
    /// words of who asks.
    pub(super) fn may_write(
        &self,
        p: &Project,
        source: Source,
        op: &'static str,
    ) -> tyr_core::Result<()> {
        let command = match source {
            Source::Mcp => op,
            _ => "webui",
        };
        match self.refuses(p, &command.into()) {
            Some(why) => Err(tyr_core::err!(ReadOnly, "{why}")),
            None => Ok(()),
        }
    }

    fn refuses(&self, p: &Project, command: &tyr_core::shell::Word) -> Option<String> {
        if let Some(why) = (self.opened_by.as_ref()).and_then(|o| o.refuses(command)) {
            return Some(why);
        }
        if p.home {
            return None;
        }
        // With `--readonly`, or without `--write-externals`, that is the reason.
        let entry = p.entry();
        if p.granted == Access::ReadOnly && entry != Entry::Readonly {
            return None;
        }
        let home = self.home();
        let own = |ws: &Workspace| ws.project().model.externals.iter().any(|d| d.id == p.id);
        let direct = home.workspace().is_ok_and(|(ws, _)| own(&ws));
        if home.lock().broken.is_some() || !direct {
            // What was published says nothing of the model as it is; nor, for a project that only
            // another external lists, of that one's model, which nothing looked at just now.
            let from = Home {
                dir: home.dir.clone(),
                vcs: None,
                id: p.id.clone(),
                read_only: None,
            };
            return Opener::new(&from, &p.dir, self.locations.clone()).refuses(command);
        }
        match entry {
            Entry::Writable => None,
            Entry::Readonly => Some(read_only_here(&p.id, &p.dir, command)),
            _ => Some(not_listed(&p.id, &p.dir, command)),
        }
    }

    /// Read the opened project again when its model file is not the one published: its time or
    /// length differs, or, where a rewrite could have kept both, what it holds; or when it could
    /// not be read. Called with the gate held.
    fn look_at_home_model(&self) {
        let home = self.home();
        let Ok((ws, _)) = home.workspace() else {
            return;
        };
        let model = &ws.project().model;
        let (disk, broken) = {
            let s = home.lock();
            (s.disk.clone(), s.broken.is_some())
        };
        let known = disk.get(&model.model_path);
        let same = known.is_some_and(|e| e.stamp == tyr_core::disk::stamp(&model.model_path));
        let scan = match known {
            _ if broken || !same => Scan::Look(BTreeSet::new()),
            Some(e) if e.racy && !model.holds_as_read() => {
                home.lock().disk = Arc::new(disk.without(&model.model_path));
                Scan::Walk
            }
            _ => return,
        };
        let round = Round::new(&self.shared);
        self.rescan_one_by(&home, Source::Disk, "", &scan, &round, &|| {});
    }

    /// Take what the opened project's model says now of each project served beside it: whether
    /// it may be written; those it gained, and those it now looks for in another folder, are
    /// served from there. Tells every window when something is another, and returns whether it
    /// did. One the model no longer lists stays served, read-only, until the server ends: a
    /// window may show it. Called with the gate held, once the opened project is published.
    pub(super) fn follow_externals(&self, round: Option<&Round>) -> bool {
        let Ok((home, _)) = self.home().workspace() else {
            return false;
        };
        let served = self.projects();
        let mut news = false;
        for p in served.iter().filter(|p| !p.home) {
            news |= p.enter(listed(&home, &p.id));
        }
        let own;
        let round = match round {
            Some(r) => r,
            None => {
                own = Round::new(&self.shared);
                &own
            }
        };
        let place = |id: &str| served.iter().position(|p| p.id == id);
        let new: Vec<(Option<usize>, Project)> = (home.snapshot().externals.iter())
            .map(|e| (place(&e.id), e))
            .filter(|(at, e)| match at {
                None => true,
                Some(k) => !served[*k].home && folder(e) != served[*k].dir,
            })
            .map(|(at, e)| {
                let model = &home.project().model;
                let p = external(model, e, self.serving, &self.locations, round);
                {
                    let mut s = p.lock();
                    let s = &mut *s;
                    if let Some(k) = at {
                        // Later than any a window has seen of it.
                        s.revision = s.revision.max(served[k].revision() + 1);
                    }
                    if let Some(ws) = &mut s.ws {
                        // Not read again (its model is being written): the next walk finds
                        // every file new.
                        s.disk = Arc::new(read_as_walked(ws, round).unwrap_or_default());
                        s.vcs_disk = p.vcs_state(ws, true);
                    }
                }
                (at, p)
            })
            .collect();
        if !new.is_empty() {
            let mut projects = self.projects.write().unwrap_or_else(|e| e.into_inner());
            for (at, p) in new {
                match at {
                    Some(k) => projects[k] = Arc::new(p),
                    None => projects.push(Arc::new(p)),
                }
            }
            drop(projects);
            news = true;
            self.relist();
        }
        if news {
            self.tell_projects();
        }
        news
    }
}
