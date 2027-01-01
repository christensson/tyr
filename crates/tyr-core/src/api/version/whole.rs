//! A version of the project judged in place of the working tree (`tyr events --head`, `tyr
//! report --head`): the workspace with that version's items and model, and those of its
//! external projects (ADR 0059). Everything is read from version control, written out as a
//! checkout has it: the working tree may hide what differs (a file git was told to take as
//! unchanged, a sparse checkout, a model added in a directory). What cannot be read as it was
//! is refused, or for another project named: never taken for that version in silence.

use std::collections::{BTreeSet, HashSet};
use std::path::Path;
use std::sync::Arc;

use super::{Loaded, snapshot};
use crate::api::report::{ExternalVersion, VersionInfo};
use crate::api::stamp::{self, ModelStamp, Stamp};
use crate::api::{External, ExternalState, Workspace, load_externals};
use crate::graph::Graph;
use crate::model::{ExternalDecl, Model};
use crate::scan::{Keep, Project};
use crate::vcs::across::{Across, Unknown};
use crate::vcs::{Revision, Vcs};
use crate::{Result, bail};

/// The project of a workspace as a version of it has it.
pub(crate) struct AtVersion {
    /// The workspace, its snapshot that version.
    pub ws: Workspace,
    /// The version: as it was given, its commit, its model, every external project read. For a
    /// reader: [`AtVersion::info`].
    pub info: VersionInfo,
    /// What could not be read as it was, and how it was taken, with the external project it is
    /// of ([`AtVersion::notes`]).
    notes: Vec<(Option<String>, String)>,
    /// The external projects the version rests on ([`crate::users::rests_on`]).
    rests: BTreeSet<String>,
    /// The external projects, in the order of the snapshot's.
    externals: Vec<Other>,
    /// The project as it is now.
    now: Workspace,
}

/// An external project at the version.
struct Other {
    id: String,
    /// The commit it was read at; `None`: as it is now, or not at all.
    commit: Option<String>,
    /// Why there is no commit.
    unknown: Option<String>,
    /// The project as it is now, for the histories of its files.
    now: Option<Arc<Project>>,
}

/// A project read whole at a commit.
struct Whole {
    project: Project,
    /// Its files, those of the submodules included.
    files: HashSet<String>,
    /// What it says of parts that are not here.
    notes: Vec<String>,
}

/// What the note of a submodule that is not here says.
const NOT_HERE: &str = "is not checked out: what it held is not known";

impl AtVersion {
    /// The project of `ws` and its externals as revision `rev` holds them. Refused without
    /// version control, for a revision that is not there, and where a part of the project
    /// cannot be read there, or its model does not load.
    pub fn read(ws: &Workspace, rev: &str) -> Result<AtVersion> {
        let vcs = ws.vcs()?;
        // A branch may move while this runs: from here on, the commit.
        let commit = vcs.show(rev)?.commit.id;
        let now = ws.project();
        let whole = match read_whole(&now.model, &*vcs, &commit)? {
            Ok(w) => w,
            Err(NotWhole::Model(why)) => {
                bail!(InvalidInput, "the model at {rev} does not load: {why}")
            }
            Err(NotWhole::Part(what)) => bail!(
                InvalidInput,
                "{rev} cannot be judged from here, since not all of it can be read: {what}. \
                 Check it out in a directory of its own, and judge it there"
            ),
        };
        let Whole {
            project,
            files,
            mut notes,
        } = whole;
        notes.extend(templates_since(&project.model, &*vcs, &commit, rev));
        let mut notes: Vec<(Option<String>, String)> =
            notes.into_iter().map(|n| (None, n)).collect();

        let across = Across::new(&*vcs, &now.model.root);
        let mut others = Vec::new();
        let mut externals = Vec::new();
        for e in externals_of(ws, &project.model)? {
            let version = super::named::of(&project.model, &e.id);
            let mut other = Other {
                id: e.id.clone(),
                commit: None,
                unknown: None,
                now: e.loaded().map(|l| l.project.clone()),
            };
            let mut judged = None;
            let state = match e.state {
                ExternalState::Loaded(now) => {
                    let read = match external_at(ws, &across, &commit, version, &now.project) {
                        // Nothing here fails for a project that is no business of this one.
                        Err(e) if !super::lists(&project.model, &now.project.model) => {
                            Err(e.message)
                        }
                        read => read?,
                    };
                    let loaded = match read {
                        Ok((w, at)) => {
                            other.commit = Some(at);
                            let own = |n: &String| {
                                (Some(e.id.clone()), format!("project '{}': {n}", e.id))
                            };
                            notes.extend(w.notes.iter().map(own));
                            Loaded {
                                graph: Arc::new(Graph::new(&w.project)),
                                project: Arc::new(w.project),
                            }
                        }
                        Err(why) => {
                            let note = format!(
                                "project '{}': {why}; it is taken as it is now at {rev}",
                                e.id
                            );
                            notes.push((Some(e.id.clone()), note));
                            other.unknown = Some(why);
                            now
                        }
                    };
                    judged = version.map(|v| {
                        let own = ws.project().model.vcs;
                        super::Judged::of(own, v, &loaded.project, other.commit.as_deref())
                    });
                    ExternalState::Loaded(loaded)
                }
                ExternalState::Unavailable(why) => {
                    other.unknown = Some(format!("it is not available here ({why})"));
                    ExternalState::Unavailable(why)
                }
            };
            others.push((other, judged.as_ref().map(|j| j.named.clone())));
            externals.push(External {
                id: e.id,
                direct: e.direct,
                location: e.location,
                state,
                version: judged,
            });
        }
        let model_of = |id: &str| {
            let l = externals.iter().find(|e| e.id == id)?.loaded()?;
            Some(&l.project.model)
        };
        let rests = (crate::users::rests_on(&project.model, &model_of).into_iter())
            .map(str::to_string)
            .collect();
        let info = VersionInfo {
            rev: rev.to_string(),
            commit: Some(commit),
            model: Some(ModelStamp {
                file: project.model.rel_path(&project.model.model_path),
                sha256: project.model.sha256.clone(),
            }),
            externals: (others.iter())
                .map(|(o, version)| ExternalVersion {
                    id: o.id.clone(),
                    commit: o.commit.clone(),
                    version: version.clone(),
                })
                .collect(),
        };
        let mut now = ws.clone();
        now.held = Some(Arc::new(files));
        let mut there = now.clone();
        there.snapshot = Arc::new(snapshot(project, externals));
        Ok(AtVersion {
            ws: there,
            info,
            notes,
            rests,
            externals: others.into_iter().map(|(o, _)| o).collect(),
            now,
        })
    }

    /// The project of `model` (as it is now) as commit `commit` holds it, or why it cannot be
    /// read whole there.
    pub fn project(
        model: &Model,
        vcs: &dyn Vcs,
        commit: &str,
    ) -> Result<std::result::Result<Project, String>> {
        Ok(read_whole(model, vcs, commit)?
            .map(|w| w.project)
            .map_err(NotWhole::words))
    }

    /// The commit judged.
    pub fn commit(&self) -> &str {
        self.info.commit.as_deref().unwrap_or_default()
    }

    /// The version for a reader: of its external projects those it rests on, and the projects
    /// `judged`, whose items a run was judged by.
    pub fn info(&self, judged: &BTreeSet<String>) -> VersionInfo {
        let mut info = self.info.clone();
        (info.externals).retain(|e| self.rests.contains(&e.id) || judged.contains(&e.id));
        info
    }

    /// What could not be read as it was, of the project and of those [`AtVersion::info`] names.
    pub fn notes(&self, judged: &BTreeSet<String>) -> Vec<String> {
        let mut notes: Vec<String> = (self.notes.iter())
            .filter(|(of, _)| {
                (of.as_ref()).is_none_or(|id| self.rests.contains(id) || judged.contains(id))
            })
            .map(|(_, n)| n.clone())
            .collect();
        crate::model::shared::said_once(&mut notes);
        notes
    }

    /// The notes of submodules that are not here: what they hold there is not known.
    pub fn not_here(&self, judged: &BTreeSet<String>) -> impl Iterator<Item = String> {
        (self.notes(judged).into_iter()).filter(|n| n.contains(NOT_HERE))
    }

    /// The project as it is now, whose version control says what is where; a path given to it
    /// is of the version.
    pub fn now(&self) -> &Workspace {
        &self.now
    }

    /// External project `k` of the world (the opened one is 0).
    fn external(&self, k: usize) -> Option<&Other> {
        self.externals.get(k.checked_sub(1)?)
    }

    /// The commit of external project `k` of the world there, or why it is not known.
    pub fn external_commit(&self, k: usize) -> std::result::Result<&str, String> {
        let e = self.external(k).ok_or("it is not available")?;
        (e.commit.as_deref()).ok_or_else(|| {
            let why = e.unknown.as_deref().unwrap_or_default();
            format!("not known at {}: {why}", self.info.rev)
        })
    }

    /// Why external project `k` of the world is read as it is now, or not at all.
    pub fn unknown(&self, k: usize) -> Option<&str> {
        self.external(k)?.unknown.as_deref()
    }

    /// The model of project `k` of the world as it is now: the one version control is asked
    /// with ([`super::project_at`]).
    pub fn model_now(&self, k: usize) -> Option<&Model> {
        match k {
            0 => Some(&self.now.project().model),
            _ => Some(&self.external(k)?.now.as_ref()?.model),
        }
    }

    /// The stamp a checkout of the version gives: its commit without changes, and each
    /// external project at its commit there, or as it is now with why.
    pub fn stamp(&self, judged: &BTreeSet<String>) -> Result<Stamp> {
        let of = |id: &str| {
            let e = self.externals.iter().find(|x| x.id == id)?;
            Some((e.commit.as_deref(), e.unknown.as_deref()))
        };
        stamp_there(&self.ws, judged, (&self.info.rev, self.commit()), &of)
    }
}

/// The commit of an external project at a version, or why it is not known.
type CommitOrWhy<'a> = (Option<&'a str>, Option<&'a str>);

/// The stamp a checkout of the version `rev`, the commit `commit`, gives, whose project `there`
/// has, with the projects `also` ([`stamp::stamp_with`]); `of` an external project its commit at
/// that version, or why it is not known.
pub(crate) fn stamp_there<'a>(
    there: &Workspace,
    also: &BTreeSet<String>,
    (rev, commit): (&str, &str),
    of: &dyn Fn(&str) -> Option<CommitOrWhy<'a>>,
) -> Result<Stamp> {
    let clean = |commit: Option<&str>| {
        Some(Revision {
            commit: commit.map(str::to_string),
            dirty: false,
            left_out: 0,
        })
    };
    let mut s = stamp::stamp_with(there, also)?;
    s.vcs = clean(Some(commit));
    s.problem = None;
    for e in &mut s.externals {
        // One that is not available says so itself.
        let Some((commit, unknown)) = of(&e.id).filter(|_| e.model.is_some()) else {
            continue;
        };
        if let Some(why) = unknown {
            e.problem = Some(format!(
                "taken as it is now, its version at {rev} is not known: {why}"
            ));
        } else {
            e.vcs = clean(commit);
            e.problem = None;
        }
    }
    Ok(s)
}

/// Why a project cannot be read whole at a commit.
enum NotWhole {
    /// Its model does not load there: why.
    Model(String),
    /// A part of it is not to be had: what.
    Part(String),
}

impl NotWhole {
    fn words(self) -> String {
        match self {
            NotWhole::Model(why) => format!("its model does not load there: {why}"),
            NotWhole::Part(what) => format!("not all of it can be read there: {what}"),
        }
    }
}

/// The project of `model`, the one here now, as commit `commit` of `vcs` holds it: written out,
/// its submodules at the commits recorded, and read there.
fn read_whole(
    model: &Model,
    vcs: &dyn Vcs,
    commit: &str,
) -> Result<std::result::Result<Whole, NotWhole>> {
    let rel = model.rel_path(&model.model_path);
    let Some(text) = vcs.read_at(Some(commit), &rel)? else {
        let short = commit.get(..12).unwrap_or(commit);
        return Ok(Err(NotWhole::Model(format!("{short} has no {rel}"))));
    };
    let mut at_model = match Model::from_str_at(&text, &model.root, &model.model_path, vcs, commit)
    {
        Ok(m) => m,
        Err(e) => return Ok(Err(NotWhole::Model(e.message))),
    };
    let mut notes = at_model.taken_notes.clone();
    let mut files = vcs.files_at(commit)?.unwrap_or_default();
    if files.contains(crate::known_gaps::FILE) {
        at_model.known_gaps = crate::known_gaps::KnownGaps::at(&at_model, vcs, commit)?.into();
    }
    let mut missing = None;
    let known = at_model.clone();
    let project = super::written_out(model, at_model, vcs, commit, &mut |root| {
        missing = submodules(&known, vcs, commit, "", root, (&mut files, &mut notes))?;
        if missing.is_none() {
            missing = kept_elsewhere(&known, &files, root);
        }
        Ok(())
    })?;
    Ok(match missing {
        Some(what) => Err(NotWhole::Part(what)),
        None => Ok(Whole {
            project,
            files,
            notes,
        }),
    })
}

/// Write the repositories nested in the directory `under` of the project of `model` (git
/// submodules), at the commits `commit` records for them, into `root`, and add their files;
/// theirs in turn too. The first one whose commit is not to be had, in words. A note names one
/// that is not checked out, as a checkout without it lacks its items too.
fn submodules(
    model: &Model,
    vcs: &dyn Vcs,
    commit: &str,
    under: &str,
    root: &Path,
    (files, notes): (&mut HashSet<String>, &mut Vec<String>),
) -> Result<Option<String>> {
    for (path, at) in vcs.nested(commit)? {
        crate::stop::here();
        let path = format!("{under}{path}");
        let dir = model.root.join(&path);
        let git = (crate::store::exists(&dir.join(".git")))
            .then(|| crate::vcs::git_at(&dir))
            .flatten();
        let Some(git) = git else {
            // An external project there is not available, which is said of it.
            let external = |e: &ExternalDecl| {
                (e.path.as_deref()).is_some_and(|p| Path::new(p).starts_with(&path))
            };
            if !model.externals.iter().any(external) {
                notes.push(format!("the submodule '{path}' {NOT_HERE}"));
            }
            continue;
        };
        let to = root.join(&path);
        let short = at.get(..12).unwrap_or(&at);
        let written = crate::store::Scratch::dir(&to).is_ok() && git.export(&at, &to).is_ok();
        let Some(inside) = written.then(|| git.files_at(&at).ok().flatten()).flatten() else {
            return Ok(Some(format!(
                "the submodule '{path}' has no commit {short}, which is recorded there"
            )));
        };
        let lead = format!("{path}/");
        files.extend(inside.iter().map(|f| format!("{lead}{f}")));
        let deeper = submodules(model, &*git, &at, &lead, root, (files, notes))?;
        if deeper.is_some() {
            return Ok(deeper);
        }
    }
    Ok(None)
}

/// The first of `files`, written out at `root`, that the project of `model` reads and that
/// version control holds a stand-in of: a pointer of Git LFS, or an encrypted file.
fn kept_elsewhere(model: &Model, files: &HashSet<String>, root: &Path) -> Option<String> {
    let mut read: Vec<&String> = (files.iter())
        .filter(|f| model.file_type_for(&model.root.join(f)).is_some())
        .collect();
    read.sort();
    let mut buf = Vec::new();
    read.into_iter()
        .find(|f| {
            crate::stop::here();
            crate::store::read_head(&root.join(f), 64, &mut buf).is_ok()
                && (buf.starts_with(b"version https://git-lfs.github.com/")
                    || buf.starts_with(b"\0GITCRYPT"))
        })
        .map(|f| format!("version control holds no text of {f}"))
}

/// What is judged by a template of `model` that was another at `commit`: an unfilled one is
/// looked for as it is now.
pub(crate) fn templates_since(
    model: &Model,
    vcs: &dyn Vcs,
    commit: &str,
    rev: &str,
) -> Vec<String> {
    let templates: BTreeSet<String> = (model.items.iter())
        .filter_map(|i| i.template.as_deref())
        .map(|t| model.rel_path(t))
        .collect();
    let lines = |s: Option<String>| s.map(|s| s.replace("\r\n", "\n"));
    (templates.into_iter())
        .filter(|t| {
            let now = crate::store::read_string(&model.root.join(t)).ok();
            let then = vcs.read_at(Some(commit), t).ok().flatten();
            lines(now) != lines(then)
        })
        .map(|t| {
            format!(
                "the template {t} was another at {rev}: whether an item's text is its \
                 placeholder is judged by the one here now"
            )
        })
        .collect()
}

/// The external projects that `model`, the version's, lists, and theirs, as they are now where
/// that model says they are: those loaded already, unless it lists others or other places.
fn externals_of(ws: &Workspace, model: &Model) -> Result<Vec<External>> {
    let here = &ws.snapshot().externals;
    let mut same = here.iter().filter(|e| e.direct).count() == model.externals.len();
    for x in &model.externals {
        let at = crate::resolver::locate(&model.root, &model.root, x, ws.locations())?;
        same &= (here.iter()).any(|e| e.direct && e.id == x.id && e.location == at);
    }
    match same {
        true => Ok(here.iter().map(External::again).collect()),
        false => load_externals(
            model,
            ws.locations(),
            &Default::default(),
            Keep::Nothing,
            Default::default(),
        ),
    }
}

/// External project `project` at the version that stood for it at commit `commit` of this one
/// ([`Across::at`]), whose model names `version` there, and its commit; or why that is not
/// known.
fn external_at(
    ws: &Workspace,
    across: &Across,
    commit: &str,
    version: Option<&str>,
    project: &Project,
) -> Result<std::result::Result<(Whole, String), String>> {
    let model = &project.model;
    let vcs = match crate::vcs::open_external(&ws.project().model, model) {
        Ok(Some(v)) => v,
        Ok(None) => return Ok(Err("it has no version control".into())),
        Err(e) => return Ok(Err(e.message)),
    };
    let rev = match across.at(commit, &*vcs, &model.root, version)? {
        Ok(s) => s.rev,
        Err(Unknown::Unnamed) => {
            return Ok(Err(
                "it is in another repository, and the model there names no `version` of it".into(),
            ));
        }
        Err(Unknown::Named(why)) => {
            return Ok(Err(format!("it is in another repository, and {why}")));
        }
    };
    let Ok(at) = vcs.show(&rev) else {
        let short = rev.get(..12).unwrap_or(&rev);
        return Ok(Err(format!("the copy here has no commit {short}")));
    };
    let at = at.commit.id;
    Ok(match read_whole(model, &*vcs, &at)? {
        Ok(w) => Ok((w, at)),
        Err(why) => Err(why.words()),
    })
}
