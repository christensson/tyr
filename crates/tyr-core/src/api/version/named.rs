//! The version of another project that the model names (`version:` under `externals`,
//! ADR 0058), and what the copy found here is against it: compared by the content of the
//! files that hold tags, so that a commit that touches none of them is no other version.
//!
//! It is found when a snapshot is made and kept with it: `check` reads nothing outside.
//! What it was found for is kept too ([`Judged::stands`]), so that it is found again only
//! for a project read again, or when a tag or commit may have come or moved.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Weak};
use std::time::SystemTime;

use schemars::JsonSchema;
use serde::Serialize;

use crate::Result;
use crate::api::External;
use crate::api::shared::Round;
use crate::model::Model;
use crate::scan::Project;
use crate::vcs::{FileStatus, IGNORE_FILES, Named, Reads, Vcs, VcsKind};

/// What the copy of a project is against the version named.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CopyIs {
    /// No file with tyr tags, nor the model, differs from that version.
    Same,
    Differs,
    /// Its history has no such version.
    Lacks,
    /// Not known: `problem` says why.
    NotCompared,
}

impl CopyIs {
    /// A copy that is this against the version `name`, in words: `not version v2.0, which the
    /// model names`.
    pub fn words(self, name: &str) -> String {
        let is = match self {
            CopyIs::Same => return format!("version {name}"),
            CopyIs::Differs => "not",
            CopyIs::Lacks => "without",
            CopyIs::NotCompared => "not compared with",
        };
        format!("{is} version {name}, which the model names")
    }
}

/// The version of another project the model names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct NamedVersion {
    /// As the model writes it: a tag or a commit.
    pub name: String,
    /// The commit it names in the copy found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// What the copy found is against it.
    pub copy: CopyIs,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

impl NamedVersion {
    /// Whether the copy is another version, or one that is older, as far as can be told:
    /// what is wrong with a link into it may be the copy's fault.
    pub fn first_get_it(&self) -> bool {
        matches!(self.copy, CopyIs::Differs | CopyIs::Lacks)
    }

    /// What was read of the project is against it, in words for a list: `version v2.0`,
    /// `not version v2.0, which the model names`. `commit` is the one it was read at, `None`
    /// where that is not known or the files differ from it: only the version's own commit is
    /// the version, since a later one with the same items may have other code.
    pub fn words(&self, commit: Option<&str>) -> String {
        let name = &self.name;
        match self.copy {
            CopyIs::Same if self.is_at(commit) => format!("version {name}"),
            CopyIs::Same => {
                let at = (self.commit.as_deref()).map(|c| c.get(..12).unwrap_or(c));
                format!(
                    "with the items and model of version {name} ({})",
                    at.unwrap_or("commit not known")
                )
            }
            other => other.words(name),
        }
    }

    /// Whether `commit` is the one it names.
    pub fn is_at(&self, commit: Option<&str>) -> bool {
        commit.is_some() && commit == self.commit.as_deref()
    }

    /// What `check` warns of for project `id`; nothing when the copy is that version. Names
    /// no path and no commit of this machine: `tyr projects` does.
    pub fn warning(&self, id: &str) -> Option<String> {
        let name = &self.name;
        Some(match (self.copy, &self.problem) {
            (CopyIs::Same, _) => return None,
            (CopyIs::Differs, Some(_)) => format!(
                "project '{id}': the copy here is at version {name}, which this model names, but has \
                 uncommitted changes (files not added count): links and values are judged against \
                 other texts. Set them aside there, or name the version that has them \
                 (`tyr projects` shows where the copy is)"
            ),
            (CopyIs::Differs, None) => format!(
                "project '{id}': the copy here is not version {name}, which this model names: links and \
                 values are judged against other texts. Get that version (`tyr projects` shows \
                 where the copy is and its commit), or name the one you mean under `externals`"
            ),
            (CopyIs::Lacks, why) => format!(
                "project '{id}': the copy here has no version {name}, which this model names, so \
                 links and values may be judged against other texts: {}. Fetch that version \
                 (`tyr projects` shows where the copy is and its commit)",
                why.as_deref().unwrap_or("it is probably older")
            ),
            (CopyIs::NotCompared, why) => format!(
                "project '{id}': whether the copy here is version {name}, which this model names, \
                 is not known: {}",
                why.as_deref().unwrap_or("it cannot be compared")
            ),
        })
    }
}

/// The project that a [`NamedVersion::warning`] is about.
pub fn warned_of(warning: &str) -> Option<&str> {
    let (id, _) = warning.strip_prefix("project '")?.split_once("': ")?;
    Some(id)
}

/// The version `model` names of its external `id`. Of the opened project's model: another's
/// says what that one needs.
pub fn of<'a>(model: &'a Model, id: &str) -> Option<&'a str> {
    (model.externals.iter().find(|d| d.id == id))?
        .version
        .as_deref()
}

/// [`NamedVersion`], and what it was found for.
#[derive(Clone)]
pub struct Judged {
    pub named: NamedVersion,
    /// The project it was found for, as it was read.
    project: Weak<Project>,
    /// The version control asked for, as the opened project's model sets it.
    own: Option<VcsKind>,
    /// Where a tag or commit comes and moves, with the times from before it was looked for.
    names: Vec<(PathBuf, Option<SystemTime>)>,
}

impl Judged {
    /// What `project` is against its version `name`, as it is now or at commit `at` of its
    /// history. `own`: the version control the opened project's model sets.
    pub fn of(
        own: Option<VcsKind>,
        name: &str,
        project: &Arc<Project>,
        at: Option<&str>,
    ) -> Judged {
        let mut names = Vec::new();
        let named = match find(own, name, project, at, &mut names) {
            Ok(n) => n,
            Err(e) => not_compared(name, e.message),
        };
        Judged {
            named,
            project: Arc::downgrade(project),
            own,
            names,
        }
    }

    /// Whether it holds for `project` and `name` still.
    fn stands(&self, own: Option<VcsKind>, name: &str, project: &Arc<Project>) -> bool {
        // The weak reference keeps the address from being used again.
        std::ptr::eq(self.project.as_ptr(), Arc::as_ptr(project))
            && self.named.name == name
            && self.own == own
            && (self.names.iter()).all(|(p, t)| crate::store::modified(p) == *t)
    }
}

/// Whether what was found of one of `externals` does not stand any more.
pub(in crate::api) fn moved(model: &Model, externals: &[External]) -> bool {
    (externals.iter()).any(|e| match (&e.version, of(model, &e.id), e.loaded()) {
        (Some(j), Some(name), Some(l)) => !j.stands(model.vcs, name, &l.project),
        _ => false,
    })
}

/// The versions `model` names of `externals`, found again where they don't stand: in a
/// `round` once for each copy and version, however many projects name it. Whether one is
/// another than before; `None` when all stood.
pub(in crate::api) fn judge(
    model: &Model,
    externals: &mut [External],
    round: Option<&Round>,
) -> Option<bool> {
    let mut found = None;
    for e in externals {
        let name = of(model, &e.id);
        let now = match (name, e.loaded()) {
            (Some(name), Some(l)) => {
                if (e.version.as_ref()).is_some_and(|j| j.stands(model.vcs, name, &l.project)) {
                    continue;
                }
                let known =
                    round.and_then(|r| r.judged(&|j| j.stands(model.vcs, name, &l.project)));
                Some(known.unwrap_or_else(|| {
                    let j = Judged::of(model.vcs, name, &l.project, None);
                    if let Some(r) = round {
                        r.keep_judged(j.clone());
                    }
                    j
                }))
            }
            _ if e.version.is_none() => continue,
            _ => None,
        };
        let other = now.as_ref().map(|j| &j.named) != e.version.as_ref().map(|j: &Judged| &j.named);
        e.version = now;
        found = Some(found.unwrap_or(false) || other);
    }
    found
}

fn not_compared(name: &str, why: String) -> NamedVersion {
    NamedVersion {
        name: name.to_string(),
        commit: None,
        copy: CopyIs::NotCompared,
        problem: Some(why),
    }
}

fn find(
    own: Option<VcsKind>,
    name: &str,
    project: &Project,
    at: Option<&str>,
    names: &mut Vec<(PathBuf, Option<SystemTime>)>,
) -> Result<NamedVersion> {
    let model = &project.model;
    if model.vcs.or(own).is_none() {
        let why = "neither its model nor this one sets `vcs: git`";
        return Ok(not_compared(name, why.into()));
    }
    let Some(vcs) = crate::vcs::open_if_there(own, model)? else {
        // Where it would be, for one made later.
        *names = crate::vcs::watch_state(&[model.root.join(".git")]);
        return Ok(not_compared(
            name,
            "the copy is not in a git repository".into(),
        ));
    };
    *names = crate::vcs::watch_state(&vcs.naming_paths(name));
    let commit = match vcs.named(name)? {
        Named::Commit(id) => id,
        Named::Moves => {
            return Ok(not_compared(
                name,
                format!("'{name}' can move, as a branch does: name a tag or a commit"),
            ));
        }
        Named::NoCommit => {
            return Ok(not_compared(
                name,
                format!(
                    "'{name}' is a tag of something else than a commit: name a tag or a commit \
                     of its history"
                ),
            ));
        }
        Named::Missing { shallow } => {
            return Ok(NamedVersion {
                name: name.to_string(),
                commit: None,
                copy: CopyIs::Lacks,
                problem: shallow.then(|| {
                    "it is a shallow clone, which holds only a part of the history".into()
                }),
            });
        }
    };
    let found = match at == Some(commit.as_str()) {
        true => Texts::Same,
        false => Side::of(project).against(&*vcs, &commit, at)?,
    };
    let (copy, problem) = match found {
        Texts::Same => (CopyIs::Same, None),
        // At its commit, so what differs is not committed.
        Texts::Differ if at.is_none() && vcs.show(vcs.head())?.commit.id == commit => (
            CopyIs::Differs,
            Some("it is at that version, with uncommitted changes".to_string()),
        ),
        Texts::Differ => (CopyIs::Differs, None),
        Texts::Unknown(why) => (CopyIs::NotCompared, Some(why)),
    };
    Ok(NamedVersion {
        name: name.to_string(),
        commit: Some(commit),
        copy,
        problem,
    })
}

/// What a comparison of texts gives.
enum Texts {
    Same,
    Differ,
    /// Why it is not known.
    Unknown(String),
}

/// The project compared, or the part of it in a repository nested there (a submodule).
struct Side<'a> {
    project: &'a Project,
    /// The part's directory with a `/` after it, empty for the project's own.
    part: String,
}

impl Side<'_> {
    fn of(project: &Project) -> Side<'_> {
        Side {
            project,
            part: String::new(),
        }
    }

    /// The files of the part with tags, by their paths in it.
    fn known(&self) -> impl Iterator<Item = &str> {
        (self.project.known_files.iter()).filter_map(|f| f.strip_prefix(self.part.as_str()))
    }

    fn knows(&self, path: &str) -> bool {
        let path = format!("{}{path}", self.part);
        self.project.known_files.binary_search(&path).is_ok()
    }

    /// The texts of the project, read as it is now or at commit `at`, against those that
    /// commit `version` has: its model, and every file with a tag in one of the two, line
    /// ends aside.
    fn against(&self, vcs: &dyn Vcs, version: &str, at: Option<&str>) -> Result<Texts> {
        let model = &self.project.model;
        let whole = self.part.is_empty();
        let model_file = model.rel_path(&model.model_path);
        if whole
            && at.is_none()
            && let Some(crate::store::Stands::Link) = crate::store::stands(&model.model_path)
        {
            return Ok(Texts::Unknown(
                "its model file is a symbolic link, whose target is not compared".into(),
            ));
        }
        let in_project =
            |p: &str| crate::api::history::in_project(model, &format!("{}{p}", self.part));
        let tagged = |t: &Option<String>| t.as_deref().is_some_and(|t| t.contains("<tyr-"));
        let lines = |t: Option<String>| t.map(|t| t.replace("\r\n", "\n"));
        let nested = vcs.nested(version)?;
        let reads = Reads::new(model, &self.project.known_files).under(&self.part);
        // Other rules of what a scan leaves out; a file that these may leave out.
        let (mut ignores, mut unsure) = (false, false);
        for c in vcs.differing(version, at, &reads)? {
            crate::stop::here();
            if nested.iter().any(|(p, _)| *p == c.path) {
                continue;
            }
            let own = whole && c.path == model_file;
            let name = c.path.rsplit('/').next().unwrap_or(&c.path);
            if !own && IGNORE_FILES.contains(&name) {
                ignores = true;
                continue;
            }
            if !own && !in_project(&c.path) {
                continue;
            }
            let read = |gone: FileStatus, rev: Option<&str>| match c.status == gone {
                true => Ok(None),
                false => vcs.read_at(rev, &c.path),
            };
            let then = read(FileStatus::Added, Some(version))?;
            let looked = own || self.knows(&c.path);
            if !looked && !tagged(&then) {
                continue;
            }
            // What a copy leaves out it lacks.
            if c.status == FileStatus::LeftOut {
                match then {
                    Some(_) => return Ok(Texts::Differ),
                    None => continue,
                }
            }
            let now = read(FileStatus::Deleted, at)?;
            // With tags here and not known, it is left out here; there too, as the rules
            // are the same.
            if !looked && at.is_none() && tagged(&now) {
                continue;
            }
            if lines(then) != lines(now) {
                if looked {
                    return Ok(Texts::Differ);
                }
                unsure = true;
            }
        }
        // What the comparison does not name: a file here that version control ignores or does
        // not track yet, and an ignore file that is not in it.
        let there = vcs.files_at(version)?.unwrap_or_default();
        let inside = |f: &str| {
            let within = |p: &str| f.strip_prefix(p).is_some_and(|r| r.starts_with('/'));
            nested.iter().any(|(p, _)| within(p))
        };
        if self.known().any(|f| !there.contains(f) && !inside(f)) {
            return Ok(Texts::Differ);
        }
        if at.is_none() {
            let dirs: HashSet<&str> = (there.iter())
                .map(|f| f.rsplit_once('/').map_or("", |(d, _)| d))
                .collect();
            let root = model.root.join(&self.part);
            ignores |= dirs.iter().any(|dir| {
                IGNORE_FILES.iter().any(|i| {
                    let file = [dir, *i].join("/");
                    let file = file.trim_start_matches('/');
                    !there.contains(file) && crate::store::present(&root.join(file))
                })
            });
        }
        if (ignores || unsure) && !whole {
            return Ok(match unsure {
                true => Texts::Differ,
                false => Texts::Unknown(format!(
                    "an ignore file of its submodule '{}' is not that version's",
                    self.part.trim_end_matches('/')
                )),
            });
        }
        if ignores || unsure {
            let own = |p: &Project| -> Vec<String> {
                (p.known_files.iter().filter(|f| !inside(f)).cloned()).collect()
            };
            match super::project_at(model, vcs, version, &mut Vec::new())? {
                Ok(then) if own(&then) == own(self.project) => {}
                _ => return Ok(Texts::Differ),
            }
        }
        self.nested_against(vcs, &nested, at)
    }

    /// The repositories nested here, each against the commit the version records for it.
    fn nested_against(
        &self,
        vcs: &dyn Vcs,
        nested: &[(String, String)],
        at: Option<&str>,
    ) -> Result<Texts> {
        let model = &self.project.model;
        let mut unknown = None;
        let recorded = match at {
            Some(rev) if !nested.is_empty() => vcs.nested(rev)?,
            _ => Vec::new(),
        };
        for (path, commit) in nested {
            let part = format!("{}{path}/", self.part);
            let dir = model.root.join(&part);
            // Hidden, or a project of its own: not read as part of this one.
            let apart = |n: &&str| crate::store::is_file(&dir.join(n));
            if part.split('/').any(|p| p.starts_with('.'))
                || crate::model::MODEL_NAMES.iter().any(apart)
            {
                continue;
            }
            let now = recorded.iter().find(|(p, _)| p == path).map(|(_, c)| c);
            if at.is_some() && now == Some(commit) {
                continue;
            }
            // Not checked out, its directory is in the repository around it.
            let own = (crate::vcs::git_at(&dir)).filter(|g| g.repository() != vcs.repository());
            let why = match own {
                None => "is not checked out, so what it holds is not known",
                Some(_) if at.is_some() && now.is_none() => "is not in what was compared",
                Some(g) if !matches!(g.named(commit)?, Named::Commit(_)) => {
                    "does not have the commit that version records"
                }
                Some(g) => {
                    let side = Side {
                        project: self.project,
                        part: part.clone(),
                    };
                    match side.against(&*g, commit, now.map(String::as_str))? {
                        Texts::Same => continue,
                        Texts::Differ => return Ok(Texts::Differ),
                        Texts::Unknown(why) => {
                            unknown.get_or_insert(why);
                            continue;
                        }
                    }
                }
            };
            unknown.get_or_insert(format!(
                "its submodule '{}' {why}",
                part.trim_end_matches('/')
            ));
        }
        Ok(unknown.map_or(Texts::Same, Texts::Unknown))
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use super::{CopyIs, NamedVersion};
    use crate::api::shared::{Round, Shared};
    use crate::api::{Access, Workspace};
    use crate::resolver::Locations;
    use crate::vcs::testing::{file_url, git, has_git};

    const A: &str = "aaaaaaaa-0000-4000-8000-000000000001";
    const B: &str = "aaaaaaaa-0000-4000-8000-000000000002";

    fn need(id: &str, key: &str, text: &str) -> String {
        format!("<tyr-item id=\"{id}\" type=\"need\" key=\"{key}\">\n{text}\n</tyr-item>\n\n")
    }

    const LIB: &str = "id: x/lib\nvcs: git\nfiles:\n  - {name: markdown, tags: hidden}\nitems:\n  \
                       - name: need\n    fields:\n      \
                       - {name: key, type: string, unique: true}\n";

    /// A library with the versions `v1.0` and `v2.0` (an annotated tag), and `main`, which
    /// changed only a file without tags since; the project `name` that needs `version` of it.
    struct Two {
        _d: tempfile::TempDir,
        top: PathBuf,
    }

    impl Two {
        fn new() -> Two {
            let d = tempfile::tempdir().unwrap();
            let top = d.path().canonicalize().unwrap();
            let t = Two { _d: d, top };
            let lib = t.lib();
            std::fs::create_dir(&lib).unwrap();
            std::fs::write(lib.join("tyr-model.yaml"), LIB).unwrap();
            std::fs::write(lib.join(".gitattributes"), "* -text\n").unwrap();
            let both = |a: &str| need(A, "N-1", a) + &need(B, "N-2", "Beep.");
            std::fs::write(lib.join("n.md"), both("Stop in 5 s.")).unwrap();
            git(&lib, &["init", "-q"]);
            t.commit("one");
            git(&lib, &["tag", "v1.0"]);
            std::fs::write(lib.join("n.md"), both("Stop in 3 s.")).unwrap();
            t.commit("two");
            git(&lib, &["tag", "-a", "v2.0", "-m", "two"]);
            std::fs::write(lib.join("README.md"), "Read me.\n").unwrap();
            t.commit("readme");
            t
        }

        fn lib(&self) -> PathBuf {
            self.top.join("lib")
        }

        fn commit(&self, name: &str) {
            git(&self.lib(), &["add", "-A"]);
            git(&self.lib(), &["commit", "-qm", name]);
        }

        fn app(&self, name: &str, version: &str) -> PathBuf {
            let dir = self.top.join(name);
            std::fs::create_dir_all(&dir).unwrap();
            let model = format!(
                "id: x/{name}\nexternals:\n  - {{id: x/lib, path: ../lib, version: {version}}}\n\
                 items:\n  - name: req\n"
            );
            std::fs::write(dir.join("tyr-model.yaml"), model).unwrap();
            dir
        }

        fn against(&self, version: &str) -> NamedVersion {
            named(&open(&self.app("app", version)))
        }
    }

    fn open(dir: &Path) -> Workspace {
        Workspace::open(dir, Access::ReadOnly).unwrap()
    }

    fn named(ws: &Workspace) -> NamedVersion {
        (ws.snapshot().externals[0].version.as_ref())
            .expect("a version is named")
            .named
            .clone()
    }

    /// <tyr-item id="aa2f3a5e-6d0f-4b53-9f3f-2f6f0d7a1c01" type="unittest">
    /// The copy of a project is the version named when no file with tags differs: whatever
    /// commit is out, whatever the line ends. A changed text, a file not tracked, one gone
    /// and one hidden from `git status` make it another; `problem` says why none is known.
    /// <tyr-link type="verifies" target="4ecf029e-dda6-4ada-b243-509f25394b64"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_copy_is_compared_by_its_texts() {
        if !has_git() {
            return;
        }
        let t = Two::new();
        let lib = t.lib();
        let is = |v: &str| t.against(v).copy;
        assert_eq!((is("v2.0"), is("v1.0")), (CopyIs::Same, CopyIs::Differs));
        let id = git(&lib, &["rev-parse", "v1.0"]);
        assert_eq!(t.against("v1.0").commit.as_deref(), Some(id.trim()));
        // A commit by its id, whole or short, and as `git describe` writes it.
        let two = git(&lib, &["rev-parse", "v2.0^{commit}"]);
        for name in [two.trim(), &two[..9], &format!("v1.0-1-g{}", &two[..9])] {
            assert_eq!(is(&format!("\"{name}\"")), CopyIs::Same, "{name}");
        }

        let text = std::fs::read_to_string(lib.join("n.md")).unwrap();
        std::fs::write(lib.join("n.md"), text.replace('\n', "\r\n")).unwrap();
        assert_eq!(is("v2.0"), CopyIs::Same, "line ends");
        std::fs::write(lib.join("n.md"), text.replace("3 s", "4 s")).unwrap();
        assert_eq!(is("v2.0"), CopyIs::Differs, "a changed text");
        std::fs::remove_file(lib.join("n.md")).unwrap();
        assert_eq!(is("v2.0"), CopyIs::Differs, "a file gone");
        std::fs::write(lib.join("n.md"), &text).unwrap();
        let new = need("aaaaaaaa-0000-4000-8000-000000000003", "N-3", "Light.");
        std::fs::write(lib.join("new.md"), &new).unwrap();
        assert_eq!(is("v2.0"), CopyIs::Differs, "a file not tracked");
        std::fs::write(lib.join(".git/info/exclude"), "new.md\n").unwrap();
        assert_eq!(is("v2.0"), CopyIs::Differs, "a file git ignores");
        std::fs::write(lib.join("new.md"), "No tags.\n").unwrap();
        assert_eq!(is("v2.0"), CopyIs::Same, "a file without tags");
        std::fs::write(lib.join("tyr-model.yaml"), format!("{LIB}links: []\n")).unwrap();
        assert_eq!(is("v2.0"), CopyIs::Differs, "the model");
        std::fs::write(lib.join("tyr-model.yaml"), LIB).unwrap();
        // The same files in both, one of them left out by an ignore file.
        std::fs::write(lib.join(".tyrignore"), "n.md\n").unwrap();
        assert_eq!(is("v2.0"), CopyIs::Differs, "an ignore file");
        std::fs::remove_file(lib.join(".tyrignore")).unwrap();
        assert_eq!(is("v2.0"), CopyIs::Same);

        // Files git was told not to compare; one of them left out (a sparse checkout).
        for (on, off) in [
            ("--skip-worktree", "--no-skip-worktree"),
            ("--assume-unchanged", "--no-assume-unchanged"),
        ] {
            git(&lib, &["update-index", on, "n.md"]);
            assert_eq!(is("v2.0"), CopyIs::Same, "{on}");
            std::fs::write(lib.join("n.md"), text.replace("3 s", "4 s")).unwrap();
            assert_eq!(is("v2.0"), CopyIs::Differs, "{on}");
            std::fs::write(lib.join("n.md"), &text).unwrap();
            git(&lib, &["update-index", off, "n.md"]);
        }
        git(&lib, &["update-index", "--skip-worktree", "n.md"]);
        std::fs::remove_file(lib.join("n.md")).unwrap();
        assert_eq!(is("v2.0"), CopyIs::Differs, "a sparse checkout");
    }

    /// <tyr-item id="aa2f3a5e-6d0f-4b53-9f3f-2f6f0d7a1c0b" type="unittest">
    /// Items in a submodule of the copy are compared with the commit the version records: a
    /// change, a file not tracked and an older submodule make it another version, whatever git
    /// is set to ignore; a later commit without a tag does not. Not checked out, it is not
    /// known. A file that the project's own rules leave out counts for nothing.
    /// <tyr-link type="verifies" target="4ecf029e-dda6-4ada-b243-509f25394b64"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_submodule_and_what_is_left_out() {
        if !has_git() {
            return;
        }
        let t = Two::new();
        let lib = t.lib();
        let is = |v: &str| t.against(v).copy;
        // Left out by the same rule in both.
        std::fs::write(lib.join(".tyrignore"), "draft/\n").unwrap();
        std::fs::create_dir(lib.join("draft")).unwrap();
        let c = "aaaaaaaa-0000-4000-8000-000000000003";
        std::fs::write(lib.join("draft/d.md"), need(c, "N-3", "One.")).unwrap();
        // A repository of its own in the copy, recorded as a submodule is.
        let sub = lib.join("sub");
        std::fs::create_dir(&sub).unwrap();
        let commit = |text: &str| {
            std::fs::write(sub.join("s.md"), text).unwrap();
            git(&sub, &["add", "-A"]);
            git(&sub, &["commit", "-qm", "c"]);
        };
        git(&sub, &["init", "-q"]);
        let d = "aaaaaaaa-0000-4000-8000-000000000004";
        commit(&need(d, "N-4", "Old."));
        commit(&need(d, "N-4", "New."));
        t.commit("three");
        git(&lib, &["tag", "v3"]);
        assert_eq!(is("v3"), CopyIs::Same);
        std::fs::write(lib.join("draft/d.md"), need(c, "N-3", "Two.")).unwrap();
        assert_eq!(is("v3"), CopyIs::Same, "a file left out in both");

        git(&lib, &["config", "diff.ignoreSubmodules", "all"]);
        std::fs::write(sub.join("s.md"), need(d, "N-4", "Newer.")).unwrap();
        assert_eq!(is("v3"), CopyIs::Differs, "a text in the submodule");
        std::fs::write(sub.join("s.md"), need(d, "N-4", "New.")).unwrap();
        let e = "aaaaaaaa-0000-4000-8000-000000000005";
        std::fs::write(sub.join("e.md"), need(e, "N-5", "More.")).unwrap();
        assert_eq!(is("v3"), CopyIs::Differs, "a file not tracked there");
        std::fs::write(sub.join("e.md"), "No tags.\n").unwrap();
        git(&sub, &["add", "-A"]);
        git(&sub, &["commit", "-qm", "no tags"]);
        assert_eq!(is("v3"), CopyIs::Same, "a later commit without a tag");
        std::fs::write(lib.join(".gitignore"), "target/\n").unwrap();
        assert_eq!(is("v3"), CopyIs::Same, "a rule that leaves out nothing");
        git(&sub, &["checkout", "-q", "HEAD~2"]);
        assert_eq!(is("v3"), CopyIs::Differs, "an older submodule");

        std::fs::remove_dir_all(&sub).unwrap();
        std::fs::create_dir(&sub).unwrap();
        let n = t.against("v3");
        assert_eq!(n.copy, CopyIs::NotCompared);
        assert!(n.problem.unwrap().contains("'sub' is not checked out"));
    }

    /// <tyr-item id="aa2f3a5e-6d0f-4b53-9f3f-2f6f0d7a1c02" type="unittest">
    /// No match is claimed that was not checked: a branch, one that only the remote has, an
    /// unknown name, a shallow clone, a directory outside git and models without `vcs` each
    /// say what is known, and of which project. A tag that moved names what it names now.
    /// <tyr-link type="verifies" target="4ecf029e-dda6-4ada-b243-509f25394b64"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_cannot_be_compared_is_said() {
        if !has_git() {
            return;
        }
        let t = Two::new();
        let lib = t.lib();
        let says = |v: &str| {
            let n = t.against(v);
            let w = n.warning("x/lib").unwrap_or_default();
            assert!(!w.contains(&*t.top.to_string_lossy()), "{w}");
            assert!(w.is_empty() || super::warned_of(&w) == Some("x/lib"), "{w}");
            (n.copy, w)
        };
        let (copy, w) = says("main");
        assert_eq!(copy, CopyIs::NotCompared);
        assert!(w.contains("name a tag or a commit"), "{w}");
        let (copy, w) = says("v9");
        assert_eq!(copy, CopyIs::Lacks);
        assert!(w.contains("probably older"), "{w}");
        assert_eq!(says("refs/tags/v2.0").0, CopyIs::Same);
        git(&lib, &["tag", "files", "HEAD^{tree}"]);
        assert!(says("files").1.contains("something else than a commit"));
        git(&lib, &["tag", "now"]);
        let text = std::fs::read_to_string(lib.join("n.md")).unwrap();
        std::fs::write(lib.join("n.md"), text.replace("3 s", "4 s")).unwrap();
        assert!(says("now").1.contains("has uncommitted changes"));
        std::fs::write(lib.join("n.md"), text).unwrap();
        git(&lib, &["tag", "-f", "v2.0", "v1.0"]);
        assert_eq!(says("v2.0").0, CopyIs::Differs, "the tag moved");
        git(&lib, &["branch", "later"]);

        let old = t.top.join("whole");
        std::fs::rename(&lib, &old).unwrap();
        let url = file_url(&old);
        let clone = [
            "clone",
            "-q",
            "--depth",
            "1",
            "--no-single-branch",
            &url,
            "lib",
        ];
        git(&t.top, &clone);
        let (copy, w) = says("v1.0");
        // Its tags came with the branches, or not: never called the same.
        assert!(copy != CopyIs::Same, "{w}");
        let (copy, w) = says("\"0123456789\"");
        assert_eq!(copy, CopyIs::Lacks);
        assert!(w.contains("shallow clone"), "{w}");
        assert_eq!(says("later").0, CopyIs::NotCompared, "the remote's branch");

        std::fs::remove_dir_all(&lib).unwrap();
        std::fs::create_dir(&lib).unwrap();
        std::fs::write(lib.join("tyr-model.yaml"), LIB).unwrap();
        let (copy, w) = says("v2.0");
        assert_eq!(copy, CopyIs::NotCompared);
        assert!(w.contains("not in a git repository"), "{w}");
        std::fs::write(lib.join("tyr-model.yaml"), LIB.replace("vcs: git\n", "")).unwrap();
        let (copy, w) = says("v2.0");
        assert_eq!(copy, CopyIs::NotCompared);
        assert!(w.contains("sets `vcs: git`"), "{w}");
    }

    /// <tyr-item id="aa2f3a5e-6d0f-4b53-9f3f-2f6f0d7a1c03" type="unittest">
    /// In one look of a server, projects that name one version of a shared copy have it
    /// compared once, and one that names another gets its own answer. Looking again runs no
    /// version control until a tag moves; one that names none runs none.
    /// <tyr-link type="verifies" target="4ecf029e-dda6-4ada-b243-509f25394b64"></tyr-link>
    /// <tyr-link type="verifies" target="01e7b1fa-8ce2-4e8d-9b7d-8002e8fed102"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_shared_copy_is_compared_once_for_each_version() {
        if !has_git() {
            return;
        }
        let t = Two::new();
        let dirs: Vec<PathBuf> = (1..=4)
            .map(|n| t.app(&format!("app{n}"), if n == 4 { "v1.0" } else { "v2.0" }))
            .collect();
        let shared = Arc::new(Shared::default());
        let round = Round::new(&shared);
        let compared = || {
            let runs = crate::vcs::take_runs();
            (runs.iter())
                .filter(|r| r.iter().any(|a| a == "diff"))
                .count()
        };
        let _ = compared();
        let mut all: Vec<Workspace> = (dirs.iter())
            .map(|d| {
                let l = Locations::default();
                Workspace::open_shared(crate::api::At::From(d), Access::ReadOnly, l, &round)
                    .unwrap()
            })
            .collect();
        assert_eq!(compared(), 2, "one comparison for each version");
        let copies: Vec<CopyIs> = all.iter().map(|ws| named(ws).copy).collect();
        assert_eq!(copies[..3], [CopyIs::Same; 3]);
        assert_eq!(copies[3], CopyIs::Differs);
        let p = |ws: &Workspace| ws.snapshot().externals[0].loaded().unwrap().project.clone();
        assert!(Arc::ptr_eq(&p(&all[0]), &p(&all[3])), "one copy");

        let round = Round::new(&shared);
        let _ = crate::vcs::take_runs();
        assert!(!all.iter_mut().any(|ws| ws.refresh_versions(Some(&round))));
        assert_eq!(crate::vcs::take_runs().len(), 0, "nothing moved");
        git(&t.lib(), &["tag", "-f", "v2.0", "v1.0"]);
        let other: Vec<bool> = (all.iter_mut())
            .map(|ws| ws.refresh_versions(Some(&round)))
            .collect();
        assert_eq!(other, [true, true, true, false]);
        assert_eq!(compared(), 1);
        assert_eq!(named(&all[0]).copy, CopyIs::Differs);

        let plain = t.top.join("plain");
        std::fs::create_dir(&plain).unwrap();
        let model =
            "id: x/plain\nexternals:\n  - {id: x/lib, path: ../lib}\nitems:\n  - name: req\n";
        std::fs::write(plain.join("tyr-model.yaml"), model).unwrap();
        let _ = crate::vcs::take_runs();
        let mut ws = open(&plain);
        assert!(!ws.refresh_versions(None));
        let _ = crate::check::check(&ws.snapshot().world());
        assert_eq!(crate::vcs::take_runs().len(), 0, "no version named");
    }

    /// <tyr-item id="aa2f3a5e-6d0f-4b53-9f3f-2f6f0d7a1c0c" type="unittest" runs_on="linux, macos">
    /// A model that is a symbolic link is not compared: git compares the link, not the file.
    /// <tyr-link type="verifies" target="4ecf029e-dda6-4ada-b243-509f25394b64"></tyr-link>
    /// </tyr-item>
    #[cfg(unix)]
    #[test]
    fn a_linked_model_is_not_compared() {
        if !has_git() {
            return;
        }
        let t = Two::new();
        let lib = t.lib();
        std::fs::rename(lib.join("tyr-model.yaml"), t.top.join("shared.yaml")).unwrap();
        std::os::unix::fs::symlink("../shared.yaml", lib.join("tyr-model.yaml")).unwrap();
        t.commit("link");
        git(&lib, &["tag", "v3"]);
        assert_eq!(t.against("v3").copy, CopyIs::NotCompared);
    }
}
