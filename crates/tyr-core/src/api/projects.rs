//! `tyr projects`: the opened project, the external projects it may link into and where
//! each was found; and the files that say where projects are (see [`crate::resolver`]).

mod opener;

pub use opener::{Entry, Opener, not_listed};

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::version::named::{self, CopyIs, NamedVersion};
use super::{ExternalState, Workspace};
use crate::model::{Model, is_project_id};
use crate::resolver::{self, Locations, PROJECTS_FILE, Registry};
use crate::shell::Word;
use crate::store::shown_dir;
use crate::vcs::{Revision, VcsKind};
use crate::{Result, bail, words};

#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectsArgs {
    /// Also list known projects this one does not use.
    #[serde(default)]
    pub all: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    /// The opened project.
    This,
    /// Declared under `externals` in the opened project's model.
    External,
    /// Declared only by one of the externals.
    Indirect,
    /// Known to a location file, not used by this project.
    Registered,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct ProjectInfo {
    /// The project id; missing when the opened project's model has none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub role: Role,
    /// Whether the project was found and read.
    pub available: bool,
    /// Its directory, when a source names one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Where the directory was learnt: a file, "model path", or "given for this run".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub items: Option<usize>,
    /// Why it is not available.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    /// Where to get a copy, as the model that lists it says (`url:`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// The opened project cannot be read without it: what is taken from it, such as
    /// `field types verdict`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub takes: Option<String>,
    /// The opened project's model marks it `readonly: true`: tyr does not change it from
    /// there, only in its own directory.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub readonly: bool,
    /// For one found by the `path:` of a model: where the user's file has it recorded, when that
    /// is another directory, which is not used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_used: Option<Recorded>,
    /// With version control: the last commit of the copy found, and whether its files differ
    /// from it. Left out when it cannot be read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vcs: Option<Revision>,
    /// That commit as people name it: its tag, else the nearest tag before it with the
    /// distance (`v1.0-3-g0427f7fd`), else its short id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub describe: Option<String>,
    /// The version of it the opened project's model names (`version:`), and what the copy
    /// found is against it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wants: Option<Wants>,
}

/// Where a location file has a project recorded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct Recorded {
    /// The project's directory.
    pub path: String,
    /// The location file.
    pub file: String,
}

impl Recorded {
    fn passed_over(id: &str, used: Option<&resolver::Located>, l: &Locations) -> Option<Recorded> {
        let (path, file) = resolver::passed_over(id, used?, l)?;
        Some(Recorded {
            path: crate::store::shown_dir(&path),
            file: crate::store::shown_dir(&file),
        })
    }
}

/// The command that records project `id` at `path` for the checkout in `here`, which comes
/// before the `path:` of its model; `force` where its file has another entry. It names `here`:
/// run elsewhere it would write its file there.
fn record_local(here: &Path, id: &str, path: &str, force: bool) -> Word {
    let force = if force { " --force" } else { "" };
    let path = dir_word(Path::new(path));
    in_own_directory(
        here,
        &words!("projects add --local{} {} {}", force, id, path),
    )
}

/// The version of a project that the opened one's model names.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
#[serde(untagged)]
pub enum Wants {
    /// Of a copy that was read: compared.
    Compared(NamedVersion),
    /// Of a project that was not: only its name.
    Name { name: String },
}

impl Wants {
    /// `wants v2.0`, and how the copy, which is at `commit` without changes, differs where it
    /// does ([`NamedVersion::words`]).
    fn words(&self, commit: Option<&str>) -> String {
        match self {
            Wants::Name { name } => format!("wants {name}"),
            Wants::Compared(v) => match v.copy {
                CopyIs::Same if v.is_at(commit) => format!("wants {}", v.name),
                CopyIs::Same => format!("wants {}, whose items this copy has", v.name),
                CopyIs::Differs => format!("wants {}, which this copy is not", v.name),
                CopyIs::Lacks => format!("wants {}, which this copy does not have", v.name),
                CopyIs::NotCompared => format!("wants {} (not compared)", v.name),
            },
        }
    }
}

impl ProjectInfo {
    fn new(id: Option<String>, role: Role) -> ProjectInfo {
        ProjectInfo {
            id,
            name: None,
            role,
            available: false,
            path: None,
            source: None,
            items: None,
            problem: None,
            url: None,
            takes: None,
            readonly: false,
            not_used: None,
            vcs: None,
            describe: None,
            wants: None,
        }
    }

    /// That another directory is recorded for it and not used, and the command that has it used.
    /// `here` is the directory of the project that uses it.
    pub fn not_used_words(&self, here: &str) -> Option<String> {
        let (r, id) = (self.not_used.as_ref()?, self.id.as_deref()?);
        let command = record_local(Path::new(here), id, &r.path, false);
        Some(crate::hint!(
            "{} is recorded in {} but not used, since the `path:` in the model comes first; \
             to use it here: `{}`",
            r.path,
            r.file,
            command
        ))
    }

    /// Which version of the project the copy is: `at v1.0 (0427f7fd), uncommitted changes`.
    pub fn version(&self) -> Option<String> {
        let vcs = self.vcs.as_ref()?;
        let commit = vcs.commit.as_deref()?;
        let short = &commit[..commit.len().min(8)];
        let name = self.describe.as_deref().unwrap_or(short);
        // A name that ends in the commit says it already (a tag may hold `-g` itself).
        let id = name.rsplit_once("-g").map_or(name, |(_, id)| id);
        let at = match id.len() >= short.len() && commit.starts_with(id) {
            true => format!("at {name}"),
            false => format!("at {name} ({short})"),
        };
        Some(match vcs.dirty {
            true => format!("{at}, uncommitted changes"),
            false => at,
        })
    }

    /// The version of it that the opened project needs, and how the copy differs from it.
    pub fn wanted(&self) -> Option<String> {
        let at = self.vcs.as_ref().and_then(Revision::unchanged);
        Some(self.wants.as_ref()?.words(at))
    }

    /// With the version of the copy at the root of `model`, seen from a project that uses
    /// `own` and found tags there in `files`.
    fn at(self, own: Option<VcsKind>, model: &Model, files: &[String]) -> ProjectInfo {
        let vcs = super::stamp::revision(own, model, files).ok().flatten();
        self.with(vcs, own, model)
    }

    /// With the version `vcs` of the copy at the root of `model`, and its name.
    fn with(mut self, vcs: Option<Revision>, own: Option<VcsKind>, model: &Model) -> ProjectInfo {
        self.vcs = vcs;
        if self.vcs.as_ref().is_some_and(|v| v.commit.is_some()) {
            self.describe = (crate::vcs::open_in(own, model).ok().flatten())
                .and_then(|v| v.describe().ok().flatten());
        }
        self
    }
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct ProjectsResult {
    pub projects: Vec<ProjectInfo>,
}

pub fn run(ws: &Workspace, args: &ProjectsArgs) -> Result<ProjectsResult> {
    let snap = ws.snapshot();
    let model = &snap.project.model;
    let own = model.vcs.or(ws.home_vcs);
    let this = ProjectInfo {
        name: model.name.clone(),
        available: true,
        path: Some(model.root.display().to_string()),
        items: Some(snap.project.items.len()),
        ..ProjectInfo::new(model.id.clone(), Role::This)
    };
    let mut projects = vec![this.at(ws.home_vcs, model, &ws.project().known_files)];
    let loaded = || snap.externals.iter().filter_map(|e| e.loaded());
    let url = |id: &str| {
        (std::iter::once(model).chain(loaded().map(|l| &l.project.model)))
            .flat_map(|m| &m.externals)
            .filter(|d| d.id == id)
            .find_map(|d| d.url.clone())
    };
    for e in &snap.externals {
        let (loaded, problem) = match &e.state {
            ExternalState::Loaded(l) => (Some(l), None),
            ExternalState::Unavailable(why) => (None, Some(why.clone())),
        };
        let role = match e.direct {
            true => Role::External,
            false => Role::Indirect,
        };
        let info = ProjectInfo {
            name: loaded.and_then(|l| l.project.model.name.clone()),
            available: loaded.is_some(),
            path: e.location.as_ref().map(|l| l.path.display().to_string()),
            source: e.location.as_ref().map(|l| l.source.describe()),
            items: loaded.map(|l| l.project.items.len()),
            problem,
            readonly: model.readonly_external(&e.id),
            not_used: Recorded::passed_over(&e.id, e.location.as_ref(), ws.locations()),
            url: url(&e.id),
            wants: match &e.version {
                Some(j) => Some(Wants::Compared(j.named.clone())),
                None => named::of(model, &e.id).map(|v| Wants::Name { name: v.into() }),
            },
            ..ProjectInfo::new(Some(e.id.clone()), role)
        };
        projects.push(match loaded {
            Some(l) => {
                let (m, named) = (&l.project.model, e.version.is_some());
                let files = &l.project.known_files;
                let vcs = super::stamp::external_revision(ws, own, m, files, named);
                info.with(vcs.ok().flatten(), own, m)
            }
            None => info,
        });
    }
    if args.all {
        add_registered(&mut projects, &model.root, ws.locations(), own)?;
    }
    Ok(ProjectsResult { projects })
}

/// The projects the location files know that are not among `projects`, seen from the project
/// in `root` that uses `own`.
fn add_registered(
    projects: &mut Vec<ProjectInfo>,
    root: &Path,
    locations: &Locations,
    own: Option<VcsKind>,
) -> Result<()> {
    let mut files = resolver::local_files(root);
    if let Some(u) = &locations.user_registry
        && !files.contains(u)
    {
        files.push(u.clone());
    }
    for f in files {
        let reg = Registry::load(&f)?;
        for id in reg.projects.keys() {
            if projects
                .iter()
                .any(|p| p.id.as_deref() == Some(id.as_str()))
            {
                continue;
            }
            let path = reg.get(id).unwrap_or_default();
            let found = resolver::model_at(&path, id);
            projects.push(read(
                ProjectInfo {
                    path: Some(path.display().to_string()),
                    source: Some(f.display().to_string()),
                    ..ProjectInfo::new(Some(id.clone()), Role::Registered)
                },
                &found,
                own,
            ));
        }
    }
    Ok(())
}

/// `info` with what reading its model gave, its items not counted.
fn read(
    info: ProjectInfo,
    found: &std::result::Result<Model, String>,
    own: Option<VcsKind>,
) -> ProjectInfo {
    match found {
        Ok(m) => ProjectInfo {
            name: m.name.clone(),
            available: true,
            ..info
        }
        .at(own, m, &[]),
        Err(why) => ProjectInfo {
            problem: Some(why.clone()),
            ..info
        },
    }
}

/// What is wrong with a project whose only fault is that others are missing.
const NEEDS_OTHERS: &str = "not read until the projects it needs are found";

/// [`run`] for the project at or above `dir`, which could not be opened since `why`: where
/// the only fault is that projects it takes definitions from are missing, each project with
/// its place all the same, since where they are needs no definitions; else `why`.
pub fn without_the_needed(
    dir: &Path,
    locations: &Locations,
    args: &ProjectsArgs,
    why: crate::Error,
) -> Result<ProjectsResult> {
    if why.kind != crate::ErrorKind::Unavailable {
        return Err(why);
    }
    let file = Model::find_plain(dir)?;
    let text = crate::store::read_string(&file)?;
    let Some(model) = crate::model::shared::as_written(&text) else {
        return Err(why);
    };
    let root = file.parent().map(Path::to_path_buf).unwrap_or_default();
    let mut projects = vec![ProjectInfo {
        name: model.name,
        path: Some(root.display().to_string()),
        problem: Some(NEEDS_OTHERS.to_string()),
        ..ProjectInfo::new(model.id.clone(), Role::This)
    }];
    let readonly: Vec<&str> = (model.externals.iter().filter(|e| e.readonly))
        .map(|e| e.id.as_str())
        .collect();
    // As opening it goes: its externals, then theirs, each once.
    let mut queue: std::collections::VecDeque<_> = (model.externals.iter())
        .map(|d| (root.clone(), d.clone(), Role::External))
        .collect();
    while let Some((declaring, decl, role)) = queue.pop_front() {
        let id = Some(decl.id.as_str());
        if projects.iter().any(|p| p.id.as_deref() == id) {
            continue;
        }
        let info = ProjectInfo {
            readonly: readonly.contains(&decl.id.as_str()),
            url: decl.url.clone(),
            wants: (model.externals.iter().find(|e| e.id == decl.id))
                .and_then(|e| e.version.clone())
                .map(|name| Wants::Name { name }),
            ..ProjectInfo::new(Some(decl.id.clone()), role)
        };
        // Its own model is taken from, so where it is was looked for with `--no-externals` too.
        let missing = why.missing.iter().find(|m| m.id == decl.id);
        if locations.skip && missing.is_none() {
            projects.push(ProjectInfo {
                problem: Some(super::NOT_LOADED.into()),
                ..info
            });
            continue;
        }
        let located = match resolver::locate(&root, &declaring, &decl, locations) {
            Ok(l) => l,
            // A file of places that cannot be read: said of each project it hides.
            Err(e) => {
                let why = e.message.lines().next().unwrap_or_default().to_string();
                projects.push(ProjectInfo {
                    problem: Some(missing.map_or(why, |m| m.problem())),
                    takes: missing.map(|m| m.takes.clone()),
                    ..info
                });
                continue;
            }
        };
        let found = match &located {
            None => Err(super::NOT_FOUND.to_string()),
            Some(l) => resolver::model_at(&l.path, &decl.id),
        };
        let info = ProjectInfo {
            path: located.as_ref().map(|l| l.path.display().to_string()),
            source: located.as_ref().map(|l| l.source.describe()),
            not_used: Recorded::passed_over(&decl.id, located.as_ref(), locations),
            ..info
        };
        projects.push(match missing {
            Some(m) => ProjectInfo {
                problem: Some(m.problem()),
                takes: Some(m.takes.clone()),
                ..info
            },
            None => read(info, &found, model.vcs),
        });
        if let Ok(m) = found {
            for d in m.externals {
                queue.push_back((m.root.clone(), d, Role::Indirect));
            }
        }
    }
    // Those that one it takes from needs in turn, where that one could not be opened.
    for m in &why.missing {
        if !projects.iter().any(|p| p.id.as_ref() == Some(&m.id)) {
            projects.push(ProjectInfo {
                problem: Some(m.problem()),
                takes: Some(m.takes.clone()),
                url: m.url.clone(),
                ..ProjectInfo::new(Some(m.id.clone()), Role::Indirect)
            });
        }
    }
    if args.all {
        add_registered(&mut projects, &root, locations, model.vcs)?;
    }
    Ok(ProjectsResult { projects })
}

/// A project to run an operation in, named from the project in `dir` (ADR 0013).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Served {
    /// Its id.
    pub id: String,
    /// Its directory, as `tyr projects` shows it; there may be no model there yet.
    pub dir: PathBuf,
    /// It is the project in `dir` itself, not one of its externals.
    pub home: bool,
    /// For an external: the version control of the project in `dir`, through which its
    /// history is read when its own model sets none ([`Workspace::with_home`]).
    pub home_vcs: Option<crate::vcs::VcsKind>,
    /// For an external: the directory of the project in `dir`, whose links into this one a
    /// write reports ([`Workspace::home_findings`]).
    pub home_dir: Option<PathBuf>,
    /// The model of the project in `dir` marks this external `readonly: true`: nothing is
    /// written here from there.
    pub readonly: bool,
}

impl Served {
    /// For an external: the project that opened it, for [`Workspace::with_home`].
    /// `command`: what a write here would run, as the words after `tyr` (`set SW-1 …`,
    /// `tui`), named in its refusal when this external is read-only.
    pub fn home_project(&self, command: &Word) -> Option<super::Home> {
        Some(super::Home {
            dir: self.home_dir.clone()?,
            vcs: self.home_vcs,
            id: self.id.clone(),
            read_only: self.readonly.then(|| command.clone()),
        })
    }

    /// Why a write here is refused, when it is: [`read_only_here`] with `command`.
    pub fn read_only_why(&self, command: &Word) -> Option<String> {
        (self.readonly).then(|| read_only_here(&self.id, &self.dir, command))
    }
}

/// `tyr -C DIR COMMAND`: `command` (the words after `tyr`; none for `tyr -C DIR` alone) run
/// in the project at `dir`, as its own project, the directory as [`dir_word`] writes it.
pub fn in_own_directory(dir: &Path, command: &Word) -> Word {
    match command.text() {
        Some("") => words!("tyr -C {}", dir_word(dir)),
        _ => words!("tyr -C {} {}", dir_word(dir), command),
    }
}

/// `dir` as one word of a command, in double quotes when it holds a character a
/// shell reads otherwise, `"`, `$`, `` ` `` and `\` escaped (in single ones with a `!`, which has no
/// escape in double ones); on Windows as [`crate::shell::windows_word`]
/// writes it.
/// A Windows directory is named without its verbatim `\\?\` prefix where it means the same
/// without ([`shown_dir`]).
pub fn dir_word(dir: &Path) -> Word {
    crate::shell::word(&shown_dir(dir), posix_dir)
}

fn posix_dir(d: &str) -> String {
    let plain = crate::shell::is_plain(d, "-_./:+,=@%~") && !super::needs_quotes(d);
    match plain {
        true => d.to_string(),
        false if d.contains('!') => crate::shell::single_quoted(d, ""),
        false => {
            let escaped: String = (d.chars())
                .flat_map(|c| match c {
                    '"' | '$' | '`' | '\\' => vec!['\\', c],
                    c => vec![c],
                })
                .collect();
            format!("\"{escaped}\"")
        }
    }
}

/// The refusal of a write in external project `id`, at `dir`, that the opened project's
/// model marks `readonly: true`: with the exact command that makes it in that project's own
/// directory ([`in_own_directory`]), where it is no external (ADR 0013).
pub fn read_only_here(id: &str, dir: &Path, command: &Word) -> String {
    crate::hint!(
        "project '{id}' is read-only from this one: its entry under `externals` in this \
         project's model says `readonly: true`; change it in its own directory (`{}`)",
        in_own_directory(dir, command)
    )
}

/// The project `name` names, seen from the project at `at`: that project, or one of its
/// externals, by id or by the id's last part when no other project ends the same way.
pub fn served(at: super::At, locations: Locations, name: &str) -> Result<Served> {
    let ws = Workspace::open_at(at, super::Access::ReadOnly, locations)?;
    let snap = ws.snapshot();
    let model = &snap.project.model;
    let last = |id: &str| id.rsplit('/').next() == Some(name);
    let home_id = model.id.as_deref();
    let home = || Served {
        id: home_id.unwrap_or_default().to_string(),
        dir: model.root.clone(),
        home: true,
        home_vcs: None,
        home_dir: None,
        readonly: false,
    };
    // An exact id first, then the id's last part, the opened project counted with the rest.
    if home_id == Some(name) {
        return Ok(home());
    }
    let e = match snap.externals.iter().find(|e| e.id == name) {
        Some(e) => e,
        None => {
            let home_ends = home_id.is_some_and(last);
            let found: Vec<&super::External> =
                snap.externals.iter().filter(|e| last(&e.id)).collect();
            match (home_ends, found.as_slice()) {
                (true, []) => return Ok(home()),
                (false, [e]) => *e,
                (false, []) => {
                    let mut known: Vec<&str> = home_id.into_iter().collect();
                    known.extend(snap.externals.iter().map(|e| e.id.as_str()));
                    bail!(
                        NotFound,
                        "no project '{name}' (this project knows: {}); `tyr projects` lists them",
                        if known.is_empty() {
                            "none".to_string()
                        } else {
                            known.join(", ")
                        }
                    )
                }
                _ => {
                    let ends = (home_id.filter(|_| home_ends).into_iter())
                        .chain(found.iter().map(|e| e.id.as_str()));
                    bail!(
                        Ambiguous,
                        "'{name}' matches several projects ({}); give the whole id",
                        ends.collect::<Vec<_>>().join(", ")
                    )
                }
            }
        }
    };
    let Some(location) = &e.location else {
        bail!(
            NotFound,
            "project '{}' has no location: give it a `path` under `externals` in the model, or record one with tyr projects add",
            e.id
        );
    };
    Ok(Served {
        id: e.id.clone(),
        dir: location.path.clone(),
        home: false,
        home_vcs: model.vcs,
        home_dir: Some(model.root.clone()),
        readonly: model.readonly_external(&e.id),
    })
}

/// The id and directory of the project at or above `dir`: also of one that cannot be opened
/// since a project it needs is missing, or two that take from each other could never be
/// recorded.
fn recorded(dir: &Path) -> Result<(PathBuf, Option<String>, PathBuf)> {
    match Model::discover(dir) {
        Ok(m) => Ok((m.model_path, m.id, m.root)),
        Err(e) if e.kind == crate::ErrorKind::Unavailable => {
            let file = Model::find_plain(dir)?;
            let text = crate::store::read_string(&file)?;
            let id = crate::model::shared::as_written(&text).and_then(|m| m.id);
            let root = file.parent().map(Path::to_path_buf).unwrap_or_default();
            Ok((file, id, root))
        }
        Err(e) => Err(e),
    }
}

/// Which location file a change goes to.
fn target_file(cwd: &Path, locations: &Locations, local: bool) -> Result<PathBuf> {
    if local {
        // Beside the model of the project here, else in the directory itself.
        let dir = match Model::find_plain(cwd) {
            Ok(m) => m.parent().map(Path::to_path_buf).unwrap_or_default(),
            Err(_) => cwd.to_path_buf(),
        };
        return Ok(dir.join(PROJECTS_FILE));
    }
    match &locations.user_registry {
        Some(u) => Ok(u.clone()),
        None => bail!(
            NotFound,
            "no user configuration directory on this system; use --local, or set TYR_CONFIG"
        ),
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct RegistryChange {
    pub id: String,
    /// The project's directory (for a removal: where it was).
    pub path: String,
    /// The location file that was changed.
    pub file: String,
    /// For one recorded: the directory the project here uses in its place, since another
    /// source of it comes first.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub used: Option<UsedInstead>,
}

/// The directory of a project that is used in place of the one just recorded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UsedInstead {
    pub path: String,
    /// Where that was learnt, as `tyr projects` says it.
    pub source: String,
    /// The command that has the recorded one used here; none where the other one was given for
    /// this run, which comes before every file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<crate::shell::Word>,
}

impl UsedInstead {
    /// What `tyr projects add` says of it.
    pub fn words(&self) -> String {
        let used = format!(
            "not used in this project, which takes {} ({}) first",
            self.path, self.source
        );
        match &self.command {
            Some(c) => crate::hint!("{used}; to use the recorded one here: `{}`", c),
            None => used,
        }
    }
}

/// What the project at or above `cwd` uses in place of project `id` at `root`, just recorded;
/// `None` where it uses that, or does not list the project itself.
fn used_instead(cwd: &Path, locations: &Locations, id: &str, root: &Path) -> Option<UsedInstead> {
    let file = Model::find_plain(cwd).ok()?;
    let text = crate::store::read_string(&file).ok()?;
    let here = file.parent()?;
    let model = crate::model::shared::as_written(&text)?;
    let decl = model.externals.iter().find(|d| d.id == id)?;
    let used = resolver::locate(here, here, decl, locations).ok()??;
    if resolver::same_dir(&used.path, root) {
        return None;
    }
    // The file `--local` writes has an entry of its own then, which it keeps without `--force`.
    let own = target_file(cwd, locations, true).ok()?;
    let command = match &used.source {
        resolver::Source::Override => None,
        s => Some(record_local(
            here,
            id,
            &crate::store::shown_dir(root),
            matches!(s, resolver::Source::Local(f) if resolver::same_dir(f, &own)),
        )),
    };
    Some(UsedInstead {
        path: crate::store::shown_dir(&used.path),
        source: used.source.describe(),
        command,
    })
}

/// Record where a project is. Without `dir`: the project containing `cwd`. With `id`: the
/// project at `dir` must have that id. Goes to the user's registry, or with `local` to a
/// [`PROJECTS_FILE`] in the project at `cwd`. An id already recorded elsewhere is kept
/// unless `force`.
pub fn add(
    cwd: &Path,
    locations: &Locations,
    id: Option<&str>,
    dir: Option<&Path>,
    local: bool,
    force: bool,
) -> Result<RegistryChange> {
    let (model_path, found, root) = match dir {
        Some(d) => {
            let d = resolver::lexical(&cwd.join(d));
            match id {
                Some(id) => {
                    let wrong = |why: String| crate::err!(InvalidInput, "{why}");
                    let file = resolver::model_file_at(&d).map_err(wrong)?;
                    match recorded(&d) {
                        // In the directory itself, and that project.
                        Ok((f, Some(found), root)) if found == id && f == file => {
                            (f, Some(found), root)
                        }
                        // Says what is wrong.
                        _ => {
                            let m = resolver::model_at(&d, id).map_err(wrong)?;
                            (m.model_path, m.id, m.root)
                        }
                    }
                }
                None => recorded(&d)?,
            }
        }
        None => recorded(cwd)?,
    };
    let Some(id) = found else {
        bail!(
            InvalidInput,
            "the model {} has no id; add `id: …` to it first",
            model_path.display()
        );
    };
    let file = target_file(cwd, locations, local)?;
    let mut reg = Registry::load(&file)?;
    let root = std::path::absolute(&root).unwrap_or(root);
    let root = resolver::lexical(&root);
    if let Some(old) = reg.get(&id)
        && std::path::absolute(&old)
            .map(|o| resolver::lexical(&o))
            .ok()
            != Some(root.clone())
        && !force
    {
        bail!(
            Conflict,
            "'{id}' is already recorded at {} in {}. For another checkout (a worktree), \
             record it for that checkout only with --local; to replace the entry, use --force",
            old.display(),
            file.display()
        );
    }
    reg.set(&id, &root, local)?;
    reg.save()?;
    Ok(RegistryChange {
        used: used_instead(cwd, locations, &id, &root),
        id,
        path: root.display().to_string(),
        file: file.display().to_string(),
    })
}

/// Forget where a project is, in the user's registry or (`local`) the file in the project
/// at `cwd`.
pub fn remove(cwd: &Path, locations: &Locations, id: &str, local: bool) -> Result<RegistryChange> {
    if !is_project_id(id) {
        bail!(InvalidInput, "'{id}' is not a project id");
    }
    let file = target_file(cwd, locations, local)?;
    let mut reg = Registry::load(&file)?;
    let Some(old) = reg.get(id) else {
        bail!(NotFound, "'{id}' is not recorded in {}", file.display());
    };
    reg.projects.remove(id);
    reg.save()?;
    Ok(RegistryChange {
        id: id.to_string(),
        path: old.display().to_string(),
        file: file.display().to_string(),
        used: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Access;
    use crate::api::At;

    fn project(dir: &Path, model: &str) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("tyr-model.yaml"), model).unwrap();
        std::fs::write(
            dir.join("r.md"),
            format!(
                "<tyr-item id=\"{}\" type=\"req\">\nA\n</tyr-item>\n",
                uuid::Uuid::new_v4()
            ),
        )
        .unwrap();
    }

    /// <tyr-item id="32caea88-2623-4e0f-92b5-fc673e828f0e" type="unittest">
    /// Externals are loaded with their own externals, each once, also when two projects
    /// name each other; one that is missing or holds another id is unavailable with the
    /// reason while the rest loads; `skip` loads none.
    /// <tyr-link type="verifies" target="f1f60819-8d63-4e7f-9f80-d5f1cdc0765b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn externals_are_loaded_once() {
        let d = tempfile::tempdir().unwrap();
        let t = d.path();
        let items = "items:\n  - name: req\n";
        project(
            &t.join("a"),
            &format!(
                "id: a\nexternals:\n  - {{id: b, path: ../b}}\n  - {{id: gone}}\n  - {{id: wrong, path: ../c}}\n{items}"
            ),
        );
        // b names a (a cycle) and c; c names b again.
        project(
            &t.join("b"),
            &format!(
                "id: b\nexternals:\n  - {{id: a, path: ../a}}\n  - {{id: c, path: ../c}}\n{items}"
            ),
        );
        project(
            &t.join("c"),
            &format!("id: c\nexternals:\n  - {{id: b, path: ../b}}\n{items}"),
        );

        let ws = Workspace::open(&t.join("a"), Access::ReadOnly).unwrap();
        let r = run(&ws, &ProjectsArgs::default()).unwrap();
        let rows: Vec<(&str, Role, bool, Option<usize>)> = r
            .projects
            .iter()
            .map(|p| (p.id.as_deref().unwrap(), p.role, p.available, p.items))
            .collect();
        assert_eq!(
            rows,
            [
                ("a", Role::This, true, Some(1)),
                ("b", Role::External, true, Some(1)),
                ("gone", Role::External, false, None),
                ("wrong", Role::External, false, None),
                ("c", Role::Indirect, true, Some(1)),
            ]
        );
        assert_eq!(
            r.projects[2].problem.as_deref(),
            Some(crate::api::NOT_FOUND)
        );
        let why = r.projects[3].problem.as_deref().unwrap();
        assert!(why.contains("holds project 'c', not 'wrong'"), "{why}");
        assert_eq!(r.projects[1].source.as_deref(), Some("model path"));
        assert!(ws.snapshot().external("c").unwrap().loaded().is_some());

        let skip = Locations {
            skip: true,
            ..Locations::default()
        };
        let ws = Workspace::open_with(&t.join("a"), Access::ReadOnly, skip).unwrap();
        assert!(ws.snapshot().externals.iter().all(|e| e.loaded().is_none()));
        assert_eq!(ws.snapshot().externals.len(), 3);
    }

    /// <tyr-item id="9a328d0d-4b15-4f43-98c4-c872a0c31b4b" type="unittest">
    /// An external the opened project's model marks `readonly: true` is listed so, served
    /// read-only, and a write there is refused with the exact command in its own directory;
    /// run there it is written, and an external of an external is written from the opened
    /// project, whatever its own model says of it. Opened read-only for the mark, it can be
    /// written again without it, as far as it was opened for that. The command names a Windows directory
    /// without a verbatim `\\?\` prefix where it means the same without.
    /// <tyr-link type="verifies" target="b78d0fa4-5bf4-4bb5-b475-0cff43992c9e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn readonly_externals_are_written_only_in_their_own_directory() {
        let d = tempfile::tempdir().unwrap();
        let t = d.path();
        let items = "items:\n  - name: req\n";
        project(
            &t.join("a"),
            &format!("id: a\nexternals:\n  - {{id: b, path: ../b, readonly: true}}\n{items}"),
        );
        project(
            &t.join("b"),
            &format!("id: b\nexternals:\n  - {{id: c, path: ../c, readonly: true}}\n{items}"),
        );
        project(&t.join("c"), &format!("id: c\n{items}"));

        let ws = Workspace::open(&t.join("a"), Access::ReadOnly).unwrap();
        let r = run(&ws, &ProjectsArgs::default()).unwrap();
        let rows: Vec<(&str, bool)> = (r.projects.iter())
            .map(|p| (p.id.as_deref().unwrap(), p.readonly))
            .collect();
        assert_eq!(rows, [("a", false), ("b", true), ("c", false)]);
        let json = serde_json::to_value(&r).unwrap();
        assert_eq!(json["projects"][1]["readonly"], true);
        assert!(json["projects"][2].get("readonly").is_none());

        let loc = Locations::default;
        let b = served(At::From(&t.join("a")), loc(), "b").unwrap();
        assert!(b.readonly);
        assert!(!served(At::From(&t.join("a")), loc(), "c").unwrap().readonly);
        assert!(served(At::From(&t.join("b")), loc(), "c").unwrap().readonly);

        let set = crate::api::ops::find("set").unwrap();
        let first = |dir: &Path| {
            let ws = Workspace::open(dir, Access::ReadOnly).unwrap();
            ws.project().items[0].id.clone()
        };
        let (ib, ic) = (first(&t.join("b")), first(&t.join("c")));
        let args = |id: &str| serde_json::json!({"item": id, "title": "Changed"});
        let e = set
            .run_external(
                &b.dir,
                Access::ReadWrite,
                loc(),
                b.home_project(&"set X --title Changed".into()),
                args(&ib),
            )
            .err()
            .unwrap();
        assert_eq!(e.kind, crate::ErrorKind::ReadOnly);
        assert_eq!(
            e.message,
            crate::hint!(
                "project 'b' is read-only from this one: its entry under `externals` in this \
                 project's model says `readonly: true`; change it in its own directory \
                 (`{}`)",
                in_own_directory(&b.dir, &"set X --title Changed".into())
            )
        );
        assert_eq!(
            b.read_only_why(&"tui".into()).unwrap(),
            read_only_here("b", &b.dir, &"tui".into())
        );
        // Opened with it as its home: read-only, saying why, before any operation.
        let opened = Workspace::open(&b.dir, Access::ReadWrite)
            .unwrap()
            .with_home(b.home_project(&"tui".into()));
        assert_eq!(opened.access(), Access::ReadOnly);
        let why = read_only_here("b", &opened.project().model.root, &"tui".into());
        assert_eq!(opened.read_only_why(), Some(why.as_str()));
        assert!(
            opened
                .require_write("set")
                .unwrap_err()
                .message
                .starts_with("cannot set: project 'b'")
        );
        // Asked again without the mark: what it was opened with, and never more.
        assert_eq!(opened.clone().with_home(None).access(), Access::ReadWrite);
        let reads = Workspace::open(&b.dir, Access::ReadOnly).unwrap();
        let reads = reads
            .with_home(b.home_project(&"tui".into()))
            .with_home(None);
        assert_eq!(reads.access(), Access::ReadOnly);
        // In its own directory it is the opened project; c, b's own read-only external, is
        // written from a.
        set.run_in(&t.join("b"), Access::ReadWrite, loc(), args(&ib))
            .unwrap();
        let c = served(At::From(&t.join("a")), loc(), "c").unwrap();
        (set.run_external(
            &c.dir,
            Access::ReadWrite,
            loc(),
            c.home_project(&"set".into()),
            args(&ic),
        ))
        .unwrap();

        assert_eq!(
            in_own_directory(Path::new("/x y/b"), &"".into()),
            "tyr -C \"/x y/b\""
        );
        assert_eq!(
            in_own_directory(Path::new("/b"), &"tui".into()),
            "tyr -C /b tui"
        );
        assert_eq!(
            in_own_directory(Path::new("/it's/$b"), &"".into()),
            crate::shell::command_here("tyr -C \"/it's/\\$b\"")
        );
        // A `\` is part of a name on Linux and macOS: none is lost, and none escapes a `$`.
        for (d, word) in [
            (r"/a\-b", r#""/a\\-b""#),
            (r"/a\$b", r#""/a\\\$b""#),
            ("/a! b", "'/a! b'"),
            ("/it's!", r"'/it'\''s!'"),
        ] {
            assert_eq!(posix_dir(d), word);
            #[cfg(unix)]
            {
                let line = format!("printf %s {word}");
                let out = (std::process::Command::new("sh").args(["-c", &line])).output();
                assert_eq!(out.unwrap().stdout, d.as_bytes(), "{line}");
            }
        }
        // Windows: a verbatim directory without `\\?\`, quoted for a space as any other.
        let dir = |d: &str| {
            crate::shell::as_on_windows(|| in_own_directory(Path::new(d), &"webui".into()))
        };
        assert_eq!(dir(r"\\?\C:\Users\me\b"), r"tyr -C C:\Users\me\b webui");
        assert_eq!(dir(r"\\?\d:\"), r"tyr -C d:\ webui");
        assert_eq!(dir(r"\\?\C:\My reqs\b"), r#"tyr -C "C:\My reqs\b" webui"#);
        assert_eq!(
            dir(r"C:\Users\RUNNER~1\b"),
            r"tyr -C C:\Users\RUNNER~1\b webui"
        );
        // Kept where Windows would read it otherwise without, quoted for its `?`.
        for d in [
            r"\\?\UNC\server\share\b",
            r"\\?\Volume{0b1c}\b",
            r"\\?\C:\a\nul\b",
            r"\\?\C:\a\com1.txt",
            r"\\?\C:\a\b.",
            r"\\?\C:\a\b ",
            r"\\?\C:\a\..\b",
            r"\\?\C:\a/b",
            r"\\?\C:\a\",
            r"\\?\C:",
        ] {
            let word = crate::shell::windows_word(d);
            assert_eq!(dir(d), words!("tyr -C {} webui", word));
        }
        let long = format!(r"\\?\C:\{}", "a".repeat(260));
        assert_eq!(dir(&long), format!("tyr -C \"{long}\" webui"));
        assert_eq!(shown_dir(Path::new(r"\\?\C:\a\console")), r"C:\a\console");
    }

    const U1: &str = "aaaaaaa1-0000-4000-8000-000000000001";
    const U2: &str = "aaaaaaa2-0000-4000-8000-000000000002";
    const U3: &str = "aaaaaaa3-0000-4000-8000-000000000003";
    const O1: &str = "aaaaaaa4-0000-4000-8000-000000000004";
    const R1: &str = "bbbbbbb1-0000-4000-8000-000000000001";
    const R2: &str = "bbbbbbb2-0000-4000-8000-000000000002";
    const NONE: &str = "cccccccc-0000-4000-8000-000000000000";

    /// An upstream project and one that links into it, a missing third project, and
    /// links with every kind of problem.
    fn two_projects(t: &Path) {
        std::fs::create_dir_all(t.join("up")).unwrap();
        std::fs::write(
            t.join("up/tyr-model.yaml"),
            "id: up\nitems:\n  - name: cus\n  - name: other\n",
        )
        .unwrap();
        std::fs::write(
            t.join("up/u.md"),
            format!(
                "<tyr-item id=\"{U1}\" type=\"cus\">\nOne\n</tyr-item>\n\
                 <tyr-item id=\"{U2}\" type=\"cus\">\nTwo\n</tyr-item>\n\
                 <tyr-item id=\"{U3}\" type=\"cus\" obsolete=\"true\">\nThree\n</tyr-item>\n\
                 <tyr-item id=\"{O1}\" type=\"other\">\nOther\n</tyr-item>\n"
            ),
        )
        .unwrap();
        std::fs::create_dir_all(t.join("down")).unwrap();
        std::fs::write(
            t.join("down/tyr-model.yaml"),
            "id: down\nexternals:\n  - {id: up, path: ../up}\n  - {id: gone}\nitems:\n  - name: req\nlinks:\n  \
             - {name: satisfies, from: req, to: 'up:cus', require_incoming: true}\n  \
             - {name: needs, from: req, to: 'gone:*', require_outgoing: true}\n  \
             - {name: odd, to: 'up:nosuch'}\n",
        )
        .unwrap();
        std::fs::write(
            t.join("down/r.md"),
            format!(
                "<tyr-item id=\"{R1}\" type=\"req\">\nR one\n\
                 <tyr-link type=\"satisfies\" target=\"{U1}\" project=\"up\"/>\n\
                 <tyr-link type=\"satisfies\" target=\"{NONE}\" project=\"up\"/>\n\
                 <tyr-link type=\"satisfies\" target=\"{U3}\" project=\"up\"/>\n\
                 <tyr-link type=\"satisfies\" target=\"{O1}\" project=\"up\"/>\n\
                 <tyr-link type=\"satisfies\" target=\"{U1}\" project=\"zz\"/>\n\
                 <tyr-link type=\"needs\" target=\"{NONE}\" project=\"gone\"/>\n\
                 </tyr-item>\n\
                 <tyr-item id=\"{R2}\" type=\"req\">\nR two\n</tyr-item>\n"
            ),
        )
        .unwrap();
    }

    /// <tyr-item id="e039c534-6dae-43cf-a946-808d730c67bf" type="unittest">
    /// `check` on links into other projects: an unlisted project, a missing target, an
    /// obsolete target, a link the rules do not allow, a rule naming a type the project
    /// lacks, and one warning for an unavailable project with its unchecked links, an
    /// error when externals are required.
    /// <tyr-link type="verifies" target="41cd19df-ec94-4065-8f4c-f046727e0e6e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn check_links_into_other_projects() {
        use crate::diagnostic::{Code, Severity};
        let d = tempfile::tempdir().unwrap();
        two_projects(d.path());
        let mut ws = Workspace::open(&d.path().join("down"), Access::ReadOnly).unwrap();
        let args = crate::api::check::CheckArgs::default();
        let r = crate::api::check::run(&mut ws, &args).unwrap();
        let found: Vec<(Code, &str, usize)> = r
            .diagnostics
            .iter()
            .flatten()
            .filter(|d| {
                !matches!(
                    d.code,
                    Code::MissingIncomingLink | Code::MissingOutgoingLink | Code::TagStyle
                )
            })
            .map(|d| (d.code, d.file.as_str(), d.line))
            .collect();
        assert_eq!(
            found,
            [
                (Code::DanglingLink, "r.md", 4),
                (Code::LinkToObsolete, "r.md", 5),
                (Code::LinkNotAllowed, "r.md", 6),
                (Code::UnknownProject, "r.md", 7),
                (Code::UnknownItemType, "tyr-model.yaml", 1),
                (Code::ExternalUnavailable, "tyr-model.yaml", 1),
            ],
            "{:#?}",
            r.diagnostics
        );
        let text = |c: Code| {
            let d = r
                .diagnostics
                .iter()
                .flatten()
                .find(|d| d.code == c)
                .unwrap();
            (d.severity, d.message.clone())
        };
        let (sev, msg) = text(Code::ExternalUnavailable);
        assert_eq!(sev, Severity::Warning);
        assert!(
            msg.contains("'gone' is not available (not found); 1 link into it was"),
            "{msg}"
        );
        assert!(text(Code::DanglingLink).1.contains("in project 'up'"));
        assert!(
            text(Code::LinkNotAllowed)
                .1
                .contains("from req to up:other")
        );
        assert!(
            text(Code::UnknownItemType)
                .1
                .contains("project 'up' has no item type 'nosuch'")
        );

        // Required for CI: the missing project is an error; also when a path limits the rest.
        let strict = crate::api::check::CheckArgs {
            require_externals: true,
            paths: vec!["tyr-model.yaml".into()],
            ..Default::default()
        };
        let r = crate::api::check::run(&mut ws, &strict).unwrap();
        let e = r
            .diagnostics
            .iter()
            .flatten()
            .find(|d| d.code == Code::ExternalUnavailable)
            .unwrap();
        assert_eq!(e.severity, Severity::Error);
        assert!(!r.ok);
    }

    /// <tyr-item id="af3b96fa-031c-46c3-9923-9c5180ab2022" type="unittest">
    /// Coverage across projects: a `require_incoming` rule on an external type counts that
    /// project's items, not the obsolete ones, and reports those nothing here links to;
    /// a `require_outgoing` link into an unavailable project counts as given by `check`,
    /// but coverage leaves its item out as not checked; without the external project, the
    /// rule on its types is not checked at all (no percent), its project named.
    /// <tyr-link type="verifies" target="c0ed239b-99f7-4702-8572-be5ae4e86555"></tyr-link>
    /// <tyr-link type="verifies" target="ff826de4-29e9-4d40-833f-e30b578626fb"></tyr-link>
    /// </tyr-item>
    #[test]
    fn coverage_across_projects() {
        use crate::diagnostic::Code;
        let d = tempfile::tempdir().unwrap();
        two_projects(d.path());
        let mut ws = Workspace::open(&d.path().join("down"), Access::ReadOnly).unwrap();
        let cov = crate::api::coverage::run(&ws, &Default::default()).unwrap();
        let c = &cov.rules[0];
        assert_eq!(c.rule, "up:cus ← satisfies from req");
        assert_eq!((c.covered, c.total), (1, 2));
        assert_eq!(c.uncovered.len(), 1);
        assert_eq!(c.uncovered[0].id, U2);
        assert_eq!(c.uncovered[0].project.as_deref(), Some("up"));
        // R1 links into the missing project: not checked, so left out; R2 has no such link.
        let c = &cov.rules[1];
        assert_eq!(c.rule, "req → needs to gone:*");
        assert_eq!((c.covered, c.total, c.unchecked), (0, 1, 1));
        assert_eq!(c.percent, Some(0.0));
        assert_eq!(c.unavailable, ["gone"]);
        assert_eq!(c.uncovered[0].id, R2);

        let r = crate::api::check::run(&mut ws, &Default::default()).unwrap();
        let missing: Vec<(Code, &str, &str)> = r
            .diagnostics
            .iter()
            .flatten()
            .filter(|d| {
                matches!(
                    d.code,
                    Code::MissingIncomingLink | Code::MissingOutgoingLink
                )
            })
            .map(|d| (d.code, d.file.as_str(), d.message.as_str()))
            .collect();
        assert_eq!(missing.len(), 2, "{missing:?}");
        assert_eq!(missing[0].1, "[up] u.md");
        assert!(
            missing[0]
                .2
                .contains("of project 'up' needs at least one incoming 'satisfies' link from req")
        );
        assert_eq!(
            (missing[1].0, missing[1].1),
            (Code::MissingOutgoingLink, "r.md")
        );

        // With `warn`, an obligation added to the other project shows up as a warning.
        let model = d.path().join("down/tyr-model.yaml");
        let text = std::fs::read_to_string(&model).unwrap();
        std::fs::write(
            &model,
            text.replace(
                "to: 'up:cus', require_incoming: true",
                "to: 'up:cus', require_incoming: warn",
            ),
        )
        .unwrap();
        let mut u = std::fs::read_to_string(d.path().join("up/u.md")).unwrap();
        u.push_str("\n<tyr-item id=\"9c0ffee0-0000-4000-8000-000000000001\" type=\"cus\">\nNew.\n</tyr-item>\n");
        std::fs::write(d.path().join("up/u.md"), u).unwrap();
        let mut ws2 = Workspace::open(&d.path().join("down"), Access::ReadOnly).unwrap();
        let r = crate::api::check::run(&mut ws2, &Default::default()).unwrap();
        let warned: Vec<&str> = r
            .diagnostics
            .iter()
            .flatten()
            .filter(|d| {
                d.code == Code::MissingIncomingLink
                    && d.severity == crate::diagnostic::Severity::Warning
            })
            .map(|d| d.message.as_str())
            .collect();
        assert_eq!(warned.len(), 2, "{warned:?}");
        assert!(
            warned.iter().any(|m| m.starts_with("9c0ffee0")),
            "{warned:?}"
        );

        // An unavailable project's items are not counted, and it is named.
        std::fs::remove_dir_all(d.path().join("up")).unwrap();
        ws.refresh().unwrap();
        let cov = crate::api::coverage::run(&ws, &Default::default()).unwrap();
        let c = &cov.rules[0];
        assert_eq!(
            (c.total, c.unavailable.as_slice()),
            (0, &["up".to_string()][..])
        );
        assert!(c.not_checked() && c.percent.is_none());
        // A rule with items here but none to count is no such rule: it is checked.
        assert_eq!(cov.rules[1].percent, Some(0.0));
    }
}
