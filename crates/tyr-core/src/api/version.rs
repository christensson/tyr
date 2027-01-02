//! The project as another version holds it, for `tyr report` to check and count it with
//! the same code as the working tree (ADR 0041): the working tree's files, each file that
//! differs read as that version has it, the model too when it changed. A changed ignore
//! file (`.gitignore`, `.tyrignore`) could change which files are scanned: the version is
//! then written out whole from version control and scanned there.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use self::listed::{Found, Listed};
use self::named::{Judged, NamedVersion};
use super::stamp::ModelStamp;
use super::{External, ExternalState, LoadTiming, Loaded, Snapshot, Workspace, load_externals};
use crate::Result;
use crate::graph::{Cross, Graph};
use crate::model::Model;
use crate::scan::{Keep, Project};
use crate::vcs::across::{Across, Unknown};
use crate::vcs::{FileChange, FileStatus, Mode, Reads, Vcs};

mod listed;
pub mod named;
mod whole;

pub(crate) use whole::{AtVersion, stamp_there, templates_since};

/// A version of the project: its snapshot (`None` when its model does not load there),
/// what names it, and what could not be read as it was.
pub(crate) struct At {
    pub snapshot: Option<Snapshot>,
    /// The model as that version has it, or why it does not load.
    pub model: std::result::Result<ModelStamp, String>,
    pub externals: Vec<ExternalAt>,
    pub notes: Vec<String>,
}

impl At {
    /// `ws` with the project as this version, called `rev`, has it; refused where its model does
    /// not load there. A path given to it is of that version.
    pub fn workspace(self, ws: &Workspace, vcs: &dyn Vcs, rev: &str) -> Result<Workspace> {
        let Some(snap) = self.snapshot else {
            let why = self.model.err().unwrap_or_default();
            crate::bail!(InvalidInput, "the model at {rev} does not load: {why}");
        };
        let mut files = vcs.files_at(rev)?.unwrap_or_default();
        // Those of a submodule too, as far as it is here.
        for (path, commit) in vcs.nested(rev)? {
            let dir = ws.project().model.root.join(&path);
            let git = (crate::store::exists(&dir.join(".git")))
                .then(|| crate::vcs::git_at(&dir))
                .flatten();
            let inside = git.and_then(|git| git.files_at(&commit).ok().flatten());
            let inside = inside.unwrap_or_default().into_iter();
            files.extend(inside.map(|f| format!("{path}/{f}")));
        }
        let mut there = ws.clone();
        there.held = Some(Arc::new(files));
        there.snapshot = Arc::new(snap);
        Ok(there)
    }
}

/// An external project at a version of this one.
pub(crate) struct ExternalAt {
    pub id: String,
    /// Its commit, where it is known.
    pub commit: Option<String>,
    /// Why it is not, and the project is read as it is now.
    pub unknown: Option<String>,
    /// Whether that version rests on it ([`crate::users::rests_on`]): a report names no other.
    pub rests: bool,
    /// The version that version's model names, and what the project read there is against it.
    pub version: Option<NamedVersion>,
}

/// The project of `ws` and its externals as revision `rev` of `vcs` (the project's version
/// control) holds them.
///
/// Compared with the working tree (`beside`), a file that a sparse checkout leaves out is in
/// neither version, so that nothing seems removed there; a note says so where it changed.
pub(crate) fn at(ws: &Workspace, vcs: &dyn Vcs, rev: &str, beside: bool) -> Result<At> {
    read(ws, vcs, rev, beside, None)
}

/// [`at`], to compare with the version `newer`, another than the working tree, read before: also
/// the projects that only that one lists.
pub(crate) fn before(ws: &Workspace, vcs: &dyn Vcs, rev: &str, newer: &Workspace) -> Result<At> {
    read(ws, vcs, rev, false, Some(newer))
}

fn read(
    ws: &Workspace,
    vcs: &dyn Vcs,
    rev: &str,
    beside: bool,
    newer: Option<&Workspace>,
) -> Result<At> {
    let snap = ws.snapshot();
    let mut notes = Vec::new();
    let project = match read_at(&snap.project.model, vcs, rev, beside, &mut notes)? {
        Ok(p) => p,
        Err(why) => {
            return Ok(At {
                snapshot: None,
                model: Err(why),
                externals: Vec::new(),
                notes,
            });
        }
    };
    let model = ModelStamp {
        file: project.model.rel_path(&project.model.model_path),
        sha256: project.model.sha256.clone(),
    };
    let across = Across::new(vcs, &ws.project().model.root);
    let own = ws.project().model.vcs;
    let mut externals = Vec::new();
    let mut commits = Vec::new();
    // By external project, in their order.
    let mut told: Vec<Vec<String>> = Vec::new();
    for e in match beside {
        true => listed_now(ws, &project.model)?,
        false => listed::listed(
            ws,
            vcs,
            (rev, &vcs.show(rev)?.commit.id),
            &project.model,
            newer,
        )?,
    } {
        // The version this version's model names, not the one the model here does.
        let version = named::of(&project.model, &e.id);
        let mut judged = None;
        let mut notes = Vec::new();
        let (state, commit) = match e.found {
            Found::There(w, at) => {
                notes.extend((w.notes.iter()).map(|n| format!("project '{}': {n}", e.id)));
                let loaded = w.loaded();
                judged = version.map(|v| Judged::of(own, v, &loaded.project, Some(&at)));
                (ExternalState::Loaded(loaded), Ok(at))
            }
            Found::Now(l) => {
                let read = external_at(
                    ws,
                    &across,
                    (rev, beside),
                    (&e.id, version),
                    &l.project,
                    &mut notes,
                );
                let (project, commit) = match read {
                    // Nothing here fails for a project that is no business of this one.
                    Err(e) if !lists(&project.model, &l.project.model) => (None, Err(e.message)),
                    read => read?,
                };
                let loaded = match project {
                    Some(project) => {
                        let graph = Arc::new(Graph::new(&project));
                        let project = Arc::new(project);
                        Loaded { project, graph }
                    }
                    None => l,
                };
                let known = commit.as_ref().ok().map(String::as_str);
                judged = version.map(|v| Judged::of(own, v, &loaded.project, known));
                (ExternalState::Loaded(loaded), commit)
            }
            Found::Unheld(l, why) => {
                notes.push(as_it_is_now(&e.id, &why, rev));
                judged = version.map(|v| Judged::of(own, v, &l.project, None));
                (ExternalState::Loaded(l), Err(why))
            }
            Found::Away(why) => {
                let unknown = Err(format!("it is not available ({why})"));
                (ExternalState::Unavailable(why), unknown)
            }
        };
        told.push(notes);
        commits.push(ExternalAt {
            id: e.id.clone(),
            unknown: commit.as_ref().err().cloned(),
            commit: commit.ok(),
            rests: false,
            version: judged.as_ref().map(|j| j.named.clone()),
        });
        externals.push(External {
            id: e.id,
            direct: e.direct,
            location: e.location,
            state,
            version: judged,
        });
    }
    // Said of those this version rests on, never of another customer of a product.
    let model_of = |id: &str| {
        let l = externals.iter().find(|e| e.id == id)?.loaded()?;
        Some(&l.project.model)
    };
    let rests = crate::users::rests_on(&project.model, &model_of);
    for (c, told) in commits.iter_mut().zip(told) {
        c.rests = rests.contains(c.id.as_str());
        if c.rests {
            notes.extend(told);
        }
    }
    // A project taken as it is now is said once: its own note covers the definitions
    // taken from it (ADR 0048).
    crate::model::shared::said_once(&mut notes);
    Ok(At {
        snapshot: Some(snapshot(project, externals)),
        model: Ok(model),
        externals: commits,
        notes,
    })
}

/// The projects to compare with the working tree's at a version whose model is `model`: those
/// loaded here, and what that model lists besides, each as it is now.
fn listed_now(ws: &Workspace, model: &Model) -> Result<Vec<Listed>> {
    let here = ws.snapshot();
    // A project that this version's model lists and that is not loaded for the one here (no
    // longer listed, listed with another place): its links may cover items at this version.
    let loaded = |id: &str| (here.externals.iter()).any(|e| e.id == id && e.loaded().is_some());
    let more = match (model.externals.iter()).all(|x| loaded(&x.id)) {
        true => Vec::new(),
        false => {
            let texts = Default::default();
            load_externals(
                model,
                ws.locations(),
                &texts,
                Keep::Nothing,
                Default::default(),
            )?
        }
    };
    let more: Vec<&External> = more.iter().filter(|e| !loaded(&e.id)).collect();
    let kept = (here.externals.iter()).filter(|e| !more.iter().any(|m| m.id == e.id));
    Ok((kept.chain(more.iter().copied()))
        .map(|e| Listed::now(e.again()))
        .collect())
}

/// Whether `model` lists the project of `other` itself.
fn lists(model: &Model, other: &Model) -> bool {
    (model.externals.iter()).any(|x| other.id.as_deref() == Some(x.id.as_str()))
}

/// A snapshot of `project` and its `externals`, linked.
fn snapshot(project: Project, externals: Vec<External>) -> Snapshot {
    let graph = Arc::new(Graph::new(&project));
    let mut snap = Snapshot {
        project: Arc::new(project),
        graph,
        timing: LoadTiming::default(),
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
    snap
}

/// The note on a project `id` whose version at `rev` is not known.
fn as_it_is_now(id: &str, why: &str, rev: &str) -> String {
    format!("project '{id}': {why}; it is taken as it is now at {rev}")
}

/// An external project as this project's version `rev` has it, with its commit there
/// ([`Across::at`]): in this project's repository, at `rev`; in a repository of its own
/// nested here (a git submodule), at the commit `rev` records for it; elsewhere, at `rev`
/// when its history has the same commit, else at `version`, which the model names at `rev`.
/// Otherwise it is taken as it is now (`None`), with why, and a note says so.
fn external_at(
    ws: &Workspace,
    across: &Across,
    (rev, beside): (&str, bool),
    (id, version): (&str, Option<&str>),
    project: &Project,
    notes: &mut Vec<String>,
) -> Result<(Option<Project>, std::result::Result<String, String>)> {
    let model = &project.model;
    let note = |why: &str, notes: &mut Vec<String>| {
        notes.push(as_it_is_now(id, why, rev));
    };
    let as_now = |why: &str, notes: &mut Vec<String>| {
        note(why, notes);
        (None, Err(why.to_string()))
    };
    let vcs = match crate::vcs::open_external(&ws.project().model, model) {
        Ok(Some(v)) => v,
        Ok(None) => return Ok(as_now("it has no history", notes)),
        Err(e) => return Ok(as_now(&e.message, notes)),
    };
    let at = match across.at(rev, vcs.as_ref(), &model.root, version)? {
        Ok(s) => s.rev,
        Err(Unknown::Unnamed) => {
            let why = format!(
                "it is in another repository that this version does not name \
                 (`tyr report --base REV --project {id}` compares it in its own)"
            );
            note(&why, notes);
            let why = "this project's model names no version of it";
            return Ok((None, Err(why.to_string())));
        }
        Err(Unknown::Named(why)) => {
            note(&format!("it is in another repository, and {why}"), notes);
            return Ok((None, Err(why)));
        }
    };
    let commit = vcs.show(&at)?.commit.id;
    let mut own = Vec::new();
    let read = read_at(model, vcs.as_ref(), &at, beside, &mut own)?;
    notes.extend(own.into_iter().map(|n| match n.contains(LEFT_OUT) {
        true => format!("project '{id}': {n}"),
        false => n,
    }));
    match read {
        Ok(p) => Ok((Some(p), Ok(commit))),
        Err(why) => Ok(as_now(
            &format!("its model does not load there: {why}"),
            notes,
        )),
    }
}

/// The project of `model` as revision `rev` of `vcs` holds it, or why its model does not
/// load there.
pub(crate) fn project_at(
    model: &Model,
    vcs: &dyn Vcs,
    rev: &str,
    notes: &mut Vec<String>,
) -> Result<std::result::Result<Project, String>> {
    read_at(model, vcs, rev, false, notes)
}

/// [`project_at`]; `beside` the working tree, without the files it leaves out ([`at`]).
fn read_at(
    model: &Model,
    vcs: &dyn Vcs,
    rev: &str,
    beside: bool,
    notes: &mut Vec<String>,
) -> Result<std::result::Result<Project, String>> {
    let reads = Reads::new(model, &[]);
    let changes = vcs.changed(rev, None, &reads)?;
    let model_rel = model.rel_path(&model.model_path);
    // A model that takes definitions is read at the version too: they may differ there
    // (ADR 0048).
    let model_text = match changes.iter().any(|c| c.path == model_rel) || !model.taken.is_empty() {
        true => match vcs.read_at(Some(rev), &model_rel)? {
            Some(t) => Some(t),
            None => return Ok(Err(format!("{rev} has no {model_rel}"))),
        },
        false => None,
    };
    let mut at_model = match &model_text {
        Some(t) => match Model::from_str_at(t, &model.root, &model.model_path, vcs, rev) {
            Ok(m) => {
                notes.extend(m.taken_notes.iter().cloned());
                m
            }
            Err(e) => return Ok(Err(e.message)),
        },
        None => model.clone(),
    };
    // The list of that version, never the one here. Beside the working tree, one that it
    // leaves out is in neither.
    let list = changes.iter().find(|c| c.path == crate::known_gaps::FILE);
    let out = beside && list.is_some_and(|c| c.status == FileStatus::LeftOut);
    let there = list.is_some() || model.known_gaps.is_there();
    at_model.known_gaps = match there && !out {
        true => crate::known_gaps::KnownGaps::at(model, vcs, rev)?.into(),
        false => Default::default(),
    };
    if beside {
        notes.extend(left_out(model, &changes, rev).map(|n| n + COMPARE_COMMIT));
    }
    if let Some(what) = other_rules(model, &changes, true) {
        // Between two versions nothing of it is the working tree's: how one was read is no news.
        if beside {
            notes.push(format!(
                "{what} differ at {rev}: it was read whole from version control"
            ));
        }
        let mut without = |root: &std::path::Path| {
            let out = |c: &&FileChange| c.status == FileStatus::LeftOut && reads.scans(&c.path);
            for c in changes.iter().filter(|c| beside && out(c)) {
                crate::store::Scratch::remove(&root.join(&c.path))?;
            }
            Ok(())
        };
        return written_out(model, at_model, vcs, rev, &mut without).map(Ok);
    }
    let paths: Vec<String> = (changes.iter())
        .filter(|c| c.status == FileStatus::LeftOut)
        .map(|c| c.path.clone())
        .collect();
    let nested = reads.nested(paths.iter().map(String::as_str));
    let mut over: HashMap<String, Option<String>> = HashMap::new();
    let mut extra = Vec::new();
    for c in changes {
        crate::stop::here();
        let text = || -> Result<Option<String>> {
            match c.old.as_deref() {
                Some(h) => vcs.read_content(h),
                None => vcs.read_at(Some(rev), &c.path),
            }
        };
        match c.status {
            FileStatus::Added => {
                over.insert(c.path, None);
            }
            FileStatus::Modified => {
                let t = text()?;
                over.insert(c.path, t);
            }
            // Not here to be read over, so it comes beside what is.
            FileStatus::LeftOut if beside || nested.holds(&c.path) => {}
            FileStatus::Deleted | FileStatus::LeftOut => {
                if super::history::in_project(&at_model, &c.path)
                    && let Some(t) = text()?
                {
                    // One that version control does not hold may stand here all the same.
                    if !beside {
                        over.insert(c.path.clone(), None);
                    }
                    extra.push((c.path, t));
                }
            }
        }
    }
    // A file here that the version does not hold, though version control did not name it
    // as added (one it ignores, as `.git/info/exclude` says, and the walk does not): absent
    // there.
    let known = vcs.files_at(rev)?;
    crate::stop::here();
    let nested = nested_for_links(&at_model, vcs, rev)?;
    Ok(Ok(Project::scan_overlaid(
        at_model,
        &over,
        &extra,
        known.as_ref(),
        nested,
    )))
}

/// The repositories nested at `rev`, whose files no link is judged by; asked only where the
/// model has links judged.
fn nested_for_links(model: &Model, vcs: &dyn Vcs, rev: &str) -> Result<Vec<String>> {
    if model.broken_links.is_none() {
        return Ok(Vec::new());
    }
    Ok((vcs.nested(rev)?.into_iter())
        .map(|(path, _)| path)
        .collect())
}

/// The files that differ between two versions of a project.
#[derive(Default)]
pub(super) struct Changes {
    /// All that version control and the project know of.
    pub all: Vec<FileChange>,
    /// Files whose mode alone differs, which hold the same in both.
    pub modes: Vec<String>,
    /// Those the project reads in one of the two.
    pub files: Vec<FileChange>,
    /// The files left out of the work tree that differ from the base, in words.
    pub left_out: Option<String>,
}

impl Changes {
    /// What was not compared, and how to compare it.
    pub fn note(&self) -> Option<String> {
        self.left_out
            .as_ref()
            .map(|n| format!("{n}{COMPARE_COMMIT}"))
    }
}

/// How to compare what a sparse checkout leaves out.
const COMPARE_COMMIT: &str = "; `--head HEAD` compares the last commit";

/// The files of `project` that differ between `base` and `head` (the working tree when
/// `None`). Where the two say otherwise which files are the project's (an ignore file, the
/// model of a directory in it), one that only one of them reads is added or deleted, though
/// it is the same.
pub(super) fn changes(
    project: &Project,
    vcs: &dyn Vcs,
    base: &str,
    head: Option<&str>,
) -> Result<Changes> {
    let model = &project.model;
    let asked = Reads::new(model, &project.known_files).with_modes();
    let (modes, all): (Vec<FileChange>, Vec<FileChange>) =
        (vcs.changed(base, head, &asked)?.into_iter()).partition(|c| c.mode == Mode::Alone);
    let modes = modes.into_iter().map(|c| c.path).collect();
    // Which directories are projects of their own, a version says itself (below).
    let ours = match head {
        None => super::history::in_project,
        Some(_) => super::history::may_be_in_project,
    };
    let mut files: Vec<FileChange> = (all.iter())
        .filter(|c| c.status != FileStatus::LeftOut)
        .filter(|c| ours(model, &c.path))
        .cloned()
        .collect();
    let left_out = left_out(model, &all, base);
    let reads = Reads::new(model, &[]);
    if other_rules(model, &all, head.is_none()).is_some() {
        let held = vcs.files_at(base)?.unwrap_or_default();
        // Beside the working tree, what it leaves out is in neither version.
        let out: HashSet<&str> = (all.iter())
            .filter(|c| c.status == FileStatus::LeftOut && reads.scans(&c.path))
            .map(|c| c.path.as_str())
            .collect();
        let then = read_there(model, vcs, base, &held, &out)?;
        let now = match head {
            Some(h) => {
                let held = vcs.files_at(h)?.unwrap_or_default();
                read_there(model, vcs, h, &held, &HashSet::new())?
            }
            None => read_in(model),
        };
        let known: HashMap<&str, &FileChange> = all.iter().map(|c| (c.path.as_str(), c)).collect();
        files.retain(|c| then.contains(&c.path) || now.contains(&c.path));
        for path in then.symmetric_difference(&now) {
            crate::stop::here();
            let status = match then.contains(path) {
                true => FileStatus::Deleted,
                false => FileStatus::Added,
            };
            // One of a submodule is not this version control's.
            if !held.contains(path) && !known.contains_key(path.as_str()) {
                continue;
            }
            files.retain(|c| c.path != *path);
            files.push(FileChange {
                path: path.clone(),
                status,
                hunks: Vec::new(),
                old: None,
                new: None,
                mode: Mode::Same,
                beside: false,
            });
        }
    } else if let Some(h) = head {
        // The projects in directories as the version has them: the working tree may leave
        // them out.
        let held = vcs.files_at(h)?.unwrap_or_default();
        let nested = reads.nested(held.iter().map(String::as_str));
        files.retain(|c| !nested.holds(&c.path));
    }
    Ok(Changes {
        all,
        modes,
        files,
        left_out,
    })
}

/// The files that a scan of `model` reads in its directory, by their paths.
fn read_in(model: &Model) -> BTreeSet<String> {
    (crate::store::walker(model).build().flatten())
        .filter(|e| e.file_type().is_some_and(|t| t.is_file()))
        .map(|e| model.rel_path(e.path()))
        .filter(|f| model.file_type_for(std::path::Path::new(f)).is_some())
        .collect()
}

/// [`read_in`] for the revision `rev`, whose files are `held`, without those in `out`: by the
/// same walk, over empty files of the same names beside the ignore files as they were.
fn read_there(
    model: &Model,
    vcs: &dyn Vcs,
    rev: &str,
    held: &HashSet<String>,
    out: &HashSet<&str>,
) -> Result<BTreeSet<String>> {
    let reads = Reads::new(model, &[]);
    let dir = crate::store::Scratch::new("tyr-names")?;
    let mut made = HashSet::new();
    for path in held {
        crate::stop::here();
        if out.contains(path.as_str()) || !(reads.rule(path) || reads.scans(path)) {
            continue;
        }
        let text = match crate::vcs::IGNORE_FILES.iter().any(|n| path.ends_with(n)) {
            true => vcs.read_at(Some(rev), path)?.unwrap_or_default(),
            false => String::new(),
        };
        dir.put(path, &text, &mut made)?;
    }
    let mut there = model.clone();
    there.root = dir.path().to_path_buf();
    Ok(read_in(&there))
}

/// The same for the files `files` that a commit changed.
pub(super) fn commit_changes(project: &Project, files: Vec<FileChange>) -> Changes {
    Changes {
        files: (files.iter())
            .filter(|c| super::history::in_project(&project.model, &c.path))
            .cloned()
            .collect(),
        // Those of a commit whose mode alone differs are among the files: `FileChange::mode`.
        modes: Vec::new(),
        all: files,
        left_out: None,
    }
}

/// Whether the files that `changes` names say otherwise what a scan of `model` finds, and
/// which: ignore files, or the models of directories in it, each a project of its own (one
/// that came or went). With `beside`, one of the versions is the working tree.
fn other_rules(model: &Model, changes: &[FileChange], beside: bool) -> Option<&'static str> {
    let reads = Reads::new(model, &[]);
    let ignores = |c: &FileChange| crate::vcs::IGNORE_FILES.iter().any(|n| c.path.ends_with(n));
    // Of a project in a directory that is one still: a model above it that came is found by
    // itself.
    let of_nested = |dir: &str| {
        let mut at = model.root.clone();
        beside
            && !dir.is_empty()
            && dir.split('/').any(|p| {
                at.push(p);
                (crate::model::MODEL_NAMES.iter()).any(|n| crate::store::is_file(&at.join(n)))
            })
    };
    let mut rules = (changes.iter()).filter(|c| {
        // One left out with its whole directory leaves out nothing here.
        let dir = c.path.rsplit_once('/').map_or("", |(d, _)| d);
        reads.rule(&c.path)
            && match c.status {
                FileStatus::LeftOut => crate::store::is_dir(&model.root.join(dir)),
                FileStatus::Modified => ignores(c) && !of_nested(dir),
                _ => !(ignores(c) && of_nested(dir)),
            }
    });
    let first = rules.next()?;
    Some(match ignores(first) || rules.any(ignores) {
        true => "the ignore files",
        false => "the models of its directories",
    })
}

/// What every note of files left out says.
const LEFT_OUT: &str = "left out of this sparse checkout";

/// A note of the files of `model` in `changes` that are left out of the work tree and differ
/// from `base`: a few by name.
fn left_out(model: &Model, changes: &[FileChange], base: &str) -> Option<String> {
    let out = (changes.iter()).filter(|c| c.status == FileStatus::LeftOut);
    let nested = Reads::new(model, &[]).nested(out.map(|c| c.path.as_str()));
    let files: Vec<&str> = (changes.iter())
        .filter(|c| c.left_out() && super::history::in_project(model, &c.path))
        .filter(|c| !nested.holds(&c.path))
        .map(|c| c.path.as_str())
        .collect();
    let (n, some) = (files.len(), files.get(..3).unwrap_or(&files).join(", "));
    let more = if n > 3 { ", …" } else { "" };
    (n > 0).then(|| {
        let (s, verb, are) = match n {
            1 => ("", "differs", "is"),
            _ => ("s", "differ", "are"),
        };
        format!("{n} file{s} {LEFT_OUT} {verb} from {base} and {are} not compared ({some}{more})")
    })
}

/// The project as `rev` has it, written out whole into a directory of its own and scanned
/// there, then given `at_model` (rooted at the project's root, as the version's other
/// parts are named): for a version whose ignore files differ, and for one that is judged in
/// place of the working tree. `fill` is given the root there before it is scanned.
fn written_out(
    model: &Model,
    at_model: Model,
    vcs: &dyn Vcs,
    rev: &str,
    fill: &mut dyn FnMut(&std::path::Path) -> Result<()>,
) -> Result<Project> {
    crate::stop::here();
    let dir = crate::store::Scratch::new("tyr-report")?;
    let root = vcs.export(rev, dir.path())?;
    fill(&root)?;
    crate::stop::here();
    let rel = model.rel_path(&model.model_path);
    let text = (crate::store::read_utf8(&root.join(&rel)).ok().flatten()).unwrap_or_default();
    // Its externals are found from the project's own directory, not the copy's.
    let repositories = crate::model::shared::Repositories::new(vcs);
    let mut sources = crate::model::shared::AtRevision::new(&repositories, rev);
    sources.stands_for = Some((root.clone(), model.root.clone()));
    let there = Model::from_str_with(&text, &root, &root.join(&rel), &sources)?;
    // Kept whole, with the text: the check reads plain keys from it, not from the files
    // here.
    let nested = nested_for_links(&there, vcs, rev)?;
    let mut project = Project::scan_written_out(there, model.root.clone(), nested);
    project.model = at_model;
    Ok(project)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use crate::disk::tests::brake;
    use crate::model::Model;
    use crate::scan::Project;

    fn git(dir: &Path, args: &[&str]) -> String {
        let o = crate::vcs::command_outside_repository("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .current_dir(dir)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", dir.join(".no-global-gitconfig"))
            .output()
            .unwrap();
        assert!(o.status.success(), "git {args:?}");
        String::from_utf8(o.stdout).unwrap().trim().to_string()
    }

    fn edit(root: &Path, file: &str, from: &str, to: &str) {
        let p = root.join(file);
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(text.contains(from), "{file} has no '{from}'");
        std::fs::write(p, text.replacen(from, to, 1)).unwrap();
    }

    /// What a scan found, without the absolute paths: items, documents, files.
    fn seen(p: &Project) -> Vec<String> {
        let mut out: Vec<String> = (p.items.iter())
            .map(|i| {
                format!(
                    "{} {} {}:{}-{} {:?} {} {:?} {:?} {}",
                    i.id,
                    i.item_type,
                    i.file,
                    i.line,
                    i.end_line,
                    i.fields,
                    i.obsolete,
                    i.links,
                    i.title,
                    i.hash()
                )
            })
            .collect();
        out.extend(p.docs.iter().map(|d| format!("doc {}", d.key)));
        out.extend(
            p.diagnostics
                .iter()
                .map(|d| format!("{}:{} {}", d.file, d.line, d.message)),
        );
        out.sort();
        out
    }

    fn checkout(repo: &Path, rev: &str, to: &Path) -> Project {
        let _ = std::fs::remove_dir_all(to);
        git(
            repo.parent().unwrap(),
            &["clone", "-q", repo.to_str().unwrap(), to.to_str().unwrap()],
        );
        git(to, &["checkout", "-q", rev]);
        Project::scan(Model::load(&to.join("tyr-model.yaml")).unwrap())
    }

    /// <tyr-item id="80ffb929-be05-452d-afe8-18bc2ad91aa7" type="unittest">
    /// Base overlay is a scan of the base: the head's files with those that differ read at
    /// the base (added ones left out, removed ones read back, the model at the base) find
    /// what a scan of a checkout of the base finds, also beside a new file git ignores
    /// (`.git/info/exclude`) and the walk reads; with an ignore file changed, the version
    /// written out whole does.
    /// <tyr-link type="verifies" target="c109c155-f76f-40c4-abea-c8192dbf0b78"></tyr-link>
    /// </tyr-item>
    #[test]
    fn base_overlay_is_a_scan_of_the_base() {
        if crate::vcs::command_outside_repository("git")
            .arg("--version")
            .output()
            .is_err()
        {
            eprintln!("git is not installed: skipped");
            return;
        }
        let (tmp, root) = brake();
        let p = root.as_path();
        let sys = "requirements/system/brake.md";
        let sw = "requirements/software/brake-sw.md";
        git(p, &["init", "-q"]);
        git(p, &["add", "-A"]);
        git(p, &["commit", "-qm", "First"]);
        let first = git(p, &["rev-parse", "HEAD"]);

        // Second: a reworded item, a file removed, a new file, a field in the model.
        edit(
            p,
            sys,
            "when the driver presses the brake pedal",
            "within 50 ms of a press",
        );
        let overview = std::fs::read_to_string(p.join("requirements/overview.md")).unwrap();
        std::fs::remove_file(p.join("requirements/overview.md")).unwrap();
        std::fs::write(
            p.join("requirements/extra.md"),
            "# Extra\n\n```xml tyr\n<tyr-item id=\"0b4d1c52-8f0e-4c7a-9d36-2a5be0f0c111\" type=\"sys_req\" asil=\"A\">\n```\n\n### Extra\n\nThe controller shall log.\n\n```xml tyr\n</tyr-item>\n```\n",
        )
        .unwrap();
        edit(p, "tyr-model.yaml", "vcs: git", "vcs: git\n# a comment");
        git(p, &["add", "-A"]);
        git(p, &["commit", "-qm", "Second"]);

        // Not committed: another edit, the removed file back under a new name.
        edit(
            p,
            sw,
            "Pedal to actuator latency",
            "Pedal to actuator delay",
        );
        std::fs::write(p.join("requirements/again.md"), &overview).unwrap();

        let head = Model::load(&p.join("tyr-model.yaml")).unwrap();
        let vcs = crate::vcs::open(&head, p).unwrap();
        let other = tmp.path().join("checkout");
        for rev in [first.as_str(), "HEAD"] {
            let mut notes = Vec::new();
            let at = super::project_at(&head, &*vcs, rev, &mut notes)
                .unwrap()
                .unwrap();
            assert_eq!(seen(&at), seen(&checkout(p, rev, &other)), "at {rev}");
            assert!(notes.is_empty(), "{notes:?}");
        }

        // A new file that git ignores by `.git/info/exclude`, which the walk does not
        // read: absent at the base all the same.
        std::fs::write(p.join(".git/info/exclude"), "requirements/excluded.md\n").unwrap();
        std::fs::write(p.join("requirements/excluded.md"), &overview).unwrap();
        let mut notes = Vec::new();
        let at = super::project_at(&head, &*vcs, "HEAD", &mut notes)
            .unwrap()
            .unwrap();
        assert_eq!(seen(&at), seen(&checkout(p, "HEAD", &other)), "excluded");
        std::fs::remove_file(p.join("requirements/excluded.md")).unwrap();

        // An ignore file changed since: the version is written out whole.
        std::fs::write(p.join(".gitignore"), "requirements/extra.md\n").unwrap();
        git(p, &["add", ".gitignore"]);
        git(p, &["commit", "-qm", "Third"]);
        let mut notes = Vec::new();
        let at = super::read_at(&head, &*vcs, &first, true, &mut notes)
            .unwrap()
            .unwrap();
        assert_eq!(seen(&at), seen(&checkout(p, &first, &other)));
        assert!(notes[0].contains("the ignore files differ"), "{notes:?}");
    }
}
