//! The service API of tyr: every operation a frontend can perform, as typed library
//! functions over a [`Workspace`].
//!
//! Arguments are plain structs (deserializable, with a JSON Schema); results are plain,
//! serializable data. The CLI renders results as text or JSON, the MCP server returns them as
//! tool results, the TUI calls the same functions, and a REST server would do the same. None
//! of those contain command logic. [`ops`] lists the operations generically, for frontends
//! that expose all of them (MCP, a REST server, `tyr schema`).

pub mod activity;
pub mod became;
pub mod chapter;
pub mod check;
pub mod chosen;
pub mod coverage;
pub mod create;
pub mod current;
pub mod delete;
pub mod delta;
pub mod diff;
pub mod document;
pub mod downstream;
pub mod edit_model;
pub mod edited;
pub mod events;
pub mod find;
pub mod from_text;
pub mod history;
pub mod how_far;
pub mod images;
pub mod info;
pub mod init;
pub mod kept;
pub mod known_gaps;
pub mod left;
pub mod link;
pub mod list;
pub mod merge;
pub mod moving;
pub mod obsolete;
pub mod ops;
pub mod pins;
pub mod place;
pub mod point;
pub mod projects;
pub mod reference;
pub mod report;
pub mod review;
pub mod scope;
pub mod set;
pub mod shared;
pub mod split;
pub mod stamp;
mod still;
mod used;
pub mod version;
pub mod wire;

pub use still::{At, Opened, holds};

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::disk::DiskState;
use crate::graph::{Cross, Graph, ItemRef, Member, World, item_key};
use crate::model::Model;
use crate::model::shared::Texts;
use crate::resolver::{self, Located, Locations};
use crate::scan::{Item, Keep, Project};
use crate::{Result, bail};

/// Version of the operations' argument and result formats. Raised when a change could
/// break a client.
pub const API_VERSION: u32 = 1;

/// Whether a workspace may change files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    ReadOnly,
    ReadWrite,
}

/// The scanned state of a project at one moment: items, their link graph and the problems
/// found while reading. Immutable and shareable between threads; a [`Workspace`] replaces it
/// as a whole on [`Workspace::refresh`].
pub struct Snapshot {
    /// Shared with the other workspaces of a server ([`shared`]) and with later snapshots
    /// it did not change for; so is each external's.
    pub project: Arc<Project>,
    pub graph: Arc<Graph>,
    /// How long building this snapshot took.
    pub timing: LoadTiming,
    /// The projects the model declares under `externals`, and those they declare in turn,
    /// each once.
    pub externals: Vec<External>,
    /// The links between these projects.
    pub cross: Cross,
    /// What is computed from this state once and shared by its readers; also by a later
    /// snapshot whose files read back the same (ADR 0030).
    pub(crate) memo: Arc<Memo>,
}

/// What a [`Snapshot`] computes from its state on first use and keeps: computed again it
/// would give the same, since a snapshot does not change (ADR 0005).
#[derive(Default)]
pub(crate) struct Memo {
    checked: std::sync::OnceLock<check::Checked>,
    queries: crate::query::Memo,
}

/// Another project this one may link into.
pub struct External {
    pub id: String,
    /// Declared by the opened project itself, not only by one of its externals.
    pub direct: bool,
    /// Where it was looked for; `None` when no source names it.
    pub location: Option<Located>,
    pub state: ExternalState,
    /// The version the opened project's model names of it, when it was loaded, and what the
    /// copy is against that. Of this workspace alone: a server's projects share the copy,
    /// and each may name another version of it.
    pub version: Option<version::named::Judged>,
}

pub enum ExternalState {
    Loaded(Loaded),
    /// Why it could not be loaded, for showing to the user.
    Unavailable(String),
}

/// A scanned external project. It is read-only here: its own project governs it.
#[derive(Clone)]
pub struct Loaded {
    pub project: Arc<Project>,
    pub graph: Arc<Graph>,
}

impl External {
    /// The same, sharing the project, for a snapshot that differs in something else.
    fn again(&self) -> External {
        External {
            id: self.id.clone(),
            direct: self.direct,
            location: self.location.clone(),
            state: match &self.state {
                ExternalState::Loaded(l) => ExternalState::Loaded(l.clone()),
                ExternalState::Unavailable(why) => ExternalState::Unavailable(why.clone()),
            },
            version: self.version.clone(),
        }
    }

    pub fn loaded(&self) -> Option<&Loaded> {
        match &self.state {
            ExternalState::Loaded(l) => Some(l),
            ExternalState::Unavailable(_) => None,
        }
    }
}

/// Time spent building a [`Snapshot`], by phase.
#[derive(Debug, Clone, Copy, Default)]
pub struct LoadTiming {
    /// Finding and validating the model file.
    pub model: Duration,
    /// Walking the project, reading files and parsing items.
    pub scan: Duration,
    /// Building the link graph and the lookup indexes.
    pub index: Duration,
    /// Computing derived values (ADR 0026), part of `scan`.
    pub derive: Duration,
}

impl LoadTiming {
    pub fn total(&self) -> Duration {
        self.model + self.scan + self.index
    }
}

impl Snapshot {
    pub fn load(start: &Path) -> Result<Snapshot> {
        Snapshot::load_with(start, &Locations::default())
    }

    /// Load the project containing `start` and its external projects, found through
    /// `locations` (see [`crate::resolver`]).
    pub fn load_with(start: &Path, locations: &Locations) -> Result<Snapshot> {
        Snapshot::load_keeping(
            At::From(start),
            locations,
            Keep::Nothing,
            Default::default(),
        )
    }

    /// [`Snapshot::load_with`], keeping what `keep` says of the project's parses, and
    /// what [`Keep::for_externals`] says of its externals', for a rescan to reuse
    /// ([`Project::parses`]), and sharing the projects as `with` says.
    fn load_keeping(
        at: At,
        locations: &Locations,
        keep: Keep,
        with: shared::Sharing,
    ) -> Result<Snapshot> {
        let t0 = Instant::now();
        let texts = Texts::default();
        let model = with.opened(at, locations, &texts)?;
        let t1 = Instant::now();
        let ((project, graph), index) = with.load(model, keep);
        let timing = LoadTiming {
            model: t1 - t0,
            scan: t1.elapsed() - index,
            index,
            derive: project.derive_time,
        };
        let keep = keep.for_externals();
        let mut externals = load_externals(&project.model, locations, &texts, keep, with)?;
        version::named::judge(&project.model, &mut externals, with.round);
        let mut snap = Snapshot {
            project,
            graph,
            timing,
            externals,
            cross: Cross::default(),
            memo: Default::default(),
        };
        if !snap.externals.is_empty() {
            let cross = {
                let w = snap.world();
                Cross::new(&w.ids, &w.members)
            };
            snap.cross = cross;
        }
        Ok(snap)
    }

    /// The opened project and its externals together, for following links across them.
    pub fn world(&self) -> World<'_> {
        let mut ids = vec![self.project.model.id.as_deref()];
        let mut members = vec![Some(Member {
            project: &self.project,
            graph: &self.graph,
        })];
        let mut problems = vec![None];
        let mut versions = vec![None];
        for e in &self.externals {
            versions.push(e.version.as_ref().map(|j| &j.named));
            problems.push(match &e.state {
                ExternalState::Unavailable(why) => Some(why.as_str()),
                ExternalState::Loaded(_) => None,
            });
            ids.push(Some(e.id.as_str()));
            members.push(e.loaded().map(|l| Member {
                project: &l.project,
                graph: &l.graph,
            }));
        }
        World {
            ids,
            members,
            problems,
            versions,
            cross: &self.cross,
            queries: Some(&self.memo.queries),
        }
    }

    /// The projects as [`Snapshot::world`] counts them: the opened one, then the externals in
    /// order, `None` for one not loaded.
    pub(crate) fn projects(&self) -> impl Iterator<Item = Option<&Arc<Project>>> {
        std::iter::once(Some(&self.project))
            .chain((self.externals.iter()).map(|e| Some(&e.loaded()?.project)))
    }

    /// Whether `other` counts the same projects by the same numbers.
    pub fn same_projects(&self, other: &Snapshot) -> bool {
        let file = |p: Option<&Arc<Project>>| p.map(|p| p.model.model_path.clone());
        self.projects().map(file).eq(other.projects().map(file))
    }

    /// Whether `other` lacks the same projects for the same reasons.
    pub fn lacks_the_same(&self, other: &Snapshot) -> bool {
        fn lacking(s: &Snapshot) -> impl Iterator<Item = (&str, &str)> {
            s.externals.iter().filter_map(|e| match &e.state {
                ExternalState::Unavailable(why) => Some((e.id.as_str(), why.as_str())),
                ExternalState::Loaded(_) => None,
            })
        }
        lacking(self).eq(lacking(other))
    }

    /// Whether the copies of other projects are against the versions named of them as in
    /// `other`.
    pub fn same_versions(&self, other: &Snapshot) -> bool {
        fn named(
            s: &Snapshot,
        ) -> impl Iterator<Item = (&str, Option<&version::named::NamedVersion>)> {
            (s.externals.iter()).map(|e| (e.id.as_str(), e.version.as_ref().map(|j| &j.named)))
        }
        named(self).eq(named(other))
    }

    /// Whether the opened project, itself the same, has the numbers it has in `other`: its
    /// check, coverage and reviews may differ by the projects its model lists
    /// ([`crate::users::Listed`]), each the very same copy here or missing for the same reason.
    /// Not known where it asks a query (in a text or an exception): that may also look into a
    /// project that a listed one links into.
    pub fn counts_as(&self, other: &Snapshot) -> bool {
        let p = &self.project;
        let asks = !p.queries.is_empty()
            || (p.model.links.iter())
                .any(|l| !l.incoming_except.is_empty() || !l.outgoing_except.is_empty());
        if asks {
            return false;
        }
        fn listed(s: &Snapshot) -> impl Iterator<Item = &External> {
            s.externals.iter().filter(|e| e.direct)
        }
        let same = |(a, b): (&External, &External)| {
            a.id == b.id
                && match (&a.state, &b.state) {
                    (ExternalState::Loaded(a), ExternalState::Loaded(b)) => {
                        Arc::ptr_eq(&a.project, &b.project)
                    }
                    (ExternalState::Unavailable(a), ExternalState::Unavailable(b)) => a == b,
                    _ => false,
                }
        };
        listed(self).count() == listed(other).count() && listed(self).zip(listed(other)).all(same)
    }

    /// The check of this state, computed on first use and kept ([`check::Checked`]).
    pub(crate) fn checked(&self) -> &check::Checked {
        self.memo.checked.get_or_init(|| check::Checked::new(self))
    }

    /// The external project with this id, when the model (or one of its externals)
    /// declares it.
    pub fn external(&self, id: &str) -> Option<&External> {
        self.externals.iter().find(|e| e.id == id)
    }
}

/// Why an external that no source names is unavailable.
pub const NOT_FOUND: &str = "not found";

/// Why no external is loaded with `--no-externals`.
pub(crate) const NOT_LOADED: &str = "not loaded (--no-externals)";

/// The projects `model` declares, and theirs in turn, each loaded once. A project that
/// cannot be found or read is listed as unavailable; only an unreadable location file is
/// an error. Their parses are kept as `keep` says; `texts` holds the model files this load
/// read for their definitions. They are shared as `with` says.
fn load_externals(
    model: &Model,
    locations: &Locations,
    texts: &Texts,
    keep: Keep,
    with: shared::Sharing,
) -> Result<Vec<External>> {
    let mut out: Vec<External> = Vec::new();
    let mut queue: std::collections::VecDeque<(PathBuf, crate::model::ExternalDecl, bool)> = model
        .externals
        .iter()
        .map(|d| (model.root.clone(), d.clone(), true))
        .collect();
    while let Some((declaring_root, decl, direct)) = queue.pop_front() {
        // The opened project itself, reached again through a cycle, is not an external.
        if model.id.as_deref() == Some(decl.id.as_str()) {
            continue;
        }
        if let Some(seen) = out.iter_mut().find(|e| e.id == decl.id) {
            seen.direct |= direct;
            continue;
        }
        if locations.skip {
            out.push(External {
                id: decl.id,
                direct,
                location: None,
                state: ExternalState::Unavailable(NOT_LOADED.into()),
                version: None,
            });
            continue;
        }
        let location = resolver::locate(&model.root, &declaring_root, &decl, locations)?;
        let state = match &location {
            None => ExternalState::Unavailable(NOT_FOUND.into()),
            Some(l) => match with.external(&l.path, &decl.id, texts) {
                Err(why) => ExternalState::Unavailable(why),
                Ok(m) => {
                    for d in &m.externals {
                        queue.push_back((m.root.clone(), d.clone(), false));
                    }
                    let ((project, graph), _) = with.load(m, keep);
                    ExternalState::Loaded(Loaded { project, graph })
                }
            },
        };
        out.push(External {
            id: decl.id,
            direct,
            location,
            state,
            version: None,
        });
    }
    Ok(out)
}

/// An open project: the current [`Snapshot`], the access granted, and the directory that
/// relative paths in arguments are resolved against.
#[derive(Clone)]
pub struct Workspace {
    cwd: PathBuf,
    /// The directory the program was started in, when `cwd` is another (`-C DIR`): a
    /// relative path not found under `cwd` is looked up there.
    shell: Option<PathBuf>,
    /// The directory the project was opened from, when a `tyr-index.yaml` there (or
    /// above) named the project: `cwd` is the project root then, and a relative path not
    /// found there is looked up here next, as with `-C` (ADR 0029).
    opened: Option<PathBuf>,
    access: Access,
    locations: Locations,
    snapshot: Arc<Snapshot>,
    /// The version control of the project that opened this one as its external
    /// (`--project`), used when this project's model sets none ([`Workspace::vcs`]).
    home_vcs: Option<crate::vcs::VcsKind>,
    /// The directory of the project that opened this one as its external (`--project`):
    /// a write here reports what it changed in that project's links
    /// ([`Workspace::home_findings`]).
    home_dir: Option<PathBuf>,
    /// The id the project that opened this one gives it, with `home_dir`: its pins name
    /// this project's items by it ([`Workspace::home_id`]).
    home_id: Option<String>,
    /// The workspace of the project that opened this one, when the front end keeps it
    /// open (a server, the terminal UI): the pins are kept in its list
    /// ([`Workspace::with_home_workspace`]).
    home_ws: Option<Arc<Workspace>>,
    /// Why the workspace is read-only, when the project that opened it as its external
    /// marks it `readonly: true` ([`Home::read_only`]): the refusal of a write.
    read_only_why: Option<String>,
    /// What it was opened with, whatever the project that opened it says.
    granted: Access,
    /// The files of the version this workspace is of ([`version::AtVersion`]): paths in
    /// arguments are of it, not of the directory.
    held: Option<Arc<std::collections::HashSet<String>>>,
    /// What each scan keeps of the files' parses, for a rescan and the edits to reuse
    /// ([`Workspace::watched`], [`Workspace::open_for_write`]).
    keep: Keep,
    /// What it remembers of the versions links were reviewed against, for a front end that
    /// keeps running ([`Workspace::watched`]); shared by its clones.
    judged: Option<Arc<review::kept::Kept>>,
    /// The copies its server's workspaces share ([`Workspace::open_shared`]).
    shared: Option<Arc<shared::Shared>>,
    /// The process ends after the work of this workspace: a snapshot it replaces is left
    /// to the system to take back at the end ([`Workspace::leaking`]).
    leak: bool,
    /// The point in the files tyr wrote on a thread up to which the snapshot shows them
    /// ([`Workspace::refresh_written`]).
    wrote: crate::edit::Mark,
    /// The project was not in its folder when last looked for ([`Workspace::load_again`]):
    /// it is not waited for once more. Shared by its clones.
    missed: Arc<std::sync::atomic::AtomicBool>,
    /// Its writes come from a form ([`Workspace::from_a_form`]).
    form: bool,
}

/// The project that opened another as its external (`--project`): its directory and its
/// version control.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Home {
    pub dir: PathBuf,
    pub vcs: Option<crate::vcs::VcsKind>,
    /// The id it gives the project it opened.
    pub id: String,
    /// Set when its model marks the project it opened `readonly: true`: the words of the
    /// command that makes the change in that project's own directory, after `tyr -C DIR`
    /// (`set SW-1 --title T`, `tui`). The project is then opened read-only, and a write
    /// is refused naming that command ([`projects::read_only_here`]).
    pub read_only: Option<String>,
}

/// How a workspace was opened ([`Workspace::as_opened`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AsOpened {
    cwd: PathBuf,
    shell: Option<PathBuf>,
    opened: Option<PathBuf>,
    home_vcs: Option<crate::vcs::VcsKind>,
    home_dir: Option<PathBuf>,
    home_id: Option<String>,
}

impl AsOpened {
    /// How a command run in `shell` opens the project of `model` from `start`, as `home`'s
    /// external if there is one: for a server, which need not open it once more to know.
    pub fn of(model: &Model, start: &Path, shell: &Path, home: Option<&Home>) -> AsOpened {
        let (cwd, opened) = match model.index {
            Some(_) => (model.root.clone(), Some(start.to_path_buf())),
            None => (start.to_path_buf(), None),
        };
        AsOpened {
            shell: (shell != cwd).then(|| shell.to_path_buf()),
            cwd,
            opened,
            home_vcs: home.and_then(|h| h.vcs),
            home_dir: home.map(|h| h.dir.clone()),
            home_id: home.map(|h| h.id.clone()),
        }
    }
}

impl Workspace {
    /// Find the project containing `start` (walking up to its model file, or to a
    /// `tyr-index.yaml` naming one) and scan it. Relative paths in arguments are resolved
    /// against `start`; for a project an index named, against its root, then `start`.
    pub fn open(start: &Path, access: Access) -> Result<Workspace> {
        Workspace::open_with(start, access, Locations::default())
    }

    /// Like [`Workspace::open`], finding external projects through `locations`.
    pub fn open_with(start: &Path, access: Access, locations: Locations) -> Result<Workspace> {
        Workspace::open_keeping(At::From(start), access, locations, Keep::Nothing, None)
    }

    /// The project in the directory `root` itself, never one above it: for a project whose
    /// place is known, such as an external or the one that opened this one.
    pub fn open_in(root: &Path, access: Access, locations: Locations) -> Result<Workspace> {
        Workspace::open_at(At::In(root), access, locations)
    }

    /// [`Workspace::open_with`], of the project at `at`.
    pub fn open_at(at: At, access: Access, locations: Locations) -> Result<Workspace> {
        Workspace::open_keeping(at, access, locations, Keep::Nothing, None)
    }

    /// [`Workspace::open_with`] for a front end that opens the project to write it once
    /// and then lets it go (the command line, MCP over standard input), inside the write
    /// lock: each scan keeps every tagged file's parse whole with its text
    /// ([`Keep::Whole`]), so that, while it offers them ([`Workspace::offer_parses`]), the
    /// write's edit takes the parse of the file it edits and the read after the write
    /// does not parse the files it left as they were. Their texts and raw tags are held
    /// in memory meanwhile.
    pub fn open_for_write(at: At, access: Access, locations: Locations) -> Result<Workspace> {
        Workspace::open_keeping(at, access, locations, Keep::Whole, None)
    }

    /// [`Workspace::open_with`] for a server, which keeps a workspace per project it
    /// serves: [`Workspace::watched`] from the first scan on, holding one copy of each
    /// project together with the other workspaces of `round`'s server, and reading only
    /// what the round has not read ([`shared`]).
    pub fn open_shared(
        at: At,
        access: Access,
        locations: Locations,
        round: &shared::Round,
    ) -> Result<Workspace> {
        Workspace::open_keeping(at, access, locations, Keep::Stamped, Some(round))
    }

    fn open_keeping(
        at: At,
        access: Access,
        locations: Locations,
        keep: Keep,
        round: Option<&shared::Round>,
    ) -> Result<Workspace> {
        let wrote = crate::edit::mark();
        let with = shared::Sharing {
            shared: round.map(|r| &*r.shared),
            round,
            ..Default::default()
        };
        let snapshot = Snapshot::load_keeping(at, &locations, keep, with)?;
        let model = &snapshot.project.model;
        let (cwd, opened) = match (at, &model.index) {
            (At::From(start), Some(_)) => (model.root.clone(), Some(start.to_path_buf())),
            (At::From(start) | At::In(start), _) => (start.to_path_buf(), None),
            (At::Again { .. }, _) => (model.root.clone(), None),
        };
        Ok(Workspace {
            cwd,
            shell: None,
            opened,
            access,
            snapshot: Arc::new(snapshot),
            locations,
            home_vcs: None,
            home_dir: None,
            home_id: None,
            home_ws: None,
            read_only_why: None,
            granted: access,
            held: None,
            keep,
            judged: matches!(keep, Keep::Stamped).then(Arc::default),
            shared: round.map(|r| r.shared.clone()),
            leak: false,
            wrote,
            missed: Arc::default(),
            form: false,
        })
    }

    /// For a front end that keeps running and watches the disk (ADR 0030): from the next
    /// scan on, each scan keeps every tagged file's parse with the time and length it was
    /// read at, and [`Workspace::refresh_files`] reads again only the files whose parse
    /// cannot stand for them. Costs a full scan about a tenth more, and memory. A file a
    /// write wrote keeps the edit's parse whole with its text ([`Keep::Stamped`]). What the
    /// history says of the versions links were reviewed against is remembered too.
    pub fn watched(mut self) -> Workspace {
        self.keep = Keep::Stamped;
        self.judged.get_or_insert_default();
        self
    }

    /// For a process that ends when this workspace's work is done (the command line): a
    /// snapshot it replaces is not freed but left to the system, which takes the memory
    /// back at once when the process ends, where freeing it piece by piece takes tens of
    /// milliseconds for a project of many thousand items.
    pub fn leaking(mut self) -> Workspace {
        self.leak = true;
        self
    }

    /// Offer the parses this workspace's scans keep to the edits run on this thread
    /// while the returned guard lives (an operation's run): an edit of a file holding the
    /// text a parse was kept whole with takes that parse instead of parsing the file
    /// ([`Workspace::open_for_write`], [`Workspace::watched`]). A scan of this workspace
    /// meanwhile offers its parses instead.
    pub fn offer_parses(&self) -> crate::edit::Offered {
        crate::edit::offer(self.kept_parses())
    }

    /// The parses this workspace's projects keep, by model file.
    fn kept_parses(&self) -> Vec<(PathBuf, Arc<crate::scan::Parses>)> {
        let w = self.snapshot.world();
        (w.members.iter().flatten())
            .filter(|m| !m.project.parses.is_empty())
            .map(|m| (m.project.model.model_path.clone(), m.project.parses.clone()))
            .collect()
    }

    /// Put `snap` in the place of the snapshot, and offer its parses where this
    /// workspace's were offered.
    fn replace_snapshot(&mut self, snap: Snapshot) {
        let old = std::mem::replace(&mut self.snapshot, Arc::new(snap));
        if self.leak {
            std::mem::forget(old);
        } else {
            drop(old);
        }
        crate::edit::offer_again(self.kept_parses());
    }

    /// Opened as an external of the project `home` (`--project`): its history is read
    /// through that project's version control when its own model sets none, as that
    /// project reads it, its writes report what they changed in that project's links, and
    /// its pins are that project's list (ADR 0032).
    pub fn with_home(mut self, home: Option<Home>) -> Workspace {
        let why = (home.as_ref()).and_then(|h| {
            let command = h.read_only.as_deref()?;
            let root = &self.project().model.root;
            Some(projects::read_only_here(&h.id, root, command))
        });
        self.refuse_writes(why);
        self.home_vcs = home.as_ref().and_then(|h| h.vcs);
        self.home_id = home.as_ref().map(|h| h.id.clone());
        self.home_dir = home.map(|h| h.dir);
        self
    }

    /// Read-only for the reason `why`; without one, what it was opened with again, never more.
    pub fn refuse_writes(&mut self, why: Option<String>) {
        self.access = match why {
            Some(_) => Access::ReadOnly,
            None => self.granted,
        };
        self.read_only_why = why;
    }

    /// The project that opened this one as its external, to be asked again while a front end
    /// runs; `None` for one opened by itself.
    pub fn opener(&self) -> Option<projects::Opener> {
        let home = Home {
            dir: self.home_dir.clone()?,
            vcs: self.home_vcs,
            id: self.home_id.clone()?,
            read_only: None,
        };
        let root = &self.project().model.root;
        Some(projects::Opener::new(&home, root, self.locations.clone()).opened_here())
    }

    /// [`Workspace::with_home`]'s project as the front end keeps it open, so that the
    /// pins need not open it again: its workspace, sharing the snapshot.
    pub fn with_home_workspace(mut self, home: Option<Arc<Workspace>>) -> Workspace {
        self.home_ws = home;
        self
    }

    /// The directory of the project that opened this one as its external, if one did.
    pub fn home_dir(&self) -> Option<&Path> {
        self.home_dir.as_deref()
    }

    /// The id the project that opened this one gives it, if one did.
    pub fn home_id(&self) -> Option<&str> {
        self.home_id.as_deref()
    }

    /// The workspace of the project that opened this one, when the front end gave it
    /// ([`Workspace::with_home_workspace`]).
    pub fn home_workspace(&self) -> Option<&Arc<Workspace>> {
        self.home_ws.as_ref()
    }

    /// The project's version control: its model's, else that of the project that opened it
    /// as an external, when its repository holds this project ([`crate::vcs::open_in`]).
    /// Fails as [`crate::vcs::open`] does without either.
    pub fn vcs(&self) -> Result<Box<dyn crate::vcs::Vcs>> {
        let model = &self.project().model;
        if model.vcs.is_none()
            && self.home_vcs.is_some()
            && let Some(v) = crate::vcs::open_in(self.home_vcs, model)?
        {
            return Ok(v);
        }
        crate::vcs::open(model, &model.root)
    }

    /// What the frontend told about where projects are.
    pub fn locations(&self) -> &Locations {
        &self.locations
    }

    /// Resolve relative paths in arguments against the project root instead, as frontends
    /// without a working directory (MCP, REST) do.
    pub fn at_root(mut self) -> Workspace {
        self.cwd = self.project().model.root.clone();
        self.shell = None;
        self.opened = None;
        self
    }

    /// Whether the calls from here on come from a form, in which time passes between what the
    /// user reads and the write: a new link of theirs counts as reviewed only against the text
    /// that the call says was read ([`Workspace::read_of`]). The terminal UI and a browser's
    /// session are forms; a command, an assistant and a program with the API's token are not.
    pub fn from_a_form(&mut self, form: bool) {
        self.form = form;
    }

    /// What was read of an item whose `hash` a call gives, or gives not.
    pub(crate) fn read_of<'a>(&self, hash: Option<&'a str>) -> crate::review::Read<'a> {
        use crate::review::Read;
        match hash.filter(|h| !h.is_empty()) {
            Some(h) => Read::Hash(h),
            None if self.form => Read::NotSaid,
            None => Read::AsItIs,
        }
    }

    /// Look up a relative path not found under [`Workspace::cwd`] in `dir` too: the
    /// directory the program was started in, when it was told to run elsewhere.
    pub fn with_shell_dir(mut self, dir: PathBuf) -> Workspace {
        self.shell = (dir != self.cwd).then_some(dir);
        self
    }

    /// How this workspace was opened, for another one of the same project: a server's own is
    /// opened at the project's root, whatever directory the user started it in.
    pub fn as_opened(&self) -> AsOpened {
        AsOpened {
            cwd: self.cwd.clone(),
            shell: self.shell.clone(),
            opened: self.opened.clone(),
            home_vcs: self.home_vcs,
            home_dir: self.home_dir.clone(),
            home_id: self.home_id.clone(),
        }
    }

    /// This workspace as if it had been opened as `o`: relative paths in arguments are looked
    /// up there, and the project that opened it as its external is the same.
    pub fn opened_as(mut self, o: &AsOpened) -> Workspace {
        self.cwd.clone_from(&o.cwd);
        self.shell.clone_from(&o.shell);
        self.opened.clone_from(&o.opened);
        self.home_vcs = o.home_vcs;
        self.home_dir.clone_from(&o.home_dir);
        self.home_id.clone_from(&o.home_id);
        self
    }

    /// The directories relative paths in arguments are looked up in, in order.
    pub fn bases(&self) -> Vec<&Path> {
        let mut out: Vec<&Path> = vec![self.cwd.as_path()];
        for b in [self.opened.as_deref(), self.shell.as_deref()]
            .into_iter()
            .flatten()
        {
            if !out.contains(&b) {
                out.push(b);
            }
        }
        out
    }

    /// Where the path argument `raw` is: under the first base where it exists; for a new
    /// file, under the first base where its folder exists inside the project; else under
    /// [`Workspace::cwd`]. An absolute path is taken as it is.
    pub fn locate(&self, raw: impl AsRef<Path>) -> PathBuf {
        let raw = raw.as_ref();
        let candidates: Vec<PathBuf> = self.bases().into_iter().map(|b| b.join(raw)).collect();
        if let Some(p) = candidates.iter().find(|p| crate::store::exists(p)) {
            return p.clone();
        }
        let root = crate::edit::normalize(&self.project().model.root);
        candidates
            .into_iter()
            .find(|p| {
                let p = crate::edit::normalize(p);
                p.starts_with(&root) && p.parent().is_some_and(crate::store::is_dir)
            })
            .unwrap_or_else(|| self.cwd.join(raw))
    }

    /// What `check --strict` reports about the items with these ids, one line each as the
    /// plain `check` prints it without the place (`error[code]: message`, what only
    /// `--strict` reports said to be so): the diagnostics inside
    /// each item, `missing-incoming-link` left out unless `incoming_rules`; with `incoming`,
    /// one line naming the links of other items to them that are suspect; and a line
    /// counting the references, one the lists and one the tables anywhere that are out of
    /// date ([`stale_lines`]). A write
    /// answers with the lines that are new since before it ([`new_findings`]), so that the
    /// check after it is not a call of its own.
    pub(crate) fn findings(
        &self,
        ids: &[&str],
        incoming: bool,
        incoming_rules: bool,
    ) -> Result<Vec<String>> {
        let (each, stale) = self.findings_each(ids, incoming, incoming_rules)?;
        let mut out: Vec<String> = Vec::new();
        for line in each.into_iter().flatten().chain(stale) {
            if !out.contains(&line) {
                out.push(line);
            }
        }
        Ok(out)
    }

    /// The items and documents around item `i` of this project, whose check a write to it
    /// can change: the items it links to and that link to it (of this project), and the
    /// items and documents whose references name it; `i` itself left out. As ids and
    /// document paths for [`Workspace::findings_around`].
    pub(crate) fn neighbours(&self, i: usize) -> (Vec<String>, Vec<String>) {
        let snap = self.snapshot();
        let w = snap.world();
        let me = ItemRef::local(i);
        let mut ids: Vec<String> = Vec::new();
        let mut files: Vec<String> = Vec::new();
        let mut add = |id: &str| {
            if !id.is_empty() && !ids.iter().any(|x| x == id) {
                ids.push(id.to_string());
            }
        };
        for e in w.edges(me) {
            if e.other.is_local() && e.other != me {
                add(&self.item(e.other.item).id);
            }
        }
        for r in crate::refs::referrers(&w, me) {
            match r.item {
                Some(j) if j != i => add(&self.item(j).id),
                Some(_) => {}
                None => {
                    if !files.contains(&r.file) {
                        files.push(r.file.clone());
                    }
                }
            }
        }
        (ids, files)
    }

    /// [`Workspace::findings`] about the items `ids` (`missing-incoming-link` included),
    /// with what the check reports in the documents `files`: what a write that changed
    /// their neighbour answers ([`Workspace::neighbours`]).
    pub(crate) fn findings_around(&self, ids: &[String], files: &[String]) -> Result<Vec<String>> {
        if ids.is_empty() && files.is_empty() {
            return Ok(Vec::new());
        }
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        let mut out = self.findings(&ids, false, true)?;
        for f in files {
            // Text out of date is counted already.
            for line in set::doc_findings(self, f)? {
                if !line.starts_with("warning[stale-") && !out.contains(&line) {
                    out.push(line);
                }
            }
        }
        Ok(out)
    }

    /// Opened as an external (`--project`): what the links of the project that opened it
    /// say about the items `targets` (each an id and how to name it), read from the files
    /// as they are now. Nothing for a project opened by itself, or when the opening
    /// project cannot be read. See [`home_findings_in`].
    pub fn home_findings(&self, targets: &[(String, String)]) -> Vec<String> {
        let (Some(dir), Some(pid)) = (&self.home_dir, self.project().model.id.as_deref()) else {
            return Vec::new();
        };
        if targets.is_empty() {
            return Vec::new();
        }
        match Workspace::open_in(dir, Access::ReadOnly, self.locations.clone()) {
            Ok(home) => home_findings_in(&home, pid, targets),
            Err(_) => Vec::new(),
        }
    }

    /// The ids of `ids` with their names, for [`Workspace::home_findings`]: those this
    /// project has.
    pub(crate) fn named(&self, ids: &[&str]) -> Vec<(String, String)> {
        let p = self.project();
        (ids.iter())
            .filter_map(|id| p.items.iter().find(|it| it.id == *id))
            .map(|it| (it.id.clone(), crate::graph::key_or_short(p, it)))
            .collect()
    }

    /// [`Workspace::findings`] for each id apart, from one check, and the lines about text
    /// out of date anywhere.
    pub(crate) fn findings_each(
        &self,
        ids: &[&str],
        incoming: bool,
        incoming_rules: bool,
    ) -> Result<(Vec<Vec<String>>, Vec<String>)> {
        use crate::diagnostic::Code;
        let _span = crate::lock::span("findings");
        let scope = scope::Scope::resolve(self, &[])?;
        let diags = check::diagnostics(self, &scope, true, false);
        let mut each = Vec::new();
        for id in ids {
            let mut out = Vec::new();
            let Some(i) = self.project().items.iter().position(|it| it.id == *id) else {
                each.push(out);
                continue;
            };
            let it = self.item(i);
            for d in &diags {
                let inside = d.file == it.file && it.line <= d.line && d.line <= it.end_line;
                if inside && (incoming_rules || d.code != Code::MissingIncomingLink) {
                    let line = crate::diagnostic::line_after_write(d);
                    if !out.contains(&line) {
                        out.push(line);
                    }
                }
            }
            if incoming {
                let snap = self.snapshot();
                let w = snap.world();
                let me = ItemRef::local(i);
                // Each source with the `tyr` words that run a command in its project (none
                // for this one, `--project ID ` for an external, where its links are
                // reviewed: a review here refuses them), its name there, and its name here
                // (`ID:KEY` for an external's).
                let mut from: Vec<(String, String, String)> = w
                    .edges(me)
                    .iter()
                    .filter(|e| {
                        !e.outgoing && crate::review::edge_word(&w, me, e) == Some("suspect")
                    })
                    .filter_map(|e| {
                        let m = w.member(e.other.project)?;
                        let name = crate::graph::key_or_short(m.project, w.item(e.other));
                        Some(match (e.other.project, w.ids[e.other.project]) {
                            (0, _) | (_, None) => (String::new(), name.clone(), name),
                            (_, Some(id)) => {
                                (self.tyr_in(id), name.clone(), format!("{id}:{name}"))
                            }
                        })
                    })
                    .collect();
                from.sort_by(|a, b| a.2.cmp(&b.2).then_with(|| a.0.cmp(&b.0)));
                from.dedup();
                let me = crate::graph::key_or_short(self.project(), it);
                match from.as_slice() {
                    [] => {}
                    [(there, one, shown)] => {
                        // Seen from the external, this item is one of its externals': named
                        // with this project's id, as a key there may name its own item.
                        let to = match self.project().model.id.as_deref() {
                            Some(id) if !there.is_empty() => format!("{id}:{me}"),
                            _ => me.clone(),
                        };
                        out.push(format!(
                            "warning[suspect-link]: the link from {shown} to {me} is suspect now \
                             (`tyr {there}review {one} --to {to}` once it is checked)"
                        ))
                    }
                    many => {
                        // This project's first: an empty `there` sorts first.
                        let mut theres: Vec<&str> =
                            many.iter().map(|(t, _, _)| t.as_str()).collect();
                        theres.sort();
                        theres.dedup();
                        let lists: Vec<String> = (theres.iter())
                            .map(|there| format!("`tyr {there}review --list`"))
                            .collect();
                        let names: Vec<&str> = many.iter().map(|(_, _, n)| n.as_str()).collect();
                        out.push(format!(
                            "warning[suspect-link]: {} links to {me} are suspect now, from {} \
                             ({})",
                            many.len(),
                            names.join(", "),
                            lists.join(", ")
                        ))
                    }
                }
                // Opened as another project's external: its links to the item too.
                for line in self.home_findings(&[(it.id.clone(), me.clone())]) {
                    if !out.contains(&line) {
                        out.push(line);
                    }
                }
            }
            each.push(out);
        }
        Ok((each, stale_lines(&diags)))
    }

    /// This workspace with the files written through it read again
    /// ([`Workspace::refresh_written`]), after a write through a shared workspace; `None`
    /// when the files cannot be read again.
    pub(crate) fn after_write(&self) -> Option<Workspace> {
        let mut ws = self.clone();
        // This workspace reads the same writes after it: the parses handed over stay.
        ws.read_written(true).ok()?;
        Some(ws)
    }

    /// Run `f` with what it writes kept in memory, then write every file it changed, each
    /// once: all of them or, on any error, none. For a write of several files whose later
    /// parts read what the earlier ones wrote.
    pub(crate) fn all_or_nothing<T>(
        &mut self,
        f: impl FnOnce(&mut Workspace) -> Result<T>,
    ) -> Result<T> {
        self.once_each(f, false).map(|(done, _)| done)
    }

    /// [`Workspace::all_or_nothing`], the files written in the order `f` first wrote them, so
    /// that a text is in the file it goes to before it leaves the other; with what takes the
    /// change back ([`crate::edit::together_back`]).
    pub(crate) fn all_or_nothing_back<T>(
        &mut self,
        f: impl FnOnce(&mut Workspace) -> Result<T>,
    ) -> Result<(T, Option<crate::edit::Back>)> {
        self.once_each(f, true)
    }

    fn once_each<T>(
        &mut self,
        f: impl FnOnce(&mut Workspace) -> Result<T>,
        in_order: bool,
    ) -> Result<(T, Option<crate::edit::Back>)> {
        use crate::edit;
        let (snapshot, wrote) = (self.snapshot.clone(), self.wrote);
        let ((done, order), mut files) = edit::in_memory(|| edit::recording_writes(|| f(self)));
        // It follows the disk, again.
        let made = std::mem::replace(&mut self.snapshot, snapshot);
        self.wrote = wrote;
        edit::offer_again(self.kept_parses());
        let done = done?;
        if in_order {
            let mut first = HashMap::new();
            for (at, path) in order.into_iter().enumerate() {
                first.entry(path).or_insert(at);
            }
            files.sort_by_key(|(path, ..)| first.get(path).copied());
        }
        let (_, back) = self.together_back(|ws| {
            edit::write_changes(&ws.project().model, &files)?;
            edit::written();
            (ws.refresh_written()).map_err(|e| edit::nothing_changed("", e))?;
            // In memory a new file is read without a walk, which may leave it out.
            let model = &ws.project().model;
            let read = |p: &Project, rel: &String| p.known_files.binary_search(rel).is_ok();
            match (files.iter().map(|(path, ..)| model.rel_path(path)))
                .find(|rel| read(&made.project, rel) && !read(ws.project(), rel))
            {
                None => Ok(()),
                Some(rel) => bail!(
                    InvalidInput,
                    "tyr would not read {rel}: an ignore file (`.gitignore`, `.tyrignore`), a \
                     hidden folder or one with its own model leaves it out"
                ),
            }
        })?;
        Ok((done, back))
    }

    /// Run `f`, whose writes are all made or, on any error, none ([`crate::edit::together`]);
    /// what the workspace shows then follows the files put back.
    pub(crate) fn together<T>(&mut self, f: impl FnOnce(&mut Workspace) -> Result<T>) -> Result<T> {
        self.together_back(f).map(|(done, _)| done)
    }

    /// [`Workspace::together`], with what takes the change back ([`crate::edit::together_back`]).
    pub(crate) fn together_back<T>(
        &mut self,
        f: impl FnOnce(&mut Workspace) -> Result<T>,
    ) -> Result<(T, Option<crate::edit::Back>)> {
        let from = crate::edit::mark();
        let done = crate::edit::together_back(|| f(self));
        if done.is_err() && crate::edit::written_since(from).is_none_or(|w| !w.is_empty()) {
            let _ = self.refresh_written();
        }
        done
    }

    /// What [`Workspace::all_or_nothing`] of `f` gives, or refuses, with nothing written.
    pub(crate) fn tried<T>(&self, f: impl FnOnce(&mut Workspace) -> Result<T>) -> Result<T> {
        let mut ws = self.clone();
        let (done, _) = crate::edit::in_memory(|| f(&mut ws));
        crate::edit::offer_again(self.kept_parses());
        done
    }

    /// The summary of this project's item `id`.
    pub(crate) fn summary_of(&self, id: &str) -> Option<ItemSummary> {
        let i = self.project().items.iter().position(|it| it.id == id)?;
        Some(self.summary(i))
    }

    /// Scan the project again.
    pub fn refresh(&mut self) -> Result<()> {
        self.refresh_with(None, false)
    }

    /// [`Workspace::refresh`] in a round, after `now` was found on disk: what the round read
    /// already is not read again where it stands for what a read would find.
    pub fn refresh_in(&mut self, round: &shared::Round, now: &DiskState) -> Result<()> {
        self.refresh_with(Some((round, now)), false)
    }

    /// Whether its projects were read from the files as `found` since: the files with tags at
    /// the times they had when read, as many files, and each model at the time it had then.
    /// Only for one that keeps its parses ([`Workspace::watched`]).
    pub fn read_from(&self, found: &DiskState) -> bool {
        let w = self.snapshot.world();
        let mut files = vec![0; w.members.len()];
        for e in found.entries() {
            use crate::disk::Kind;
            if matches!(e.kind, Kind::Known | Kind::Other) {
                files[e.member] += 1;
            }
        }
        (w.members.iter().zip(files)).all(|(m, n)| {
            m.as_ref().is_none_or(|m| {
                let p = m.project;
                let model = found.get(&p.model.model_path);
                p.files_scanned == n
                    && model.is_some_and(|e| !e.racy && e.stamp == p.model.read_at)
                    && match found.get(&crate::known_gaps::path(&p.model)) {
                        Some(e) => !e.racy && e.stamp == p.model.known_gaps.read_at,
                        None => p.model.known_gaps.read_at.is_none(),
                    }
                    && (p.parses.iter()).all(|(rel, parsed)| {
                        let path = rel.split('/').fold(p.model.root.clone(), |f, c| f.join(c));
                        (found.get(&path)).is_some_and(|e| parsed.read_at(&e.stamp))
                    })
            })
        })
    }

    /// The copies this workspace shares, but not while an operation writes in memory: what
    /// it reads then is not what the files hold.
    fn shared(&self) -> Option<Arc<shared::Shared>> {
        (self.shared.clone()).filter(|_| !crate::store::writes_in_memory())
    }

    /// With `up_to_date`, the snapshot holds its projects as their files are: only what it
    /// does not hold yet, or holds of another model, is read.
    fn refresh_with(
        &mut self,
        round: Option<(&shared::Round, &DiskState)>,
        up_to_date: bool,
    ) -> Result<()> {
        let wrote = crate::edit::mark();
        // A full scan parses every file: the parses edits handed over are not needed.
        crate::edit::drop_handed();
        let shared = self.shared();
        let old = self.snapshot.clone();
        let seen = round.map(|(_, now)| shared::Seen::new(now, &old));
        let with = shared::Sharing {
            shared: shared.as_deref(),
            round: round.map(|(r, _)| r),
            seen: seen.as_ref(),
            held: up_to_date.then_some(&*old),
        };
        let snap = self.load_again(with)?;
        self.replace_snapshot(snap);
        self.wrote = wrote;
        Ok(())
    }

    /// Whether an external project that could not be loaded can be now, or is looked for
    /// elsewhere, or cannot be for another reason than before: the next refresh joins it, or
    /// says so.
    pub fn missing_moved(&self, round: Option<&shared::Round>) -> bool {
        if self.locations.skip {
            return false;
        }
        let with = shared::Sharing {
            round,
            ..Default::default()
        };
        let texts = Texts::default();
        let own = &self.snapshot.project.model;
        (self.snapshot.externals.iter()).any(|e| {
            let ExternalState::Unavailable(was) = &e.state else {
                return false;
            };
            // The declaration a load goes by: the first one, in its order.
            let decl = (self.snapshot.projects().flatten())
                .find_map(|p| Some((p, p.model.externals.iter().find(|d| d.id == e.id)?)));
            let Some((by, decl)) = decl else {
                return false;
            };
            match resolver::locate(&own.root, &by.model.root, decl, &self.locations) {
                // The refresh tells why.
                Err(_) => true,
                Ok(at) if at != e.location => true,
                Ok(None) => false,
                Ok(Some(at)) => match with.external(&at.path, &e.id, &texts) {
                    Ok(_) => true,
                    Err(why) => why != *was,
                },
            }
        })
    }

    /// From now on, [`Workspace::refresh_written`] reads the files written on this thread
    /// after this call: the snapshot was just brought up to date inside the write lock.
    pub fn writes_from_here(&mut self) {
        self.wrote = crate::edit::mark();
    }

    /// Read again the files tyr wrote or removed on this thread since the snapshot was
    /// read ([`crate::edit::written_since`]), with the files known to hold tags, and no
    /// other (ADR 0030): what a write reads after it. A written file new to the snapshot's
    /// known files (a new file, or one gaining its first tag), a model or ignore file, a
    /// file outside every project here, or files written on another thread make it a full
    /// scan ([`Workspace::refresh`]); nothing written keeps the snapshot. A
    /// [`Workspace::watched`] one reads only the files whose kept parse cannot stand for
    /// them now. A written file still holding the text its edit parsed before writing it
    /// takes that parse ([`crate::edit::take_handed`]) instead of being parsed again.
    pub fn refresh_written(&mut self) -> Result<()> {
        self.read_written(false)
    }

    /// [`Workspace::refresh_written`]; with `peek`, the parses the edits handed over are
    /// copied, not taken ([`crate::edit::take_handed`]).
    fn read_written(&mut self, peek: bool) -> Result<()> {
        let _span = crate::lock::span("refresh_written");
        let t0 = Instant::now();
        let Some(written) = crate::edit::written_since(self.wrote) else {
            return self.refresh();
        };
        let wrote = crate::edit::mark();
        let snap = self.snapshot.clone();
        let w = snap.world();
        let mut touched = vec![false; w.members.len()];
        let mut made = vec![Vec::new(); w.members.len()];
        for path in &written {
            // The project it lies in: of those holding it, the one with the longest root.
            let member = (w.members.iter().enumerate())
                .filter_map(|(i, m)| Some((i, m.as_ref()?.project)))
                .filter(|(_, p)| path.starts_with(&p.model.root))
                .max_by_key(|(_, p)| p.model.root.as_os_str().len());
            let Some((i, p)) = member else {
                return self.refresh();
            };
            let ignore = (path.file_name()).is_some_and(|n| n == ".gitignore" || n == ".tyrignore");
            let known = (p.known_files)
                .binary_search(&p.model.rel_path(path))
                .is_ok();
            let list = *path == crate::known_gaps::path(&p.model);
            // Made, or given its first tag, in memory: a walk does not find the one, and is
            // not needed for the other ([`Workspace::once_each`] looks whether it is read).
            let new = !known
                && crate::store::writes_in_memory()
                && crate::scan::is_scanned(&crate::scan::scanned_extensions(&p.model), path);
            if ignore || *path == p.model.model_path || list || !(known || new) {
                return self.refresh();
            }
            touched[i] = true;
            made[i].extend(new.then(|| path.clone()));
        }
        if touched.contains(&true) {
            let mut read = vec![Vec::new(); touched.len()];
            let mut total = vec![0; touched.len()];
            // Not walked: what the last walk could not read stands.
            let mut unreadable = vec![Vec::new(); touched.len()];
            for (i, m) in w.members.iter().enumerate() {
                let Some(m) = m.as_ref().filter(|_| touched[i]) else {
                    continue;
                };
                let p = m.project;
                total[i] =
                    p.files_scanned + made[i].iter().filter(|f| crate::store::made(f)).count();
                unreadable[i] = p.walk_unreadable();
                read[i] = (p.known_files.iter())
                    .map(|rel| {
                        let f = rel.split('/').fold(p.model.root.clone(), |f, c| f.join(c));
                        // Stamps only for reusing parses kept for them: a one-shot write
                        // compares the bytes ([`Keep::Whole`]).
                        let s = if self.keep == Keep::Stamped {
                            crate::disk::stamp(&f)
                        } else {
                            None
                        };
                        (f, s)
                    })
                    .chain(made[i].drain(..).map(|f| (f, None)))
                    .collect();
            }
            drop(w);
            // Keyed by the path built here from the root; an edit's path differing in
            // form (a verbatim `\\?\` root on Windows) only misses the parse.
            let handed = crate::edit::take_handed(self.wrote, peek);
            self.rescan(&read, &total, &touched, handed, &unreadable, t0, None);
        }
        self.wrote = wrote;
        Ok(())
    }

    /// After a write made from the disk state `before` (the walk inside the lock), the
    /// files written on this thread since `from` read again: [`Workspace::refresh_written`],
    /// or with `whole` a full [`Workspace::refresh`]. Returns the result of reading and the
    /// disk state the workspace shows now ([`DiskState::after_write`]; on an error,
    /// `before`). Every stamp is taken and every walk made before the read, so that another
    /// program's change landing while it reads is read at the next look. Where the read
    /// can change what is walked (a model or an ignore file written, a full refresh, the
    /// written files unknown), it walks again after it and reads what differs from the
    /// walk before. Its files are marked known as the workspace's scans found them now
    /// where it walked or the read changed their mark, else as in `before`: the caller
    /// marks those again by the snapshot `before` was marked by
    /// ([`DiskState::know_since`]).
    pub fn refresh_after_write(
        &mut self,
        before: &DiskState,
        from: crate::edit::Mark,
        whole: bool,
    ) -> (Result<()>, DiskState) {
        let written = crate::edit::written_since(from);
        // The snapshot a walk here marks the known files by (`DiskState::know_since`).
        let walked = self.snapshot().clone();
        let mut at = match &written {
            Some(w) if !whole => before.after_write(self.snapshot(), w),
            Some(w) => before.as_written(DiskState::walk(self.snapshot()), w),
            None => DiskState::walk(self.snapshot()),
        };
        let read = match whole {
            true => self.refresh(),
            false => self.refresh_written(),
        };
        if read.is_err() {
            return (read, before.clone());
        }
        at.know_since(&walked, self.snapshot());
        let world = self.snapshot().world();
        let scope = |p: &PathBuf| {
            (p.file_name()).is_some_and(|n| n == ".gitignore" || n == ".tyrignore")
                || (world.members.iter().flatten()).any(|m| {
                    let model = &m.project.model;
                    *p == model.model_path || *p == crate::known_gaps::path(model)
                })
        };
        let rescope = whole || written.as_ref().is_none_or(|w| w.iter().any(scope));
        drop(world);
        if !rescope {
            return (Ok(()), at);
        }
        let walked = self.snapshot().clone();
        let mut again = DiskState::walk(&walked);
        let changes = at.changes(&again);
        let read = match changes.is_empty() {
            true => Ok(()),
            false => self.refresh_files(&again, &changes),
        };
        again.know_since(&walked, self.snapshot());
        (read, again)
    }

    /// Scan the project again, reading only the files known to hold tags and those that
    /// changed (ADR 0030): `now` is the disk state the files are read at, `changes` what
    /// differs from the state of the last scan. A [`Workspace::watched`] one reads only
    /// the files whose kept parse cannot stand for them at their stamp in `now`, and
    /// reuses the others. The result is the full scan's. A changed model scans everything
    /// again ([`Workspace::refresh`]); an external project that could not be loaded and can
    /// be now is read, and no other; no file changed keeps the snapshot as it is.
    pub fn refresh_files(
        &mut self,
        now: &crate::disk::DiskState,
        changes: &crate::disk::Changes,
    ) -> Result<()> {
        self.refresh_files_with(now, changes, None)?;
        self.refresh_versions(None);
        Ok(())
    }

    /// Whether [`Workspace::refresh_versions`] has something to find again.
    pub fn versions_moved(&self) -> bool {
        version::named::moved(&self.snapshot.project.model, &self.snapshot.externals)
    }

    /// Look again what the copies of other projects are against the versions the model names
    /// of them (ADR 0058), where a tag or commit may have come or moved since; true when one
    /// is another than it was. No file is read for it when nothing did.
    pub fn refresh_versions(&mut self, round: Option<&shared::Round>) -> bool {
        let old = &self.snapshot;
        if old.externals.iter().all(|e| e.version.is_none()) {
            return false;
        }
        let mut externals: Vec<External> = old.externals.iter().map(External::again).collect();
        let Some(other) = version::named::judge(&old.project.model, &mut externals, round) else {
            return false;
        };
        let mut snap = Snapshot {
            project: old.project.clone(),
            graph: old.graph.clone(),
            timing: old.timing,
            externals,
            cross: Cross::default(),
            memo: match other {
                true => Default::default(),
                false => old.memo.clone(),
            },
        };
        let cross = {
            let w = snap.world();
            Cross::new(&w.ids, &w.members)
        };
        snap.cross = cross;
        self.replace_snapshot(snap);
        other
    }

    /// [`Workspace::refresh_files`] in a round: what the round read already is not read
    /// again where it stands for what a read would find.
    pub fn refresh_files_in(
        &mut self,
        now: &crate::disk::DiskState,
        changes: &crate::disk::Changes,
        round: &shared::Round,
    ) -> Result<()> {
        self.refresh_files_with(now, changes, Some(round))?;
        self.refresh_versions(Some(round));
        Ok(())
    }

    /// Whether the project can be loaded, or why not: asked, before its files are looked at,
    /// of one whose last refresh failed. Reads the models and where the projects are, and no
    /// project this workspace holds.
    pub fn opens_in(&self, round: &shared::Round) -> Result<()> {
        let shared = self.shared();
        let with = shared::Sharing {
            shared: shared.as_deref(),
            round: Some(round),
            seen: None,
            held: Some(&self.snapshot),
        };
        self.load_again(with).map(drop)
    }

    /// [`Workspace::refresh_files_in`] after one that failed: the models are read again though
    /// no file changed, and the projects whose model says what it did are kept.
    pub fn refresh_again_in(
        &mut self,
        now: &crate::disk::DiskState,
        changes: &crate::disk::Changes,
        round: &shared::Round,
    ) -> Result<()> {
        self.read_changed(now, changes, Some(round));
        self.refresh_with(Some((round, now)), true)
    }

    fn refresh_files_with(
        &mut self,
        now: &crate::disk::DiskState,
        changes: &crate::disk::Changes,
        round: Option<&shared::Round>,
    ) -> Result<()> {
        if changes.model {
            return self.refresh_with(round.map(|r| (r, now)), false);
        }
        self.read_changed(now, changes, round);
        match self.missing_moved(round) {
            true => self.refresh_with(round.map(|r| (r, now)), true),
            false => Ok(()),
        }
    }

    /// The files `changes` names read again, no model among them.
    fn read_changed(
        &mut self,
        now: &crate::disk::DiskState,
        changes: &crate::disk::Changes,
        round: Option<&shared::Round>,
    ) {
        let old = &self.snapshot;
        let t0 = Instant::now();
        // Per project (as `Entry::member` counts them): the files to read, and how many
        // files of a scanned type the walk found.
        let members = 1 + old.externals.len();
        let mut touched = vec![false; members];
        for m in (changes.files.iter().map(|(m, _)| m)).chain(&changes.unreadable) {
            if let Some(t) = touched.get_mut(*m) {
                *t = true;
            }
        }
        // A file of any kind came or went: a document's link may name it (`broken_links:`).
        if changes.walk {
            for (t, p) in touched.iter_mut().zip(old.projects()) {
                *t |= p.is_some_and(|p| p.model.broken_links.is_some());
            }
        }
        // Nothing to read (a directory's time changed, say): the snapshot stands.
        if !touched.contains(&true) {
            return;
        }
        let mut read: Vec<Vec<(PathBuf, crate::disk::Stamp)>> = vec![Vec::new(); members];
        let mut total = vec![0; members];
        let changed: std::collections::HashSet<(usize, &Path)> = (changes.files.iter())
            .map(|(m, p)| (*m, p.as_path()))
            .collect();
        for e in now.entries().iter().filter(|e| e.is_file()) {
            let Some(r) = read.get_mut(e.member) else {
                continue;
            };
            total[e.member] += 1;
            if e.kind == crate::disk::Kind::Known || changed.contains(&(e.member, e.path.as_path()))
            {
                r.push((e.path.clone(), e.stamp));
            }
        }
        let unreadable: Vec<Vec<crate::diagnostic::Diagnostic>> =
            (0..members).map(|m| now.unreadable(m)).collect();
        let round = round.map(|r| (r, now));
        self.rescan(
            &read,
            &total,
            &touched,
            HashMap::new(),
            &unreadable,
            t0,
            round,
        );
    }

    /// The disk state `now`, found for the projects of `before`, for those this workspace
    /// holds after a refresh (in `round`, if it was in one): numbered as they are, without the ones that went, and with a walk of
    /// those that joined, which were read before it and are read again as it finds them
    /// (another program's change between the two would else never be read).
    pub fn follow(
        &mut self,
        now: DiskState,
        before: &Snapshot,
        round: Option<&shared::Round>,
    ) -> DiskState {
        if before.same_projects(&self.snapshot) {
            return now;
        }
        let snap = self.snapshot.clone();
        let (now, joined) = now.follow(before, &snap, &|member, p| {
            let (mut entries, unreadable) = match round {
                Some(r) => r.walk_project(member, p),
                None => crate::disk::walk_project(
                    &p.model,
                    member,
                    &crate::disk::known_in(&p.known_files),
                ),
            };
            // The model was read before this walk: its time is the one from before that,
            // or any but its own when that is not known.
            let list = crate::known_gaps::path(&p.model);
            for e in entries.iter_mut() {
                let read_at = match &e.path {
                    f if *f == p.model.model_path => p.model.read_at,
                    f if *f == list => p.model.known_gaps.read_at,
                    _ => continue,
                };
                e.stamp = read_at.or(Some((std::time::SystemTime::UNIX_EPOCH, 0)));
                e.racy = true;
            }
            (entries, unreadable)
        });
        let files = (now.entries().iter())
            .filter(|e| e.is_file() && joined.contains(&e.member))
            .map(|e| (e.member, e.path.clone()))
            .collect();
        let changes = crate::disk::Changes {
            files,
            unreadable: joined,
            ..Default::default()
        };
        self.read_changed(&now, &changes, round);
        now
    }

    /// The snapshot again with the projects `touched` (as `Entry::member` counts them)
    /// scanned from their files `read`, of the `total` files of a scanned type each has
    /// ([`Project::scan_files`]); the others kept as they are. `handed`: the parses the
    /// edits made of the files they wrote. `unreadable`: what each project's walk could
    /// not read. `t0`: when the work began. In a `round`, with the files as found before
    /// it, a project the round read already is taken from it.
    #[allow(clippy::too_many_arguments)]
    fn rescan(
        &mut self,
        read: &[Vec<(PathBuf, crate::disk::Stamp)>],
        total: &[usize],
        touched: &[bool],
        handed: HashMap<PathBuf, crate::edit::Handed>,
        unreadable: &[Vec<crate::diagnostic::Diagnostic>],
        t0: Instant,
        round: Option<(&shared::Round, &DiskState)>,
    ) {
        let old = &self.snapshot;
        let shared = self.shared();
        let seen = round.map(|(_, now)| shared::Seen::new(now, old));
        let with = shared::Sharing {
            shared: shared.as_deref(),
            round: round.map(|(r, _)| r),
            seen: seen.as_ref(),
            held: None,
        };
        // Whether every project read again holds what it held: the snapshot's state is the
        // old one's then, and so are its check and what else it computes.
        let same = std::cell::Cell::new(self.keep != Keep::Nothing);
        let index = std::cell::Cell::new(Duration::ZERO);
        let handed = std::cell::RefCell::new(handed);
        // A project read again, with its graph: the old one when it reads as it did.
        let rescan = |m: usize, p: &Arc<Project>, graph: &Arc<Graph>| -> shared::Held {
            // A template read again may have changed: the check reads it (placeholders).
            let template = (read[m].iter())
                .any(|(path, _)| (p.model.items.iter()).any(|d| d.template.as_ref() == Some(path)));
            if let Some(held) = with.reread(&p.model) {
                let unchanged = !template && (Arc::ptr_eq(&held.0, p) || held.0.reads_as(p));
                same.set(same.get() && unchanged);
                return held;
            }
            let keep = match m {
                0 => self.keep,
                _ => self.keep.for_externals(),
            };
            let mine = (read[m].iter())
                .filter_map(|(f, _)| handed.borrow_mut().remove_entry(f))
                .collect();
            let walked = unreadable.get(m).map_or(&[][..], Vec::as_slice);
            let newest = with.shared.and_then(|s| s.parses(&p.model));
            let project = Project::scan_files(
                p.model.clone(),
                &read[m],
                total[m],
                keep,
                newest.as_ref().unwrap_or(&p.parses),
                mine,
                walked,
            );
            let unchanged = keep != Keep::Nothing && !template && project.reads_as(p);
            same.set(same.get() && unchanged);
            let t = Instant::now();
            let new = |project: &Project| match unchanged {
                true => graph.clone(),
                false => Arc::new(Graph::new(project)),
            };
            let held = match with.shared {
                Some(s) => s.settle(project, template, new),
                None => {
                    let graph = new(&project);
                    (Arc::new(project), graph)
                }
            };
            index.set(index.get() + t.elapsed());
            with.keep(&held);
            held
        };
        let (project, own_graph) = match touched[0] {
            true => rescan(0, &old.project, &old.graph),
            false => (old.project.clone(), old.graph.clone()),
        };
        let timing = LoadTiming {
            model: Duration::ZERO,
            scan: t0.elapsed() - index.get(),
            index: index.get(),
            derive: project.derive_time,
        };
        let mut externals: Vec<External> = (old.externals.iter().enumerate())
            .map(|(i, e)| External {
                version: e.version.clone(),
                id: e.id.clone(),
                direct: e.direct,
                location: e.location.clone(),
                state: match &e.state {
                    ExternalState::Loaded(l) if touched[i + 1] => {
                        let (project, graph) = rescan(i + 1, &l.project, &l.graph);
                        ExternalState::Loaded(Loaded { project, graph })
                    }
                    ExternalState::Loaded(l) => ExternalState::Loaded(l.clone()),
                    ExternalState::Unavailable(why) => ExternalState::Unavailable(why.clone()),
                },
            })
            .collect();
        let judged = version::named::judge(&project.model, &mut externals, with.round);
        same.set(same.get() && judged != Some(true));
        let mut snap = Snapshot {
            project,
            graph: own_graph,
            timing,
            externals,
            cross: Cross::default(),
            memo: match same.get() {
                true => old.memo.clone(),
                false => Default::default(),
            },
        };
        if !snap.externals.is_empty() {
            let cross = {
                let w = snap.world();
                Cross::new(&w.ids, &w.members)
            };
            snap.cross = cross;
        }
        self.replace_snapshot(snap);
    }

    pub fn snapshot(&self) -> &Arc<Snapshot> {
        &self.snapshot
    }

    pub fn project(&self) -> &Project {
        &self.snapshot.project
    }

    pub fn graph(&self) -> &Arc<Graph> {
        &self.snapshot.graph
    }

    pub fn cwd(&self) -> &Path {
        &self.cwd
    }

    pub fn access(&self) -> Access {
        self.access
    }

    /// The words after `tyr` that run a command in external project `id` from this one:
    /// `--project ID `, or `-C DIR ` (its own directory) for one this project's model marks
    /// `readonly: true`, where `--project` would refuse a write.
    pub fn tyr_in(&self, id: &str) -> String {
        let own = (self.project().model.readonly_external(id))
            .then(|| self.snapshot().external(id)?.location.as_ref())
            .flatten();
        match own {
            Some(l) => {
                let words = projects::in_own_directory(&l.path, "");
                format!("{} ", words.strip_prefix("tyr ").unwrap_or(&words))
            }
            None => format!("--project {id} "),
        }
    }

    /// Why the workspace is read-only, when the project that opened it marks it
    /// `readonly: true` (none for `--readonly`): the message a write is refused with.
    pub fn read_only_why(&self) -> Option<&str> {
        self.read_only_why.as_deref()
    }

    /// Fail with [`crate::ErrorKind::ReadOnly`] unless files may be changed.
    pub fn require_write(&self, what: &str) -> Result<()> {
        if let Some(why) = &self.read_only_why {
            bail!(ReadOnly, "cannot {what}: {why}");
        }
        if self.access == Access::ReadOnly {
            bail!(ReadOnly, "cannot {what}: the workspace is read-only");
        }
        Ok(())
    }

    /// Refuse `expected` for the document `rel`, which has no hash it could be compared with: left
    /// unread, it would promise a check that nobody made.
    pub(crate) fn expected_of_document(&self, rel: &str, expected: Option<&str>) -> Result<()> {
        match expected.filter(|e| !e.is_empty()) {
            None => Ok(()),
            Some(_) => bail!(
                InvalidInput,
                "`expected` goes with an item; {rel} is a document: leave it out"
            ),
        }
    }

    /// Refuse a write based on an item as it was: when `expected` is given and the item's
    /// hash ([`Item::hash`]) is no longer it, fail with `Conflict` (ADR 0022). The item is
    /// hashed as its file holds it now, not as the snapshot does: a snapshot a moment
    /// behind (another program's write that kept the file's time) must not let a stale
    /// draft overwrite it. An item no longer in its file is hashed as the snapshot has it:
    /// the write then finds it gone.
    pub fn check_expected(&self, i: usize, expected: Option<&str>) -> Result<()> {
        let Some(expected) = expected.filter(|e| !e.is_empty()) else {
            return Ok(());
        };
        let it = self.item(i);
        let now = hash_in_file(&self.project().model, it);
        self.compare_expected(it, now, expected)
    }

    /// [`Workspace::check_expected`] for an item that is read, not written, also one of
    /// another project: what is written about it comes from the snapshot, so the snapshot
    /// must hold what was read, and its file still.
    pub fn check_expected_ref(&self, r: ItemRef, expected: &str) -> Result<()> {
        let w = self.snapshot.world();
        let m = w.member(r.project).expect("a ref to a loaded project");
        let it = w.item(r);
        let name = match w.ids[r.project].filter(|_| !r.is_local()) {
            Some(id) => format!("{id}:{}", crate::graph::key_or_short(m.project, it)),
            None => crate::graph::key_or_short(m.project, it),
        };
        compare_hash(&name, it.hash(), expected)?;
        compare_hash(&name, hash_in_file(&m.project.model, it), expected)
    }

    fn compare_expected(&self, it: &Item, now: String, expected: &str) -> Result<()> {
        compare_hash(
            &crate::graph::key_or_short(self.project(), it),
            now,
            expected,
        )
    }

    /// The hashes of the items of this project's file `path` as it holds them now, by id;
    /// none when it cannot be read.
    fn hashes_in_file(&self, path: &Path) -> HashMap<String, String> {
        hashes_in_file(&self.project().model, path)
    }

    /// [`Workspace::check_expected`] for items given as a list, with their hashes in the
    /// same order; an empty list expects nothing, any other length is refused.
    pub fn check_expected_all(&self, items: &[usize], expected: &[String]) -> Result<()> {
        if expected.is_empty() {
            return Ok(());
        }
        if expected.len() != items.len() {
            bail!(
                InvalidInput,
                "expected has {} hashes for {} items: give one per item, in order",
                expected.len(),
                items.len()
            );
        }
        // Each file read once.
        let mut files: HashMap<&Path, HashMap<String, String>> = HashMap::new();
        for (i, e) in items.iter().zip(expected) {
            if e.is_empty() {
                continue;
            }
            let it = self.item(*i);
            let hashes = (files.entry(&it.path)).or_insert_with(|| self.hashes_in_file(&it.path));
            let now = (hashes.get(&it.id).filter(|_| !it.id.is_empty()).cloned())
                .unwrap_or_else(|| it.hash());
            self.compare_expected(it, now, e)?;
        }
        Ok(())
    }

    pub fn resolve(&self, reference: &str) -> Result<usize> {
        self.graph().resolve(&self.project().items, reference)
    }

    pub fn item(&self, i: usize) -> &Item {
        &self.project().items[i]
    }

    pub fn summary(&self, i: usize) -> ItemSummary {
        ItemSummary::new(self.project(), self.item(i))
    }

    /// An item of this project or of a loaded external one.
    pub fn item_ref(&self, r: ItemRef) -> &Item {
        if r.is_local() {
            return self.item(r.item);
        }
        let l = self.snapshot.externals[r.project - 1]
            .loaded()
            .expect("a ref to a loaded project");
        &l.project.items[r.item]
    }

    /// The summary of an item of this project or of an external one.
    pub fn summary_ref(&self, r: ItemRef) -> ItemSummary {
        if r.is_local() {
            return self.summary(r.item);
        }
        let w = self.snapshot.world();
        let m = w.member(r.project).expect("a ref to a loaded project");
        let mut s = ItemSummary::new(m.project, &m.project.items[r.item]);
        s.project = w.ids[r.project].map(str::to_string);
        s
    }

    /// The index (0: this project, `k`: external `k - 1`) of the project named `name`: a
    /// project id, or its last part when no other project ends the same way. `None` when
    /// no project matches.
    pub fn project_index(&self, name: &str) -> Result<Option<usize>> {
        let w = self.snapshot.world();
        if let Some(k) = w.index_of(name) {
            return Ok(Some(k));
        }
        let matches: Vec<usize> = (0..w.ids.len())
            .filter(|&k| w.ids[k].is_some_and(|id| id.rsplit('/').next() == Some(name)))
            .collect();
        match matches.as_slice() {
            [] => Ok(None),
            [k] => Ok(Some(*k)),
            _ => bail!(
                Ambiguous,
                "'{name}' matches several projects ({}); give the whole id",
                matches
                    .iter()
                    .filter_map(|&k| w.ids[k])
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        }
    }

    /// Resolve a reference to an item of this project or, failing that, of an external
    /// one. `PROJECT:REF` looks in that project only; `PROJECT` is a project id or its
    /// last part when no other project ends the same way.
    pub fn resolve_any(&self, reference: &str) -> Result<ItemRef> {
        let w = self.snapshot.world();
        let r = reference.trim();
        if let Some((p, rest)) = r.rsplit_once(':')
            && let Some(k) = self.project_index(p)?
        {
            let Some(m) = w.member(k) else {
                bail!(
                    NotFound,
                    "project '{}' is not available (see `tyr projects`)",
                    w.ids[k].unwrap_or(p)
                );
            };
            let item = m.graph.resolve(&m.project.items, rest)?;
            return Ok(ItemRef { project: k, item });
        }
        let local = match self.resolve(r) {
            Ok(i) => return Ok(ItemRef::local(i)),
            Err(e) => e,
        };
        if local.kind != crate::ErrorKind::NotFound {
            return Err(local);
        }
        // A project the model lists is meant before one that only another one lists.
        let listed = crate::users::Listed::new(&w);
        let mut found: Vec<ItemRef> = Vec::new();
        for near in [true, false] {
            for k in (1..w.members.len()).filter(|&k| listed.sees(k) == near) {
                let Some(m) = w.member(k) else { continue };
                match m.graph.resolve(&m.project.items, r) {
                    Ok(item) => found.push(ItemRef { project: k, item }),
                    Err(e) if e.kind == crate::ErrorKind::Ambiguous => return Err(e),
                    Err(_) => {}
                }
            }
            if !found.is_empty() {
                break;
            }
        }
        match found.as_slice() {
            [] => {
                // A slip in a key of another project's: when no key here is near, or that one
                // is the same but for upper and lower case and the one here is not.
                let here = self.graph().near(r);
                let same_letters = |k: &str| k.to_lowercase() == r.to_lowercase();
                let near = listed.loaded.iter().find_map(|&k| {
                    let (id, m) = (w.ids[k]?, w.member(k)?);
                    let key = m.graph.near(r)?;
                    (here.is_none_or(|h| same_letters(key) && !same_letters(h)))
                        .then(|| format!("{id}:{key}"))
                });
                match near {
                    Some(k) => bail!(NotFound, "no item matches '{r}'; did you mean '{k}'?"),
                    None => Err(local),
                }
            }
            [one] => Ok(*one),
            many => bail!(
                Ambiguous,
                "'{r}' matches items in several projects; write PROJECT:{r} with one of: {}",
                many.iter()
                    .filter_map(|m| w.ids[m.project])
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        }
    }

    /// Resolve a reference to an item of this project, for commands that cannot work on
    /// another project's items; one that names such an item fails with `NotAllowed`.
    /// The document `reference` names, by its path (project-relative) or by the id its
    /// `<tyr-doc>` gives: an index into the project's `docs`.
    pub fn doc_index(&self, reference: &str) -> Option<usize> {
        let p = self.project();
        let r = reference.trim().trim_start_matches("./");
        if let Some(i) = p
            .doc(r)
            .and_then(|d| p.docs.iter().position(|x| x.key == d.key))
        {
            return Some(i);
        }
        // A path from the current directory, as `doc` and `list` take it.
        if let Some(rel) = self.doc_path(r)
            && let Some(i) = p.docs.iter().position(|d| d.key == rel)
        {
            return Some(i);
        }
        // The id its `<tyr-doc>` gives, or a unique prefix of it (at least 8 characters).
        let canonical = crate::scan::canonical_id(r);
        let with_id = || {
            p.docs
                .iter()
                .enumerate()
                .filter(|(_, d)| d.raw_id.is_some())
        };
        if let Some((i, _)) = with_id().find(|(_, d)| d.id == canonical) {
            return Some(i);
        }
        let prefix = r.to_ascii_lowercase();
        if prefix.len() >= 8 {
            let mut found = with_id().filter(|(_, d)| d.id.starts_with(&prefix));
            if let (Some((i, _)), None) = (found.next(), found.next()) {
                return Some(i);
            }
        }
        None
    }

    /// `reference` as a project-relative path of an existing file of a type the model
    /// reads, given from the current directory (or the project root), if it is one.
    pub fn doc_path(&self, reference: &str) -> Option<String> {
        let model = &self.project().model;
        let path = crate::edit::project_path(model, self.cwd(), &self.locate(reference)).ok()?;
        (crate::store::is_file(&path) && model.file_type_for(&path).is_some())
            .then(|| model.rel_path(&path))
    }

    /// The item at `FILE:LINE`, any line of it with its tag blocks' fences; `None` when
    /// `reference` is not a line of a file of this project. The one way to name one of
    /// several items with the same id. A path that is one file from the current directory and
    /// another from the project's root, as the check writes it, is refused.
    pub fn resolve_place(&self, reference: &str) -> Result<Option<usize>> {
        let Some((file, line)) = reference.trim().rsplit_once(':') else {
            return Ok(None);
        };
        // Also `FILE:25-34`, as MCP shows an item's place: its first line.
        let line = line.split('-').next().unwrap_or(line);
        let Ok(line) = line.parse::<usize>() else {
            return Ok(None);
        };
        let project = self.project();
        let here = self.doc_path(file);
        // `./` and `../` say that it is from the current directory.
        let of_root = (!file.starts_with('.'))
            .then(|| self.doc_path(&project.model.root.join(file).to_string_lossy()))
            .flatten();
        let file = match (here, of_root) {
            (Some(here), Some(other)) if here != other => bail!(
                Ambiguous,
                "{file} is {here} from here and {other} from the project's root; give `./{file}:{line}` for the first, or run this in the root"
            ),
            (Some(f), _) | (None, Some(f)) => f,
            (None, None) => return Ok(None),
        };
        // In a file's order, as the edit counts them.
        let in_file: Vec<usize> = (project.items.iter().enumerate())
            .filter(|(_, it)| it.file == file)
            .map(|(i, _)| i)
            .collect();
        let path = project.model.root.join(&file);
        match crate::edit::items_at(&project.model, &path, line)?.as_slice() {
            [k] if *k < in_file.len() => Ok(Some(in_file[*k])),
            [] => bail!(NotFound, "no item at {file}:{line}"),
            several => {
                let at = several.iter().filter_map(|k| in_file.get(*k));
                let at: Vec<String> = at.map(|&i| project.items[i].location()).collect();
                bail!(
                    Ambiguous,
                    "{file}:{line} is a line of {} items; give the line of a tag of one: {}",
                    several.len(),
                    at.join(", ")
                )
            }
        }
    }

    /// Which item of its file `i` is, when another item has its id too: how an edit tells
    /// it from the other ([`crate::edit::Which`]).
    pub fn place_in_file(&self, i: usize) -> Option<usize> {
        let items = &self.project().items;
        self.graph().shared_id(items, i)?;
        Some(
            items[..i]
                .iter()
                .filter(|it| it.file == items[i].file)
                .count(),
        )
    }

    /// [`Workspace::resolve_any`] for what a write records by its id (a link's target, a
    /// reference, a pin): an item whose id another item has too is refused, also by a key
    /// of its own.
    pub fn resolve_named(&self, reference: &str) -> Result<crate::graph::ItemRef> {
        let r = self.resolve_any(reference)?;
        let w = self.snapshot().world();
        let shared =
            (w.member(r.project)).and_then(|m| m.graph.shared_id(&m.project.items, r.item));
        shared.map_or(Ok(r), Err)
    }

    /// [`Workspace::resolve_named`] for the target of a new link or reference: its id is written
    /// there, so it must be a UUID.
    pub fn resolve_target(&self, reference: &str) -> Result<crate::graph::ItemRef> {
        let r = self.resolve_named(reference)?;
        let it = self.item_ref(r);
        if uuid::Uuid::parse_str(&it.id).is_ok() {
            return Ok(r);
        }
        let (name, at) = (self.name_across(r), it.location());
        let (there, fix) = match r.is_local() {
            true => ("", "`tyr check --fix`"),
            false => (" there", "`tyr check --fix` in its project"),
        };
        match it.id.as_str() {
            "" => bail!(
                InvalidInput,
                "{name} ({at}) has no id yet, and a link or reference holds its target's id: run {fix} first"
            ),
            id => bail!(
                InvalidInput,
                "the id of {name} ({at}) is '{id}', which is no UUID, and a link or reference holds its \
                 target's id: take `id=\"{id}\"` out of its tag{there}, then {fix} writes one"
            ),
        }
    }

    /// [`Workspace::resolve`] for a write: an item of another project is refused with what to
    /// do, and one found by its key whose id another item has too, since the edit finds the
    /// item by its id.
    pub fn resolve_own(&self, reference: &str, what: &str) -> Result<usize> {
        self.resolve_own_hinted(reference, what, |project, _| {
            format!("do it there (`tyr {}`)", self.tyr_in(project).trim_end())
        })
    }

    /// [`Workspace::resolve_own`], with `there(project, name)` saying what to do instead
    /// for an item of another project (which project to give, or the exact command).
    pub fn resolve_own_hinted(
        &self,
        reference: &str,
        what: &str,
        there: impl FnOnce(&str, &str) -> String,
    ) -> Result<usize> {
        match self.resolve(reference) {
            Ok(i) => (self.graph().shared_id(&self.project().items, i)).map_or(Ok(i), Err),
            Err(e) if e.kind == crate::ErrorKind::NotFound => match self.resolve_any(reference) {
                Ok(r) if !r.is_local() => {
                    let s = self.summary_ref(r);
                    let name = s.key.unwrap_or(s.short_id);
                    let project = s.project.unwrap_or_default();
                    bail!(
                        NotAllowed,
                        "cannot {what} {name}: it belongs to project '{project}'; {}",
                        there(&project, &name)
                    )
                }
                _ => Err(e),
            },
            Err(e) => Err(e),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, serde::Deserialize, schemars::JsonSchema)]
pub struct ItemSummary {
    pub id: String,
    /// The id's first 8 characters; left out where the whole id is enough (`list` with
    /// `full`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub short_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(rename = "type")]
    pub item_type: String,
    pub title: String,
    pub file: String,
    pub line: usize,
    /// The line of its closing tag (or of its last text when it has none): the item is
    /// `file:line-end_line`, the ```` ```xml tyr ```` fence lines of a Markdown item just
    /// outside. 0 where the item is not in a file (an old version).
    #[serde(default)]
    pub end_line: usize,
    /// Retired (`obsolete="true"`); omitted when false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub obsolete: bool,
    /// The id of the project the item belongs to, for an item of an external project
    /// (`file` is then relative to that project).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
}

impl ItemSummary {
    /// A target no item has (a dangling link or reference), named as written: an id cut
    /// to a short id, anything else whole.
    pub(crate) fn missing(target: &str, project: Option<String>) -> ItemSummary {
        ItemSummary {
            id: target.to_string(),
            short_id: if uuid::Uuid::parse_str(target).is_ok() {
                crate::scan::short_id(target).to_string()
            } else {
                target.to_string()
            },
            key: None,
            item_type: String::new(),
            title: "(missing item)".into(),
            file: String::new(),
            line: 0,
            end_line: 0,
            obsolete: false,
            project,
        }
    }

    pub fn new(project: &Project, it: &Item) -> ItemSummary {
        ItemSummary {
            id: it.id.clone(),
            short_id: it.short_id().to_string(),
            key: item_key(project, it),
            item_type: it.item_type.clone(),
            title: it.title.clone(),
            file: it.file.clone(),
            line: it.line,
            end_line: it.end_line,
            obsolete: it.obsolete,
            project: None,
        }
    }

    /// The item's name in messages: its key, else its short id.
    pub fn name(&self) -> String {
        self.key.clone().unwrap_or_else(|| self.short_id.clone())
    }

    /// Its name with its project, when that is another one: `PROJECT:KEY`.
    pub fn full_name(&self) -> String {
        match &self.project {
            Some(p) => format!("{p}:{}", self.name()),
            None => self.name(),
        }
    }
}

/// What a refusal says of an item whose hash is not the one expected, after its name; the web
/// UI gets other words after it (`SAYS_A_COMMAND`).
pub(crate) const CHANGED_SINCE_READ: &str = " changed since it was read";

/// Refuse a write based on the item `name` as it was: its hash is `now`, not `expected`.
fn compare_hash(name: &str, now: String, expected: &str) -> Result<()> {
    if now != expected {
        bail!(
            Conflict,
            "{name}{CHANGED_SINCE_READ} (its hash is {now}, not {expected}); read it again with `tyr show {name}`"
        );
    }
    Ok(())
}

/// The hash of `it` as its file, of the project with `model`, holds it now; as the snapshot
/// has it when the file does not hold it any more.
fn hash_in_file(model: &crate::model::Model, it: &Item) -> String {
    (Some(it).filter(|it| !it.id.is_empty()))
        .and_then(|it| hashes_in_file(model, &it.path).remove(&it.id))
        .unwrap_or_else(|| it.hash())
}

/// The hashes of the items of the file `path`, of the project with `model`, as it holds them
/// now, by id; none when it cannot be read.
pub(crate) fn hashes_in_file(model: &crate::model::Model, path: &Path) -> HashMap<String, String> {
    let text = crate::scan::read_text(path).ok().flatten();
    let scan = text.and_then(|t| crate::scan::scan_text(model, path, &model.rel_path(path), &t));
    (scan.into_iter().flat_map(|s| s.items))
        .map(|x| {
            let h = x.hash();
            (x.id, h)
        })
        .collect()
}

/// What the links of the project `home` (one that has the project `pid` as an external)
/// say about the items `targets` of `pid`, each given as its id and its name: a link that
/// is suspect, points to an item that is gone, or to an obsolete one; as `findings` lines
/// naming `home`. For a write into an external project, which cannot see these links
/// itself (ADR 0013): the CLI and MCP through [`Workspace::home_findings`], a server that
/// keeps `home` open directly.
pub fn home_findings_in(home: &Workspace, pid: &str, targets: &[(String, String)]) -> Vec<String> {
    let snap = home.snapshot();
    let w = snap.world();
    let Some(k) = (1..w.members.len()).find(|&k| w.ids[k] == Some(pid)) else {
        return Vec::new();
    };
    let Some(m) = w.member(k) else {
        return Vec::new();
    };
    let own = w.own();
    let here = match own.project.model.id.as_deref() {
        Some(id) => format!("in project '{id}'"),
        None => "in the project that uses it".to_string(),
    };
    let mut out = Vec::new();
    for (id, name) in targets {
        let target = crate::scan::canonical_id(id);
        let mut suspect: Vec<String> = Vec::new();
        for it in own.project.items.iter().filter(|it| !it.obsolete) {
            let from = crate::graph::unique_name(own.project, own.graph, it);
            for l in it.links.iter().filter(|l| {
                l.project.as_deref() == Some(pid) && crate::scan::canonical_id(&l.target) == target
            }) {
                let Some(&t) = m.graph.by_id.get(&target) else {
                    out.push(format!(
                        "error[dangling-link]: {here}, {from}'s '{}' link points to {name}, \
                         which is gone: link what took its place, or remove the link, which ends \
                         that trace (`{}`)",
                        l.link_type,
                        unlink_command(&from, &l.link_type, &l.target)
                    ));
                    continue;
                };
                let t = &m.project.items[t];
                if t.obsolete {
                    let there = format!("{pid}:{name}");
                    out.push(format!(
                        "warning[link-to-obsolete]: {here}, the '{}' link from {from} to {name} \
                         is to an obsolete item: point it at the item that replaced it (`{}`); \
                         without a replacement, removing it (`{}`) ends that trace",
                        l.link_type,
                        point_command(std::slice::from_ref(&from), Some(&l.link_type), &there),
                        unlink_command(&from, &l.link_type, &there)
                    ));
                } else if crate::review::link_review(&own.project.model, l, t, &m.project.model)
                    == Some(crate::review::LinkReview::Suspect)
                    && !suspect.contains(&from)
                {
                    suspect.push(from.clone());
                }
            }
        }
        suspect.sort();
        match suspect.as_slice() {
            [] => {}
            [one] => out.push(format!(
                "warning[suspect-link]: {here}, the link from {one} to {name} is suspect now \
                 (`tyr review {one} --to {name}` once it is checked)"
            )),
            many => out.push(format!(
                "warning[suspect-link]: {here}, {} links to {name} are suspect now, from {} \
                 (`tyr review --list`)",
                many.len(),
                many.join(", ")
            )),
        }
    }
    out
}

/// Where an error of the edits names a flag, for the front ends that have none: the words
/// with the flag, and what the web UI says there. Only these are said in other words, since
/// an error may quote the project's text.
const NAMES_A_FLAG: [(&str, &str); 2] = [
    (
        "say which with `--line`, such as",
        "say which by its line, such as",
    ),
    (
        "`--under` puts an item there",
        "an item goes under it, not next to it",
    ),
];

/// What an error says to do on the command line that a reader in the browser can't use as it
/// stands (a listing the page itself is, a hash, `ITEM` for a name): from the first text to
/// the second, and what the web UI says there. A command to run as it is stays.
const SAYS_A_COMMAND: [(&str, &str, &str); 13] = [
    (
        " (its hash is ",
        "; read it again with `tyr ",
        "; look at it as it is now, then try again",
    ),
    (
        " (no prose there has the hash ",
        " --format json`",
        "; choose it again",
    ),
    ("; read it with `tyr doc ", " --format json`", ""),
    (
        ": give it as `tyr doc ",
        " --format json` shows it, outside every item",
        "; choose it again, outside every item",
    ),
    ("; `tyr doc ", " --outline` shows them", ""),
    (" (`tyr doc ", " --outline` lists them)", ""),
    (" (`tyr doc ", " --outline` gives their lines)", ""),
    (
        " (`tyr delete ITEM ITEM`), or retire it (`tyr obsolete",
        " ITEM`)",
        ", or mark it obsolete",
    ),
    (" first (`tyr ref ", " --force`)", " first"),
    (
        "; run `tyr log` again without",
        " `--next`",
        "; open the log again",
    ),
    ("; change fields with `set` and links", " `unlink`", ""),
    ("; create items with", " `create`", ""),
    ("; do it there (`tyr ", "`)", "; do it there"),
];

/// `message` with what stands from `start` to the next `end` said as `words`, wherever it
/// does (one message may join several refusals), and to the end of the command when `end`
/// begins one.
fn between(message: String, start: &str, end: &str, words: &str) -> String {
    let Some(a) = message.find(start) else {
        return message;
    };
    let from = a + start.len();
    match message[from..].find(end) {
        Some(b) => {
            let rest = &message[from + b + end.len()..];
            let rest = match end.ends_with("`tyr ") {
                true => rest.split_once('`').map_or("", |(_, r)| r),
                false => rest,
            };
            let rest = between(rest.to_string(), start, end, words);
            format!("{}{words}{rest}", &message[..a])
        }
        None => message,
    }
}

/// An error of the edits with the flags it names (`` `--line` ``) as the arguments they are in
/// JSON (`` `line` ``): for MCP, and for an entry of a list given with `--from`.
pub fn flags_as_arguments(message: &str) -> String {
    (NAMES_A_FLAG.iter()).fold(message.to_string(), |m, (flag, _)| {
        m.replace(flag, &flag.replace("`--", "`"))
    })
}

/// An error without the flags it names, nor the arguments an entry of a list has instead
/// ([`flags_as_arguments`]), nor commands that are of no use as they stand: for the web UI,
/// where nobody types either.
pub fn flags_in_words(message: &str) -> String {
    let m = (NAMES_A_FLAG.iter()).fold(message.to_string(), |m, (flag, words)| {
        m.replace(flag, words)
            .replace(&flag.replace("`--", "`"), words)
    });
    (SAYS_A_COMMAND.iter()).fold(m, |m, (start, end, words)| between(m, start, end, words))
}

/// The lines of a write's findings counting the references, lists, tables and known gaps out of date
/// among `diags`: one for each code that `check` reports them by, none for a code not there.
pub(crate) fn stale_lines(diags: &[crate::diagnostic::Diagnostic]) -> Vec<String> {
    (STALE.iter())
        .filter_map(|(code, _)| {
            // One that a fix does not mend is no news of a write.
            let mended = |d: &&crate::diagnostic::Diagnostic| {
                d.code == *code
                    && (*code != crate::diagnostic::Code::StaleKnownGap
                        || d.message.contains("`tyr check --fix`"))
            };
            let n = diags.iter().filter(mended).count();
            (n > 0).then(|| stale_line(code.as_str(), n)).flatten()
        })
        .collect()
}

/// The codes that report a text out of date, and what each is of; with them the known gaps that
/// are none any more.
const STALE: [(crate::diagnostic::Code, &str); 4] = [
    (crate::diagnostic::Code::StaleRef, "reference"),
    (crate::diagnostic::Code::StaleQuery, "list"),
    (crate::diagnostic::Code::StaleTable, "table"),
    (crate::diagnostic::Code::StaleKnownGap, "known gap"),
];

/// The line saying that `n` texts are out of date by `code`; none for another code.
fn stale_line(code: &str, n: usize) -> Option<String> {
    let (_, what) = STALE.iter().find(|(c, _)| c.as_str() == code)?;
    let these = match n {
        1 => format!("1 {what} is"),
        n => format!("{n} {what}s are"),
    };
    Some(format!(
        "warning[{code}]: {these} out of date (`tyr check --fix`)"
    ))
}

/// The code and the number of a line of [`stale_lines`].
fn stale_count(line: &str) -> Option<(&str, usize)> {
    let (code, rest) = line.strip_prefix("warning[")?.split_once("]: ")?;
    let n = rest.split_once(' ')?.0.parse().ok()?;
    (rest.ends_with("out of date (`tyr check --fix`)")).then_some((code, n))
}

/// The lines of `after` that are not in `before`: what a write changed in its findings.
/// Fewer texts out of date than before are no news, nor is a link that led nowhere before and
/// stands on another line now.
pub(crate) fn new_findings(before: &[String], after: Vec<String>) -> Vec<String> {
    let broken = format!("[{}]", crate::diagnostic::Code::BrokenLink);
    let start = crate::check::without_the_advice;
    // As many as there were, each once: another link to the same place is news.
    let mut moved: Vec<&str> = (before.iter())
        .filter(|b| b.contains(&broken) && !after.contains(b))
        .map(|b| start(b))
        .collect();
    let mut again = |l: &str| {
        let at = (moved.iter()).position(|b| l.contains(&broken) && *b == start(l));
        at.map(|k| moved.swap_remove(k)).is_some()
    };
    let fewer = |l: &str| {
        stale_count(l).is_some_and(|(code, n)| {
            let was = before.iter().filter_map(|b| stale_count(b));
            was.into_iter().any(|(c, m)| c == code && m >= n)
        })
    };
    (after.into_iter())
        .filter(|l| !before.contains(l) && !fewer(l) && !again(l))
        .collect()
}

/// Split `name=value`.
pub fn split_field(s: &str) -> Result<(String, String)> {
    match s.split_once('=') {
        Some((k, v)) if !k.trim().is_empty() => Ok((k.trim().to_string(), v.to_string())),
        _ => bail!(InvalidInput, "expected name=value, got '{s}'"),
    }
}

/// A `fields` entry with its operation: `name=value`, `name+=value` (add to a multiple
/// field) or `name-=value` (remove from it). A name that ends in `+` or `-` and is a field of
/// `def` as it is stays a plain `name=value`.
pub fn split_field_op(
    def: &crate::model::ItemType,
    s: &str,
) -> Result<(String, crate::model::FieldOp, String)> {
    use crate::model::FieldOp;
    let (name, value) = split_field(s)?;
    if def.field(&name).is_none() {
        if let Some(n) = name.strip_suffix('+') {
            return Ok((n.trim().to_string(), FieldOp::Add, value));
        }
        if let Some(n) = name.strip_suffix('-') {
            return Ok((n.trim().to_string(), FieldOp::Remove, value));
        }
    }
    Ok((name, FieldOp::Set, value))
}

/// Field values: `name=value` strings, or an object `{"name": value}`.
#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
#[allow(dead_code)]
pub(crate) enum FieldsArg {
    Pairs(Vec<String>),
    /// One pair, taken without being offered: most often what was meant by a text.
    #[schemars(skip)]
    Pair(String),
    Object(std::collections::BTreeMap<String, serde_json::Value>),
}

/// One string or a list of them: for an argument that names one thing or several.
#[derive(serde::Deserialize)]
#[serde(untagged)]
enum OneOrMany {
    One(String),
    Many(Vec<String>),
}

/// A text whose first line is a Markdown heading (`### Title`): the title, the text after
/// it (blank lines before it left out) and the heading's level, 1 to 6. `None` for any
/// other text, `#hashtag` and `#!` included.
pub fn heading_and_rest(text: &str) -> Option<(String, String, u8)> {
    let t = text.trim_start_matches(['\n', '\r']);
    let (first, rest) = t.split_once('\n').unwrap_or((t, ""));
    let first = first.trim_end_matches('\r');
    let hashes = first.len() - first.trim_start_matches('#').len();
    let title = first[hashes..].strip_prefix(' ')?.trim();
    ((1..=6).contains(&hashes) && !title.is_empty()).then(|| {
        (
            title.to_string(),
            rest.trim_start_matches(['\n', '\r']).to_string(),
            hashes as u8,
        )
    })
}

/// Read a one-or-several argument as a list; null, as an argument left out, is none.
pub(crate) fn one_or_many<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<String>, D::Error> {
    use serde::Deserialize;
    Ok(match Option::<OneOrMany>::deserialize(d)? {
        None => Vec::new(),
        Some(OneOrMany::One(s)) => vec![s],
        Some(OneOrMany::Many(v)) => v,
    })
}

/// Read a `fields` argument as `name=value` strings.
pub(crate) fn pairs_or_object<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<String>, D::Error> {
    use serde::Deserialize;
    Ok(match FieldsArg::deserialize(d)? {
        FieldsArg::Pairs(p) => p,
        FieldsArg::Pair(p) => vec![p],
        FieldsArg::Object(o) => {
            let mut out = Vec::new();
            for (k, v) in o {
                // A list's values are joined with commas, so none may hold one.
                if let serde_json::Value::Array(a) = &v
                    && let Some(bad) = a
                        .iter()
                        .map(crate::graph::value_text)
                        .find(|t| t.contains(','))
                {
                    return Err(serde::de::Error::custom(format!(
                        "field '{k}': the value '{bad}' holds a comma; give each value on its own"
                    )));
                }
                out.push(match v {
                    serde_json::Value::Null => format!("{k}="),
                    v => format!("{k}={}", crate::graph::value_text(&v)),
                });
            }
            out
        }
    })
}

/// `text` as one word of a command that a hint names: as it is, or quoted. In single quotes
/// only where double ones would let a shell read it (`$`, a quote).
pub fn command_word(text: &str) -> String {
    let plain = |c: char| c.is_alphanumeric() || "/._-+:@%,".contains(c);
    if !text.is_empty() && text.chars().all(plain) {
        text.to_string()
    } else if text.contains(['"', '$', '`', '\\', '!']) {
        format!("'{}'", text.replace('\'', "'\\''"))
    } else {
        format!("\"{text}\"")
    }
}

/// `words` of a command that a hint names, each written by [`command_word`], as its
/// operands: after a `--` when one begins with `-`, which would be read as a flag.
pub fn operands<W: AsRef<str>>(words: &[W]) -> String {
    let flag = |w: &W| w.as_ref().trim_start_matches(['"', '\'']).starts_with('-');
    let all: Vec<&str> = words.iter().map(AsRef::as_ref).collect();
    match words.iter().any(flag) {
        true => format!("-- {}", all.join(" ")),
        false => all.join(" "),
    }
}

/// The command that points the links of `from` to `old`, of `link_type` when given, at another
/// item, `NEW` for the user to fill in.
pub fn point_command(from: &[String], link_type: Option<&str>, old: &str) -> String {
    point_at_command(from, link_type, "NEW", old)
}

/// [`point_command`] with the item the links are to point at.
pub fn point_at_command(from: &[String], link_type: Option<&str>, to: &str, old: &str) -> String {
    let words = from.iter().map(String::as_str).chain(link_type).chain([to]);
    let words: Vec<String> = words.map(command_word).collect();
    let (words, word) = (operands(&words), command_word(old));
    let old = match old.starts_with('-') {
        true => format!("--instead-of={word}"),
        false => format!("--instead-of {word}"),
    };
    // After a `--` nothing is a flag.
    match words.starts_with("-- ") {
        true => format!("tyr link {old} {words}"),
        false => format!("tyr link {words} {old}"),
    }
}

/// The command that gives `from` a link of `link_type` to `to`, one that needs a review where
/// the type is `reviewed`.
pub fn link_command(from: &str, link_type: &str, to: &str, reviewed: bool) -> String {
    let words = operands(&[from, link_type, to].map(command_word));
    match (reviewed, words.starts_with("-- ")) {
        (false, _) => format!("tyr link {words}"),
        (true, false) => format!("tyr link {words} --unreviewed"),
        (true, true) => format!("tyr link --unreviewed {words}"),
    }
}

/// The command that removes the link of `link_type` that `from` has to `to`.
pub fn unlink_command(from: &str, link_type: &str, to: &str) -> String {
    let words = [from, link_type, to].map(command_word);
    format!("tyr unlink {}", operands(&words))
}

#[cfg(test)]
mod cases;
